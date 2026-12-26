//! Pairing two machines: one shows a PIN, a person types it at the other, and each learns the other's key.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use core::time::Duration;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use cabuya::auth::{Proof, Trust};
use cabuya::pairing::{self, Answered, PairingHost, Waiting};
use coqui_peer::pair::{CodeAlphabet, Pin};
use coqui_peer::{PeerId, TrustStore};
use coqui_transport::Channel as _;

use crate::wire::{PROOF_MESSAGE, PROOF_WITHIN, connect, over};
use crate::{Error, Identity};

/// The PIN a person types at the other machine.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct Shown<'a> {
    /// The PIN. It pairs one machine and is then spent.
    pub pin: &'a str,
    /// How many seconds it stands.
    pub seconds: u64,
}

impl core::fmt::Debug for Shown<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Shown")
            .field("seconds", &self.seconds)
            .finish_non_exhaustive()
    }
}

fn failed(error: impl core::fmt::Display) -> Error {
    Error::Pairing {
        why: error.to_string(),
    }
}

/// Where a pairing keeps the other's public key while it runs: a directory of its own, gone with it. Who is paired is
/// the caller's to keep.
struct Keys {
    dir: PathBuf,
    store: TrustStore,
}

impl Keys {
    fn new(beside: &Path) -> Result<Self, Error> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = beside.join(format!(
            "pairing-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let store = TrustStore::open(&dir).map_err(failed)?;
        Ok(Self { dir, store })
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Shows a PIN through `show` and waits at `listener` for the machine it is typed at, until the PIN is spent or expires,
/// or `stop` is raised. Answers that machine's id. `work` is a directory to keep its public key in meanwhile.
///
/// # Errors
///
/// [`Error::Pairing`] when nobody paired.
pub fn pair_answer(
    listener: &TcpListener,
    identity: &Identity,
    work: &Path,
    stop: &Arc<AtomicBool>,
    show: impl FnOnce(Shown<'_>),
) -> Result<PeerId, Error> {
    let keys = Keys::new(work)?;
    let desk = Arc::new(pairing::desk().map_err(failed)?);
    let shown = desk.show_pin().map_err(failed)?;
    let left = shown
        .expires
        .duration_since(SystemTime::now())
        .unwrap_or(Duration::ZERO);
    show(Shown {
        pin: shown.pin.as_str(),
        seconds: left.as_secs(),
    });
    listener.set_nonblocking(true).map_err(failed)?;
    let mut waiting = Waiting::default();
    waiting.timeout = left;
    waiting.cancelled = Some(Arc::clone(stop));
    let accept = || match listener.accept() {
        Ok((stream, source)) => {
            let (identity, store, desk) = (identity.clone(), keys.store.clone(), Arc::clone(&desk));
            let job: pairing::Job<PeerId> = Box::new(move || {
                stream
                    .set_nonblocking(false)
                    .map_err(|error| error.kind().to_string())?;
                let wire = over(stream).map_err(|error| error.to_string())?;
                // This listener only pairs: a machine that proves itself instead is turned away.
                let answered = Proof::builder(identity.0.clone())
                    .initiators(Trust::pinned(Vec::<PeerId>::new()))
                    .build()
                    .map_err(|error| error.to_string())
                    .and_then(|proof| {
                        let host = PairingHost {
                            identity: &identity.0,
                            store: &store,
                            desk: &desk,
                        };
                        pairing::answer(
                            &wire,
                            &proof,
                            PROOF_MESSAGE,
                            Some(host),
                            Some(source),
                            PROOF_WITHIN,
                        )
                        .map_err(|error| error.to_string())
                    });
                wire.close();
                match answered? {
                    Answered::Paired(paired) => Ok(paired.peer.id()),
                    _ => Err("it did not ask to pair".to_owned()),
                }
            });
            Ok(Some(job))
        }
        Err(error) if error.kind() == ErrorKind::WouldBlock => {
            std::thread::sleep(Duration::from_millis(50));
            Ok(None)
        }
        Err(error) => Err(error.kind().to_string()),
    };
    let paired = pairing::wait_for_pairing(&desk, &waiting, accept, |why| {
        tracing::warn!("a pairing failed: {why}");
    });
    desk.clear_pin();
    paired.map_err(failed)
}

/// Pairs with the machine that shows `pin` at `address` and answers its id. `work` is as in [`pair_answer`].
///
/// # Errors
///
/// [`Error::Unreachable`]; [`Error::Pairing`] for a PIN that is not one, is wrong or is spent.
pub fn pair_join(
    address: &str,
    identity: &Identity,
    pin: &str,
    work: &Path,
) -> Result<PeerId, Error> {
    let pin =
        Pin::parse(&CodeAlphabet::pin(), pin.trim()).map_err(|_| failed("that is not a PIN"))?;
    let keys = Keys::new(work)?;
    let wire = connect(address)?;
    let paired = pairing::join_shared(&wire, &identity.0, pin, &keys.store, PROOF_WITHIN);
    wire.close();
    paired.map(|paired| paired.peer.id()).map_err(failed)
}
