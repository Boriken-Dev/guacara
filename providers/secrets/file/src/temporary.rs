//! The same sealed file with its bytes in memory: a vault for as long as the program runs.

use alloc::sync::Arc;
use core::fmt;
use core::time::Duration;
use std::path::PathBuf;
use std::sync::Mutex;

use guacara_api::error::{bad_value, internal, unsupported};
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{FromValue, Provider, Schema, ToValue, Value};
use guacara_api::{
    Acted, Acting, Answer, Holding, Host, Listed, Listing, Lock, Locking, Looked, Looking, Outcome,
    Placed, Placing, ProviderInfo, Reading, Removing, SecretProvider, Stating, Unlocking, Vaulted,
    Vaulting, Writing, Written,
};
use guacara_sealed::{NewSlot, Place, SlotKind};
use zeroize::Zeroizing;

use crate::book::Book;
use crate::kept::Lent;
use crate::own::{self, PASSPHRASE, SET_PASSWORD};
use crate::{FileStore, Opened, State, fault};

/// What an instance of the temporary provider is built from. Every setting has a default.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct TemporarySettings {
    /// How many seconds after it was opened the instance locks itself, once it has a password; never when absent.
    #[schema(
        title = "Lock after",
        description = "How many seconds after it was opened this vault locks itself, once you gave it a password. Leave empty to keep it open.",
        format = "seconds",
        advanced
    )]
    pub locks_after_secs: Option<u64>,
}

/// A provider that keeps its items in memory, sealed as [`FileStore`] seals its file, and forgets them when it is dropped.
///
/// It is open and empty when built. Nothing locks it until the action [`SET_PASSWORD`] gives it a password; from then on it
/// locks and opens as a file does. Nothing of it is ever written to a disk.
#[derive(Provider)]
#[provider(
    SecretProvider,
    config = TemporarySettings,
    id = "temporary",
    name = "Temporary",
    crate = ::guacara_api::guatiao
)]
pub struct Temporary(FileStore);

impl fmt::Debug for Temporary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Temporary")
            .field("locks_after", &self.0.locks_after)
            .finish_non_exhaustive()
    }
}

impl TryFrom<TemporarySettings> for Temporary {
    type Error = ProviderError;

    fn try_from(settings: TemporarySettings) -> Result<Self, ProviderError> {
        if settings.locks_after_secs == Some(0) {
            return Err(bad_value("locks_after_secs must be at least 1"));
        }
        // A sealed file has at least one slot. Nobody keeps this key: the instance stays open until it has a password.
        let mut key = Zeroizing::new([0u8; 32]);
        getrandom::fill(key.as_mut_slice())
            .map_err(|_| internal("the system gave no random bytes"))?;
        let memory = Arc::new(Lent::default());
        let mut sealed =
            guacara_sealed::create(Place::Kept(memory.clone()), NewSlot::key(own::KEY, &key))
                .map_err(|error| fault(&error))?;
        sealed
            .write(&Book::default().encode()?)
            .map_err(|error| fault(&error))?;
        Ok(Self(FileStore {
            path: PathBuf::new(),
            lent: Some(memory),
            at_the_host: false,
            create: false,
            locks_after: settings.locks_after_secs.map(Duration::from_secs),
            key: None,
            state: Mutex::new(State {
                open: Some(Opened {
                    sealed,
                    until: None,
                }),
                locked_by_hand: false,
            }),
        }))
    }
}

/// Whether a password opens it. Only an instance that has one is ever closed.
fn has_password(state: &State) -> bool {
    state.open.as_ref().is_none_or(|open| {
        open.sealed
            .slots()
            .iter()
            .any(|slot| slot.kind == SlotKind::Password)
    })
}

impl Temporary {
    fn has_password(&self) -> bool {
        has_password(&self.0.state())
    }

    fn locks(&self) -> Result<(), ProviderError> {
        if self.has_password() {
            Ok(())
        } else {
            Err(unsupported("this vault has no password yet"))
        }
    }

    /// Seals the items under a new master key, which the given password alone opens.
    fn set_password(&self, request: &Acting) -> Result<Acted, ProviderError> {
        let given = own::first_password(request)?;
        let mut state = self.0.state();
        if has_password(&state) {
            return Ok(Acted::not(
                Outcome::Conflict,
                "it already has a password",
                None,
            ));
        }
        if let Some(open) = state.open.as_mut() {
            open.sealed
                .rekey(&[NewSlot::password(PASSPHRASE, given.expose().as_bytes())])
                .map_err(|error| fault(&error))?;
            open.until = self.0.until();
        }
        Ok(Acted::done(None))
    }
}

impl SecretProvider for Temporary {
    fn describe(&self) -> Result<ProviderInfo, ProviderError> {
        let mut info = self.0.describe()?;
        "Temporary".clone_into(&mut info.title);
        info.description = Some(
            "Items kept encrypted in memory only. They are gone when the program closes, or when this vault's name or settings change."
                .to_owned(),
        );
        info.can_lock = self.has_password();
        Ok(info)
    }

    fn state(&self, request: Stating, host: &dyn Host) -> Result<Lock, ProviderError> {
        if self.has_password() {
            SecretProvider::state(&self.0, request, host)
        } else {
            Ok(Lock::unlocked().with_actions(own::first_actions()))
        }
    }

    fn unlock(&self, request: Unlocking, host: &dyn Host) -> Result<Value, ProviderError> {
        self.locks()?;
        self.0.unlock(request, host)
    }

    fn lock(&self, request: Locking, host: &dyn Host) -> Result<Lock, ProviderError> {
        self.locks()?;
        self.0.lock(request, host)
    }

    fn act(&self, request: Acting, host: &dyn Host) -> Result<Value, ProviderError> {
        if request.item.is_none() && request.action == SET_PASSWORD {
            return self.set_password(&request)?.to_answer();
        }
        if !self.has_password() {
            return Err(bad_value(
                "the one action of this vault is set_password, until it has one",
            ));
        }
        self.0.act(request, host)
    }

    fn vaults(&self, request: Vaulting, host: &dyn Host) -> Result<Vaulted, ProviderError> {
        self.0.vaults(request, host)
    }

    fn read(&self, request: Reading, host: &dyn Host) -> Result<Value, ProviderError> {
        self.0.read(request, host)
    }

    fn list(&self, request: Listing, host: &dyn Host) -> Result<Listed, ProviderError> {
        self.0.list(request, host)
    }

    fn look(&self, request: Looking, host: &dyn Host) -> Result<Looked, ProviderError> {
        self.0.look(request, host)
    }

    fn places(&self, request: Placing, host: &dyn Host) -> Result<Placed, ProviderError> {
        self.0.places(request, host)
    }

    fn write(&self, request: Writing, host: &dyn Host) -> Result<Value, ProviderError> {
        self.0.write(request, host)
    }

    fn remove(&self, request: Removing, host: &dyn Host) -> Result<Written, ProviderError> {
        self.0.remove(request, host)
    }

    fn hold(&self, request: Holding, host: &dyn Host) -> Result<Value, ProviderError> {
        self.0.hold(request, host)
    }
}

#[cfg(test)]
mod tests {
    use guacara_api::Field;
    use guacara_api::testing::NoHost;
    use guacara_sealed::Kept as _;

    use super::*;

    #[test]
    fn what_is_held_in_memory_shows_no_item() {
        let store = Temporary::try_from(TemporarySettings::default()).expect("built");
        let mut request = Writing::default();
        request.item = Some("marker-of-the-item".to_owned());
        request.fields = vec![Field::new("password", "marker-of-the-value")];
        store.write(request, &NoHost).expect("answers");

        let memory = store.0.lent.as_ref().expect("it is in memory");
        let bytes = memory.read().expect("read").expect("made");
        for marker in [
            &b"marker-of-the-item"[..],
            b"marker-of-the-value",
            b"password",
        ] {
            assert!(!bytes.windows(marker.len()).any(|part| part == marker));
        }
    }
}
