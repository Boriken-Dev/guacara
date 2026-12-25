//! The Secret Service on the session bus (GNOME Keyring, KWallet).
//!
//! The store crate prompts and waits inside any call on a locked collection, and a bus with no service on it can
//! make a call wait for the bus's own time-out. So before a call this reads the default collection's `Locked`
//! property (a property read: no item is opened and nothing is prompted), answers at once when there is no service
//! or the collection is locked, and bounds the call itself, because the collection can lock between the two.
//! What it learns is kept for a short time so a run of calls does not connect each time.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Instant;

use secret_service::blocking::SecretService;
use secret_service::{EncryptionType, Error as SsError};

use crate::vault::{Fault, Requested, Standing};

/// How long reading the collection's lock may take before the service counts as not there.
const PROBE_LIMIT: Duration = Duration::from_secs(3);
/// How long a service found missing is believed to be missing.
const ABSENT_FOR: Duration = Duration::from_secs(10);
/// How long an open collection is believed to stay open.
const OPEN_FOR: Duration = Duration::from_secs(2);

const NO_SERVICE: &str = "there is no Secret Service on the session bus";

/// What one instance has seen of the bus, and the window it asked for.
#[derive(Debug, Default)]
pub(crate) struct Native {
    seen: Mutex<Seen>,
    window: Arc<Window>,
}

#[derive(Debug, Default)]
struct Seen {
    absent_until: Option<Instant>,
    open_until: Option<Instant>,
}

/// The window the system shows to open the collection: whether it is up, and whether the last one was closed
/// without opening it.
#[derive(Debug, Default)]
struct Window {
    up: AtomicBool,
    dismissed: AtomicBool,
}

/// Reads the default collection's lock on a connection of its own.
fn read_standing() -> Result<Standing, Fault> {
    let unavailable = || Fault::Unavailable(NO_SERVICE.to_owned());
    let service = SecretService::connect(EncryptionType::Plain).map_err(|_| unavailable())?;
    match service.get_collection_by_alias("default") {
        Ok(collection) => match collection.is_locked() {
            Ok(true) => Ok(Standing::Locked),
            Ok(false) => Ok(Standing::Open),
            Err(_) => Err(unavailable()),
        },
        Err(SsError::NoResult) => Ok(Standing::NoKeyring),
        Err(_) => Err(unavailable()),
    }
}

/// Asks the system to unlock the default collection, which waits for the person: run on a thread of its own.
fn unlock_collection() -> bool {
    let Ok(service) = SecretService::connect(EncryptionType::Plain) else {
        return false;
    };
    service
        .get_collection_by_alias("default")
        .and_then(|collection| collection.unlock())
        .is_ok()
}

impl Native {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Runs `work` on a thread of its own and waits `limit` for it; past that the call did not answer and the
    /// thread is left to end by itself.
    pub(crate) fn limited<T: Send + 'static>(
        &self,
        limit: Duration,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Fault> {
        let (sender, receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name("guacara-secret-service".to_owned())
            .spawn(move || {
                let _ = sender.send(work());
            })
            .map_err(|_| Fault::Damaged("a thread for the store could not be started"))?;
        receiver.recv_timeout(limit).map_err(|_| Fault::Unreachable)
    }

    /// Whether a call to the store may go ahead: not when there is no service or the collection is locked, which
    /// the call would otherwise wait on.
    pub(crate) fn before_call(&self) -> Result<(), Fault> {
        match self.is_locked()? {
            Standing::Open | Standing::Unknown => Ok(()),
            Standing::Locked | Standing::NoKeyring => Err(Fault::Locked),
        }
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn is_locked(&self) -> Result<Standing, Fault> {
        let now = Instant::now();
        {
            let seen = self.seen();
            if seen.absent_until.is_some_and(|until| now < until) {
                return Err(Fault::Unavailable(NO_SERVICE.to_owned()));
            }
            if seen.open_until.is_some_and(|until| now < until) {
                return Ok(Standing::Open);
            }
        }
        // A service that does not answer in time is as good as none.
        let read = self
            .limited(PROBE_LIMIT, read_standing)
            .unwrap_or_else(|_| Err(Fault::Unavailable(NO_SERVICE.to_owned())));
        let mut seen = self.seen();
        match &read {
            Err(Fault::Unavailable(_)) => seen.absent_until = Some(now + ABSENT_FOR),
            Ok(Standing::Open) => {
                seen.absent_until = None;
                seen.open_until = Some(now + OPEN_FOR);
            }
            _ => {
                seen.absent_until = None;
                seen.open_until = None;
            }
        }
        read
    }

    pub(crate) fn request_unlock(&self) -> Result<Requested, Fault> {
        match self.is_locked()? {
            Standing::Open => Ok(Requested::Open),
            // No keyring: the first password a person gives makes one, when the store is next written.
            Standing::NoKeyring | Standing::Unknown => Ok(Requested::ByUse),
            Standing::Locked => {
                if self.window.dismissed.swap(false, Ordering::SeqCst) {
                    return Ok(Requested::Dismissed);
                }
                if self.window.up.swap(true, Ordering::SeqCst) {
                    return Ok(Requested::Asked);
                }
                let window = Arc::clone(&self.window);
                let started = std::thread::Builder::new()
                    .name("guacara-secret-service-window".to_owned())
                    .spawn(move || {
                        let opened = unlock_collection();
                        window.dismissed.store(!opened, Ordering::SeqCst);
                        window.up.store(false, Ordering::SeqCst);
                    });
                if started.is_err() {
                    self.window.up.store(false, Ordering::SeqCst);
                    return Err(Fault::Damaged(
                        "a thread for the system's window could not be started",
                    ));
                }
                Ok(Requested::Asked)
            }
        }
    }
}
