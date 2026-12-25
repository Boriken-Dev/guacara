//! The system's own store, through `keyring-core` and the store of the operating system this is built for.

use alloc::sync::Arc;
use core::fmt;
use core::time::Duration;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use keyring_core::{CredentialStore, Entry, Error as KeyError};
use zeroize::Zeroizing;

use crate::vault::{Fault, Vault};

/// The variable that makes every call answer unavailable instead of opening the real store: a host's test harness
/// sets it so no test reaches a person's credentials.
pub const NO_REAL_STORE: &str = "GUACARA_NO_REAL_STORE";

/// How many times a call is made again after the platform failed it, and how long to wait between.
const RETRIES: u32 = 3;
const PAUSE: Duration = Duration::from_millis(150);

/// The store this process opened, and the one call being made on it: Credential Manager answers "no such
/// credential" for an entry that is there when two threads call it at once, so one call goes at a time.
static STORE: Mutex<Option<Arc<CredentialStore>>> = Mutex::new(None);

/// The store of the operating system this is built for, under one service.
pub(crate) struct Real {
    /// The service as the store sees it: percent-encoded, so it holds no `.`.
    service: String,
    /// Set when this instance must not open the store at all, and why.
    refusal: Option<&'static str>,
}

impl fmt::Debug for Real {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Real")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

impl Real {
    /// The store, opened on the first call.
    pub(crate) fn new(service: &str) -> Self {
        Self {
            service: service.to_owned(),
            refusal: None,
        }
    }

    /// A store that is never opened: every call answers unavailable with `why`.
    pub(crate) fn refusing(service: &str, why: &'static str) -> Self {
        Self {
            service: service.to_owned(),
            refusal: Some(why),
        }
    }

    /// Runs `call` on the opened store, one call at a time, after checking nothing forbids opening it.
    fn with_store<T>(
        &self,
        call: impl Fn(&Arc<CredentialStore>) -> Result<T, KeyError>,
    ) -> Result<T, Fault> {
        if let Some(why) = self.refusal {
            return Err(Fault::Unavailable(why.to_owned()));
        }
        if std::env::var_os(NO_REAL_STORE).is_some_and(|value| value == "1") {
            return Err(Fault::Unavailable(format!(
                "the system's store is not opened: {NO_REAL_STORE} is set"
            )));
        }
        let mut held: MutexGuard<'_, Option<Arc<CredentialStore>>> =
            STORE.lock().unwrap_or_else(PoisonError::into_inner);
        if held.is_none() {
            *held = Some(open()?);
        }
        let Some(store) = held.as_ref() else {
            return Err(Fault::Unreachable);
        };
        let mut tried = 0;
        loop {
            match call(store) {
                Err(KeyError::PlatformFailure(_)) if tried < RETRIES => {
                    tried += 1;
                    std::thread::sleep(PAUSE);
                }
                Ok(done) => return Ok(done),
                Err(error) => return Err(fault_of(&error)),
            }
        }
    }

    fn entry(&self, store: &Arc<CredentialStore>, user: &str) -> Result<Entry, KeyError> {
        // Windows would keep an entry for the whole enterprise by default; this one stays on this machine.
        let modifiers: HashMap<&str, &str> = if cfg!(windows) {
            HashMap::from([("persistence", "local")])
        } else {
            HashMap::new()
        };
        store.build(&self.service, user, Some(&modifiers))
    }
}

/// The store of the system, once, for this process.
fn open() -> Result<Arc<CredentialStore>, Fault> {
    #[cfg(windows)]
    let opened = windows_native_keyring_store::Store::new();
    #[cfg(target_os = "macos")]
    let opened = apple_native_keyring_store::keychain::Store::new();
    #[cfg(all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    ))]
    let opened = zbus_secret_service_keyring_store::Store::new();
    #[cfg(any(windows, all(unix, not(any(target_os = "ios", target_os = "android")))))]
    {
        opened
            .map(|store| store as Arc<CredentialStore>)
            .map_err(|error| match fault_of(&error) {
                Fault::Locked => Fault::Locked,
                _ => Fault::Unavailable("the system's store did not open".to_owned()),
            })
    }
    #[cfg(not(any(windows, all(unix, not(any(target_os = "ios", target_os = "android"))))))]
    {
        Err(Fault::Unavailable(
            "this system has no store this provider knows".to_owned(),
        ))
    }
}

fn fault_of(error: &KeyError) -> Fault {
    match error {
        KeyError::NoStorageAccess(_) => Fault::Locked,
        KeyError::TooLong(..) | KeyError::Invalid(..) => Fault::Refused,
        KeyError::NotSupportedByStore(_) => {
            Fault::Unavailable("the system's store does not do that".to_owned())
        }
        KeyError::BadEncoding(_) => Fault::Damaged("an entry of the store is not bytes"),
        _ => Fault::Unreachable,
    }
}

impl Vault for Real {
    fn get(&self, user: &str) -> Result<Option<Zeroizing<Vec<u8>>>, Fault> {
        let read = self.with_store(|store| match self.entry(store, user)?.get_secret() {
            Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
            Err(KeyError::NoEntry) => Ok(None),
            Err(error) => Err(error),
        })?;
        Ok(read)
    }

    fn set(&self, user: &str, bytes: &[u8]) -> Result<(), Fault> {
        self.with_store(|store| self.entry(store, user)?.set_secret(bytes))
    }

    fn delete(&self, user: &str) -> Result<(), Fault> {
        self.with_store(|store| match self.entry(store, user)?.delete_credential() {
            Ok(()) | Err(KeyError::NoEntry) => Ok(()),
            Err(error) => Err(error),
        })
    }

    fn can_list(&self) -> bool {
        cfg!(any(
            windows,
            target_os = "macos",
            all(unix, not(any(target_os = "ios", target_os = "android")))
        ))
    }

    fn users(&self) -> Result<Vec<String>, Fault> {
        let pattern = format!(r"\.{}$", self.service);
        self.with_store(|store| {
            let spec: HashMap<&str, &str> = if cfg!(windows) {
                HashMap::from([("pattern", pattern.as_str())])
            } else {
                HashMap::from([("service", self.service.as_str())])
            };
            let found = store.search(&spec)?;
            Ok(found
                .iter()
                .filter_map(Entry::get_specifiers)
                .filter(|(service, _)| *service == self.service)
                .map(|(_, user)| user)
                .collect())
        })
    }
}
