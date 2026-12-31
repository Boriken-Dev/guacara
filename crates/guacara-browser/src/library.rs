//! The vaults of a [`Guacara`] as a browser may use them.

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use guacara::Guacara;
use guacara_api::{Caller, ItemInfo, LockState, Looked, Looking, Outcome, Read, Reading, Writing};

use crate::desk::{Standing, Vaults};

/// The most pages of a listing taken at once.
const PAGES: usize = 50;
/// One page of a listing.
const PAGE: u32 = 1000;

/// The open vaults of a library: none is opened for a browser, and nobody is asked for a password.
pub struct OpenVaults {
    library: Box<dyn Fn() -> Guacara + Send + Sync>,
    who: String,
}

impl fmt::Debug for OpenVaults {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenVaults")
            .field("who", &self.who)
            .finish_non_exhaustive()
    }
}

impl OpenVaults {
    /// Those of the library `library` gives a handle on at each request; `who` is the name the calls are made under.
    pub fn new(
        who: impl Into<String>,
        library: impl Fn() -> Guacara + Send + Sync + 'static,
    ) -> Self {
        Self {
            library: Box::new(library),
            who: who.into(),
        }
    }

    /// Never attended, so that nothing a browser asks can put a password prompt in front of the person.
    fn caller(&self) -> Caller {
        Caller::new(&self.who)
    }

    fn handle(&self) -> Guacara {
        (self.library)().without_unlocking()
    }

    fn is_open(&self, guacara: &Guacara, vault: &str) -> bool {
        guacara
            .state(vault, &self.caller())
            .is_ok_and(|lock| lock.state == LockState::Unlocked)
    }
}

impl Vaults for OpenVaults {
    fn standing(&self) -> Standing {
        let mut standing = Standing::default();
        for info in self.handle().instances(&self.caller()) {
            match info.state {
                Some(LockState::Unlocked) => standing.open += 1,
                Some(LockState::Locked) => standing.locked += 1,
                _ => {}
            }
        }
        standing
    }

    fn items(&self) -> Vec<(String, ItemInfo)> {
        let guacara = self.handle();
        let mut items = Vec::new();
        for info in guacara.instances(&self.caller()) {
            if info.state != Some(LockState::Unlocked) {
                continue;
            }
            let mut after = None;
            for _ in 0..PAGES {
                let mut listing = guacara_api::Listing::default();
                listing.after.clone_from(&after);
                listing.limit = Some(PAGE);
                listing.caller = self.caller();
                let Ok(listed) = guacara.list(&info.name, listing) else {
                    break;
                };
                items.extend(
                    listed
                        .items
                        .into_iter()
                        .map(|each| (info.name.clone(), each)),
                );
                match listed.next {
                    Some(next) if after.as_ref() != Some(&next) => after = Some(next),
                    _ => break,
                }
            }
        }
        items
    }

    fn look(&self, vault: &str, item: &str) -> Looked {
        let guacara = self.handle();
        if !self.is_open(&guacara, vault) {
            return Looked::not(Outcome::Locked, "the vault is not open");
        }
        let mut looking = Looking::default();
        item.clone_into(&mut looking.item);
        looking.caller = self.caller();
        guacara
            .look(vault, looking)
            .unwrap_or_else(|error| Looked::not(Outcome::Unavailable, error.to_string()))
    }

    fn read(&self, vault: &str, item: &str, fields: Vec<String>) -> Read {
        let guacara = self.handle();
        if !self.is_open(&guacara, vault) {
            return Read::not(Outcome::Locked, "the vault is not open");
        }
        let mut reading = Reading::default();
        reading.item = item.to_owned();
        reading.fields = fields;
        reading.caller = self.caller();
        reading.caller.purpose = Some("fill a login in a web page".to_owned());
        guacara
            .read(vault, reading)
            .unwrap_or_else(|error| Read::not(Outcome::Unavailable, error.to_string()))
    }

    fn writable(&self) -> Vec<String> {
        let guacara = self.handle();
        let caller = self.caller();
        guacara
            .instances(&caller)
            .into_iter()
            .filter(|info| info.state == Some(LockState::Unlocked))
            .filter(|info| {
                guacara
                    .describe(&info.name, &caller)
                    .is_ok_and(|provider| provider.can_write)
            })
            .map(|info| info.name)
            .collect()
    }

    fn write(&self, vault: &str, mut writing: Writing) -> Outcome {
        let guacara = self.handle();
        if !self.is_open(&guacara, vault) {
            return Outcome::Locked;
        }
        writing.caller = self.caller();
        writing.caller.purpose = Some("save a login from a web page".to_owned());
        if !guacara
            .describe(vault, &writing.caller)
            .is_ok_and(|provider| provider.can_write)
        {
            return Outcome::Refused;
        }
        guacara
            .write(vault, writing)
            .map_or(Outcome::Unavailable, |written| written.outcome)
    }
}
