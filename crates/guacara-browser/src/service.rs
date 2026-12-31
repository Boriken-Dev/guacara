//! The app's end of the link: it proves each browser's key, keeps which ones the person paired, and decides every
//! request on its own. A link that is up is no permission.

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

use cabuya::auth::{Identity, Method, Proof, Sealed, Session, Trust, prove};
use cabuya::link::{Host as LinkHost, Options, Services, serve_with_terminal};
use cabuya::mux::{LinkStream, Side, StreamLife};
use cabuya::peers::{NoEvents, PeerRecord, PeerStore};
use coqui_transport::Channel;
use guacara_api::question::plain;
use guatiao::{FromWalk, Walk, value::wire};
use zeroize::Zeroizing;

use crate::asking::Asking;
use crate::desk::{Desk, MAX_NAME, Person, Subject, Vaults, Verdict};
use crate::message::{
    Answer, LOGINS, MAX_MESSAGE, Outcome, PAIR, Pairing, Refusal, Request, WHO, Who,
};

/// How long a connection may take to prove its key.
const PROOF_WAIT: Duration = Duration::from_secs(2);
/// How long a stream may take to say what it asks.
const REQUEST_WAIT: Duration = Duration::from_secs(5);
/// How long an answer may wait for the other side to have read it.
const ANSWER_WAIT: Duration = Duration::from_secs(5);
/// How often a link is held against the switch and the list of paired browsers.
const RECHECK: Duration = Duration::from_millis(250);
/// How long the person has to compare a pairing's code.
const PAIR_WAIT: Duration = Duration::from_secs(180);
/// How long the person has to say yes to a login the rule does not give by itself.
const FILL_WAIT: Duration = Duration::from_secs(90);

/// The claims kept with a paired browser.
pub(crate) const NAME: &str = "name";
pub(crate) const PAIRED_AT: &str = "paired_at";

/// A browser the person paired.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Paired {
    /// Its key's id.
    pub peer: String,
    /// What it called itself.
    pub name: String,
    /// When, in seconds since the Unix epoch.
    pub paired_at: Option<u64>,
}

impl From<&PeerRecord> for Paired {
    fn from(record: &PeerRecord) -> Self {
        Self {
            peer: record.peer.clone(),
            name: record.claims.get(NAME).cloned().unwrap_or_default(),
            paired_at: record.claims.get(PAIRED_AT).and_then(|at| at.parse().ok()),
        }
    }
}

/// What the streams of every link share.
struct Shared {
    desk: Desk,
    peers: Arc<dyn PeerStore>,
    asking: Asking,
    stopped: AtomicBool,
    app: String,
    name: String,
}

/// The service: one for as long as the link is on.
#[derive(Clone)]
pub struct Service {
    shared: Arc<Shared>,
    identity: Identity,
}

impl fmt::Debug for Service {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Service")
            .field("app", &self.shared.app)
            .field("stopped", &self.is_stopped())
            .finish_non_exhaustive()
    }
}

/// The store as the link reads it: a paired browser may ask, and any that proved its key may ask who this is and to be paired.
struct Grants<'a>(&'a dyn PeerStore);

impl PeerStore for Grants<'_> {
    fn get(&self, peer: &str) -> Result<Option<PeerRecord>, cabuya::Error> {
        let record = self.0.get(peer)?;
        Ok(Some(
            record
                .unwrap_or_else(|| PeerRecord::new(peer))
                .granting(PAIR)
                .granting(WHO),
        ))
    }

    fn put(&self, record: &PeerRecord) -> Result<(), cabuya::Error> {
        self.0.put(record)
    }

    fn remove(&self, peer: &str) -> Result<(), cabuya::Error> {
        self.0.remove(peer)
    }
}

impl Service {
    /// A service over `vaults` that keeps the paired browsers in `peers` and proves itself as `identity`, a Noise key. `name` is
    /// what a person tells it by where more than one runs.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        vaults: Arc<dyn Vaults>,
        peers: Arc<dyn PeerStore>,
        identity: Identity,
    ) -> Self {
        let app = identity.peer_id().to_string();
        Self {
            shared: Arc::new(Shared {
                desk: Desk::new(vaults),
                peers,
                asking: Asking::default(),
                stopped: AtomicBool::new(false),
                app,
                name: name.into(),
            }),
            identity,
        }
    }

    /// The question that waits for the person, and the way to answer it.
    #[must_use]
    pub fn asking(&self) -> &Asking {
        &self.shared.asking
    }

    /// Ends every link and withdraws the question that waits. Nothing is served afterwards.
    pub fn stop(&self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        self.shared.asking.close();
    }

    /// Whether it was stopped.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.shared.stopped.load(Ordering::SeqCst)
    }

    /// Serves one connection until it ends. `channel` has proved nothing yet.
    ///
    /// # Errors
    ///
    /// When the other side does not prove a key in time.
    pub fn serve<C: Channel>(&self, channel: &C) -> Result<(), cabuya::Error> {
        // Any key is let in to ask to be paired: what a key may do is decided at each request.
        let proof = Proof::builder(self.identity.clone())
            .initiators(Trust::asked(|_, _, _| true))
            .build()?;
        let record = Method::Noise.record_length(MAX_MESSAGE);
        let proven = prove(&proof, channel, PROOF_WAIT, record)?;
        let peer = proven.peer.to_string();
        let code = code(&proven.session)?;

        let answering = Arc::clone(&self.shared);
        let pairing = Arc::clone(&self.shared);
        let naming = Arc::clone(&self.shared);
        let services = Services::default()
            .with(
                LOGINS,
                Box::new(move |stream, accepted| {
                    answering.logins_stream(stream, &accepted.peer);
                }),
            )
            .with(
                PAIR,
                Box::new(move |stream, accepted| {
                    pairing.pair_stream(stream, &accepted.peer, &code);
                }),
            )
            .with(WHO, Box::new(move |stream, _| naming.who_stream(stream)));
        let mut options = Options::default();
        options.limits.max_message = MAX_MESSAGE;
        options.limits.max_streams = 8;
        options.limits.max_per_protocol = 8;
        options.recheck = RECHECK;
        let shared = &self.shared;
        let sealed = Sealed::new(channel, proven.session)
            .with_check(|| !shared.stopped.load(Ordering::SeqCst))
            .with_check_every(RECHECK);
        let grants = Grants(&*self.shared.peers);
        let host = LinkHost {
            store: &grants,
            services: &services,
            events: &NoEvents,
        };
        serve_with_terminal(
            &sealed,
            Side::Answered,
            options,
            None,
            &peer,
            &host,
            |_| {},
            || {},
        );
        sealed.close();
        Ok(())
    }
}

/// The six digits both sides show while they pair: bytes only the two ends of this very session can derive.
pub(crate) fn code(session: &Session) -> Result<String, cabuya::Error> {
    let mut bytes = [0_u8; 8];
    session.export("guacara pairing code", &mut bytes)?;
    let digits = u64::from_be_bytes(bytes) % 1_000_000;
    Ok(format!("{:03} {:03}", digits / 1000, digits % 1000))
}

/// Reads one message of a stream, in memory that is wiped.
pub(crate) fn receive<T: FromWalk>(stream: &dyn LinkStream, wait: Duration) -> Option<T> {
    let bytes = Zeroizing::new(stream.receive(Some(wait)).ok()??);
    wire::decode_as(&bytes).ok()
}

/// Sends one message on a stream, and no other. Its bytes are wiped here; the link's own buffers are not.
pub(crate) fn send(stream: &dyn LinkStream, message: &impl Walk) -> bool {
    // Room for any answer but a long listing, which holds no secret: growing would leave a copy behind unwiped.
    let mut bytes = Zeroizing::new(Vec::with_capacity(16 * 1024));
    wire::encode_of(message, &mut bytes).is_ok()
        && stream.send(&bytes).is_ok()
        && stream.finish().is_ok()
}

impl Shared {
    /// The browser, when it is paired at this moment, or the answer for one that is not. A store that cannot be read
    /// pairs nobody.
    fn paired(&self, peer: &str) -> Result<Paired, Refusal> {
        if self.stopped.load(Ordering::SeqCst) {
            return Err(Refusal::new(Outcome::NotRunning, "the link was turned off"));
        }
        let record = self.peers.get(peer).ok().flatten();
        record
            .filter(|record| record.grants.contains(LOGINS))
            .map(|record| Paired::from(&record))
            .ok_or_else(|| {
                Refusal::new(Outcome::Unpaired, "this browser is not paired with Guácara")
            })
    }

    fn logins_stream(&self, stream: &dyn LinkStream, peer: &str) {
        let answer = match receive::<Request>(stream, REQUEST_WAIT) {
            Some(request) => {
                let answer = self.answer(peer, &request, &|| stream.life() == StreamLife::Gone);
                if matches!(request, Request::Save { .. }) {
                    tracing::info!(
                        target: "guacara::served",
                        peer,
                        request = "save",
                        outcome = ?answer.outcome,
                        why = answer.why.as_deref().unwrap_or_default(),
                        "a browser's request"
                    );
                }
                answer
            }
            None => Answer::not(Outcome::Failed, "not a request this app knows"),
        };
        if send(stream, &answer) {
            let _ = stream.receive(Some(ANSWER_WAIT));
        }
    }

    fn pair_stream(&self, stream: &dyn LinkStream, peer: &str, code: &str) {
        let answer = match receive::<Pairing>(stream, REQUEST_WAIT) {
            Some(pairing) => self.pair(peer, &pairing, code, &|| stream.life() == StreamLife::Gone),
            None => Answer::not(Outcome::Failed, "not a request this app knows"),
        };
        if send(stream, &answer) {
            let _ = stream.receive(Some(ANSWER_WAIT));
        }
    }

    fn who_stream(&self, stream: &dyn LinkStream) {
        let answer = match receive::<Who>(stream, REQUEST_WAIT) {
            Some(Who {}) if self.stopped.load(Ordering::SeqCst) => {
                Answer::not(Outcome::NotRunning, "the link was turned off")
            }
            Some(Who {}) => self.named(),
            None => Answer::not(Outcome::Failed, "not a request this app knows"),
        };
        if send(stream, &answer) {
            let _ = stream.receive(Some(ANSWER_WAIT));
        }
    }

    fn named(&self) -> Answer {
        let mut answer = Answer::done();
        answer.app = Some(self.app.clone());
        answer.name = Some(self.name.clone());
        answer
    }

    fn pair(&self, peer: &str, pairing: &Pairing, code: &str, gone: &dyn Fn() -> bool) -> Answer {
        let mut name = plain(&pairing.name, MAX_NAME);
        if name.is_empty() {
            "A browser".clone_into(&mut name);
        }
        let subject = Subject::Pair {
            browser: name.clone(),
            code: code.to_owned(),
        };
        if let Err(refusal) = self.ask(subject, PAIR_WAIT, gone) {
            return refusal.into();
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let record = PeerRecord::new(peer)
            .granting(LOGINS)
            .claiming(NAME, &name)
            .claiming(PAIRED_AT, &now.to_string());
        if self.peers.put(&record).is_err() {
            return Answer::not(Outcome::Failed, "the pairing could not be kept");
        }
        self.named()
    }

    fn ask(
        &self,
        subject: Subject,
        wait: Duration,
        gone: &dyn Fn() -> bool,
    ) -> Result<Verdict, Refusal> {
        match self.asking.ask(subject, wait, gone) {
            accepted @ (Verdict::Yes | Verdict::Save(_)) => Ok(accepted),
            Verdict::No => Err(Refusal::new(Outcome::Refused, "refused in Guácara")),
            Verdict::TimedOut => Err(Refusal::new(
                Outcome::TimedOut,
                "nobody answered in Guácara in time",
            )),
            Verdict::Busy => Err(Refusal::new(
                Outcome::Busy,
                "Guácara is asking about something else: answer that first",
            )),
            Verdict::Gone => Err(Refusal::new(Outcome::Failed, "the link has ended")),
        }
    }

    /// Answers one request of the browser `peer`.
    fn answer(&self, peer: &str, request: &Request, gone: &dyn Fn() -> bool) -> Answer {
        let paired = match self.paired(peer) {
            Ok(paired) => paired,
            Err(refusal) => return refusal.into(),
        };
        if matches!(request, Request::Show {}) {
            self.asking.show();
            return Answer::done();
        }
        let person = AtTheApp {
            shared: self,
            peer,
            gone,
        };
        self.desk.answer(&paired.name, request, &person)
    }
}

/// The person in front of the app, asked about what the browser `peer` wants.
struct AtTheApp<'a> {
    shared: &'a Shared,
    peer: &'a str,
    gone: &'a dyn Fn() -> bool,
}

impl Person for AtTheApp<'_> {
    fn ask(&self, subject: Subject) -> Result<Verdict, Refusal> {
        self.shared.ask(subject, FILL_WAIT, self.gone)
    }

    fn allows(&self) -> Result<(), Refusal> {
        self.shared.paired(self.peer).map(drop)
    }
}
