//! The side that is connected to and answers.

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use core::time::Duration;
use std::net::TcpListener;
use std::sync::{Mutex, PoisonError};

use cabuya::auth::{Proof, Sealed, Trust, prove};
use cabuya::link::{self, Accepted, Host, Options, Services};
use cabuya::mux::{LinkStream, Side};
use cabuya::peers::{Event, Events, PeerRecord, PeerStore};
use coqui_peer::PeerId;
use coqui_transport::Channel as _;
use coqui_transport_pipe::Error as PipeError;
use guacara_api::guatiao::Value;
use zeroize::Zeroizing;

use crate::door::{self, Listener};
use crate::lobby::{Lobby, Seated};
use crate::message::{encoded, read};
use crate::wire::{PROOF_MESSAGE, PROOF_WITHIN, PROVEN_WITHIN, Wire, limits, over, within};
use crate::{
    Asking, Error, Identity, MAX_AT_A_DOOR, MAX_LINKS, MAX_LINKS_OF_A_PEER, MAX_REQUEST, Protocol,
};

/// What a machine answers its peers with. `peer` is always the key the link proved, never a name in a message.
///
/// [`Serving::admits`] and [`Serving::grants`] are asked for every request and once a second while one runs, so an
/// answer that changes to no ends what runs.
pub trait Serving: Send + Sync {
    /// Whether `peer` may hold a link at all.
    fn admits(&self, peer: &PeerId) -> bool;

    /// Whether `peer` may ask anything of `protocol`.
    fn grants(&self, peer: &PeerId, protocol: Protocol) -> bool;

    /// Answers a message of the SSH agent protocol, both without their length.
    fn ssh_agent(&self, peer: &PeerId, request: &[u8]) -> Vec<u8>;

    /// Answers a question about secrets with the model it asks for, in memory that is wiped. `None` ends the request
    /// without an answer.
    fn secrets(&self, peer: &PeerId, asking: Asking) -> Option<Value>;
}

/// The peers as the link asks about them, over what [`Serving`] says now.
struct Peers(Arc<dyn Serving>);

fn not_kept() -> cabuya::Error {
    cabuya::Error::Identity("peers are not kept here".to_owned())
}

impl PeerStore for Peers {
    fn get(&self, peer: &str) -> Result<Option<PeerRecord>, cabuya::Error> {
        let Ok(id) = peer.parse::<PeerId>() else {
            return Ok(None);
        };
        if !self.0.admits(&id) {
            return Ok(None);
        }
        let record = Protocol::ALL
            .into_iter()
            .filter(|protocol| self.0.grants(&id, *protocol))
            .fold(PeerRecord::new(peer), |record, protocol| {
                record.granting(protocol.name())
            });
        Ok(Some(record))
    }

    fn put(&self, _: &PeerRecord) -> Result<(), cabuya::Error> {
        Err(not_kept())
    }

    fn remove(&self, _: &str) -> Result<(), cabuya::Error> {
        Err(not_kept())
    }
}

struct Log;

impl Events for Log {
    fn event(&self, event: &Event) {
        match event {
            Event::Refused { peer, protocol } => {
                tracing::warn!(peer, protocol, "a peer asked for what it is not granted");
            }
            Event::Revoked { peer, protocol } => {
                tracing::warn!(
                    peer,
                    protocol,
                    "a peer's request ended: it is no longer granted"
                );
            }
            other => tracing::debug!(event = ?other, "a link"),
        }
    }
}

/// Answers the one request a stream carries.
fn one(
    stream: &dyn LinkStream,
    accepted: &Accepted,
    answer: impl FnOnce(&PeerId, &[u8]) -> Option<Zeroizing<Vec<u8>>>,
) {
    let Ok(peer) = accepted.peer.parse::<PeerId>() else {
        return;
    };
    let Ok(Some(request)) = stream.receive(Some(PROOF_WITHIN)) else {
        return;
    };
    let request = Zeroizing::new(request);
    if request.is_empty() || request.len() > MAX_REQUEST {
        tracing::warn!(%peer, length = request.len(), "a request was refused: it is empty or too long");
        return;
    }
    if let Some(answer) = answer(&peer, &request)
        && stream.send_timeout(&answer, Some(PROOF_WITHIN)).is_ok()
    {
        let _ = stream.finish();
    }
}

fn services(serving: &Arc<dyn Serving>) -> Services {
    let (agent, secrets) = (Arc::clone(serving), Arc::clone(serving));
    Services::default()
        .with(
            Protocol::SshAgent.name(),
            Box::new(move |stream, accepted| {
                one(stream, accepted, |peer, request| {
                    Some(Zeroizing::new(agent.ssh_agent(peer, request)))
                });
            }),
        )
        .with(
            Protocol::Secrets.name(),
            Box::new(move |stream, accepted| {
                one(stream, accepted, |peer, request| {
                    let Ok(asking) = read::<Asking>(request) else {
                        tracing::warn!(%peer, "a request was refused: it is malformed");
                        return None;
                    };
                    encoded(&secrets.secrets(peer, asking)?).ok()
                });
            }),
        )
}

/// How many links stand of each peer.
#[derive(Default)]
struct Standing(Mutex<BTreeMap<PeerId, usize>>);

impl Standing {
    fn enter(&self, peer: PeerId) -> bool {
        let mut of = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if of.values().sum::<usize>() >= MAX_LINKS {
            return false;
        }
        let held = of.entry(peer).or_default();
        if *held >= MAX_LINKS_OF_A_PEER {
            return false;
        }
        *held += 1;
        true
    }

    fn leave(&self, peer: &PeerId) {
        let mut of = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(held) = of.get_mut(peer) {
            *held -= 1;
            if *held == 0 {
                of.remove(peer);
            }
        }
    }
}

/// Proves whoever is at the other end of `wire` and answers it until the link ends, the peer is no longer admitted or
/// `stop` is raised. Blocks.
///
/// # Errors
///
/// [`Error::NotProven`] when the other end is not a peer that is admitted; nothing was answered.
pub fn serve_link(
    wire: Wire,
    source: Option<SocketAddr>,
    identity: &Identity,
    serving: &Arc<dyn Serving>,
    stop: &AtomicBool,
) -> Result<(), Error> {
    let standing = Standing::default();
    link(wire, source, identity, serving, stop, &standing, None)
}

fn link(
    wire: Wire,
    source: Option<SocketAddr>,
    identity: &Identity,
    serving: &Arc<dyn Serving>,
    stop: &AtomicBool,
    standing: &Standing,
    seated: Option<Seated>,
) -> Result<(), Error> {
    let admitted = Arc::clone(serving);
    let proven = Proof::builder(identity.0.clone())
        .initiators(Trust::asked(move |key, _, _| admitted.admits(&key.id())))
        .build()
        .and_then(|proof| prove(&proof, &wire, PROVEN_WITHIN, PROOF_MESSAGE));
    let proven = match proven {
        Ok(proven) => proven,
        Err(error) => {
            wire.close();
            return Err(Error::NotProven {
                why: match source {
                    Some(source) => format!("{source}: {error}"),
                    None => error.to_string(),
                },
            });
        }
    };
    let peer = proven.peer;
    drop(seated);
    if !standing.enter(peer) {
        wire.close();
        return Err(Error::Refused {
            why: format!("{peer} holds too many links, or all of its peers do together"),
        });
    }
    let sealed = Sealed::new(&wire, proven.session)
        .with_check(|| !stop.load(Ordering::SeqCst) && serving.admits(&peer));
    let mut options = Options::default();
    options.limits = limits();
    link::serve(
        &sealed,
        Side::Answered,
        options,
        None,
        &peer.to_string(),
        &Host {
            store: &Peers(Arc::clone(serving)),
            services: &services(serving),
            events: &Log,
        },
    );
    wire.close();
    standing.leave(&peer);
    Ok(())
}

/// How often the listener looks whether it was stopped.
const POLL: Duration = Duration::from_millis(100);

/// Answers every connection to `listener` on a thread of its own until `stop` is raised: at most [`MAX_LINKS`] links of
/// proven peers, and beside them [`MAX_UNPROVEN`](crate::MAX_UNPROVEN) connections that have proved nothing yet, which take
/// no link's place. Blocks, and returns once the links have ended.
pub fn serve(
    listener: &TcpListener,
    identity: &Identity,
    serving: &Arc<dyn Serving>,
    stop: &AtomicBool,
) {
    if listener.set_nonblocking(true).is_err() {
        tracing::error!("the listener cannot be used");
        return;
    }
    let standing = Standing::default();
    let lobby = Arc::<Lobby>::default();
    std::thread::scope(|scope| {
        while !stop.load(Ordering::SeqCst) {
            let Ok((stream, source)) = listener.accept() else {
                std::thread::sleep(POLL);
                continue;
            };
            let Some(seated) = lobby.enter_tcp(&stream, source) else {
                tracing::warn!(%source, "a connection was closed: it could not be used");
                continue;
            };
            let standing = &standing;
            scope.spawn(move || {
                let answered = stream
                    .set_nonblocking(false)
                    .map_err(|_| Error::Unreachable {
                        why: "the connection could not be used".to_owned(),
                    })
                    .and_then(|()| over(stream))
                    .and_then(|wire| {
                        let seated = Some(seated);
                        link(
                            wire,
                            Some(source),
                            identity,
                            serving,
                            stop,
                            standing,
                            seated,
                        )
                    });
                if let Err(error) = answered {
                    tracing::warn!("a connection was refused: {error}");
                }
            });
        }
    });
}

/// As [`serve`], for the programs of this user that knock at a [`door`]: at most [`MAX_AT_A_DOOR`] at once. The system
/// lets nobody else in, and a connection it does not say is this user's is closed unanswered. `serving` makes what answers
/// one connection from the id of the process that opened it, where the system says: it is for a person to read, since the
/// process may have ended and its id been given to another.
pub fn serve_door(
    listener: &Listener,
    identity: &Identity,
    serving: &(dyn Fn(Option<u32>) -> Arc<dyn Serving> + Sync),
    stop: &AtomicBool,
) {
    let standing = Standing::default();
    let running = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        while !stop.load(Ordering::SeqCst) {
            let stream = match listener.accept_timeout(Some(POLL)) {
                Ok(stream) => stream,
                Err(PipeError::TimedOut) => continue,
                Err(error) => {
                    tracing::warn!("a connection was not accepted: {error}");
                    std::thread::sleep(POLL);
                    continue;
                }
            };
            if !door::is_ours(&stream) {
                tracing::warn!("a connection of another user was closed");
                continue;
            }
            if running.load(Ordering::SeqCst) >= MAX_AT_A_DOOR {
                tracing::warn!("a connection was closed: too many at once");
                continue;
            }
            running.fetch_add(1, Ordering::SeqCst);
            let (standing, running) = (&standing, &running);
            scope.spawn(move || {
                let process = stream.peer().ok().and_then(|peer| peer.process);
                let serving = serving(process);
                let answered = within(stream)
                    .and_then(|wire| link(wire, None, identity, &serving, stop, standing, None));
                if let Err(error) = answered {
                    tracing::warn!("a connection was refused: {error}");
                }
                running.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
}
