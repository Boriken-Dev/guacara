#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::sync::Arc;
use core::fmt;
use core::hash::BuildHasher;
use std::collections::hash_map::RandomState;

use guacara_api::error::{bad_value, internal, unsupported};
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{Provider, Value};
use guacara_api::{
    Answer, Host, Listed, Listing, Lock, Looked, Looking, Outcome, ProviderInfo, Read, Reading,
    Removing, SecretProvider, Stating, Writing, Written,
};
use percent_encoding::utf8_percent_encode;

mod items;
mod keep;
mod lock;
mod real;
mod record;
mod settings;
mod vault;

#[cfg(test)]
mod tests;

pub use real::NO_REAL_STORE;
pub use settings::SystemSettings;

use keep::{Keep, SAFE, id_fits};
use real::Real;
use record::Record;
use vault::Fault;

/// The most of a service's escaped form: the store limits how long an entry's name may be.
const LONGEST_SERVICE: usize = 64;
/// The most items one page holds when the caller names no limit.
const PAGE: usize = 100;
/// The most items one page holds.
const MOST: usize = 1000;

/// What a caller is told when the store is locked: only a person at the system can open it.
const LOCKED: &str = "the system's store is locked: open it in the system";

/// A provider over the system's own credential store: Credential Manager on Windows, the Keychain on macOS and the
/// Secret Service on Linux.
///
/// Built from [`SystemSettings`]. An item is one entry-set of the store, kept as one encoded record, so its fields,
/// their kinds, its hosts and its title survive.
#[derive(Provider)]
#[provider(
    SecretProvider,
    config = SystemSettings,
    id = "system",
    name = "System store",
    crate = ::guacara_api::guatiao
)]
pub struct System {
    keep: Keep,
}

impl fmt::Debug for System {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("System").finish_non_exhaustive()
    }
}

/// The service as the store sees it: escaped, so it holds none of the characters the entry names are split at.
fn escaped(service: &str) -> String {
    utf8_percent_encode(service, SAFE).to_string()
}

impl TryFrom<SystemSettings> for System {
    type Error = ProviderError;

    fn try_from(settings: SystemSettings) -> Result<Self, ProviderError> {
        let service = settings.service.trim();
        if service.is_empty() || service.chars().any(char::is_control) {
            return Err(bad_value(
                "service must name a namespace, as text with no control character",
            ));
        }
        let escaped = escaped(service);
        if escaped.len() > LONGEST_SERVICE {
            return Err(bad_value("service is too long"));
        }
        // A test process never opens the system's store: it would be a person's own credentials.
        let vault: Arc<dyn vault::Vault> = if cfg!(test) {
            Arc::new(Real::refusing(
                &escaped,
                "the system's store is not opened in a test process",
            ))
        } else {
            Arc::new(Real::new(&escaped))
        };
        Ok(Self {
            keep: Keep::new(vault, &lock::data_dir(), service),
        })
    }
}

/// How a fault of the store reads as the answer to a call: its outcome, what is said, and whether only a person can
/// help. A damaged entry is the provider's fault, not an outcome.
fn trouble(fault: Fault) -> Result<(Outcome, String, bool), ProviderError> {
    Ok(match fault {
        Fault::Locked => (Outcome::Locked, LOCKED.to_owned(), true),
        Fault::Unavailable(why) => (Outcome::Unavailable, why, false),
        Fault::Unreachable => (
            Outcome::Unreachable,
            "the system's store did not answer just now".to_owned(),
            false,
        ),
        Fault::Refused => (
            Outcome::Refused,
            "the system's store refused an entry".to_owned(),
            false,
        ),
        Fault::Damaged(why) => return Err(internal(why)),
    })
}

/// A new item's id: random, so two processes making one at once never pick the same.
fn fresh_id() -> String {
    let (a, b) = (RandomState::new(), RandomState::new());
    format!("item-{:016x}{:016x}", a.hash_one(0u8), b.hash_one(1u8))
}

impl System {
    fn read_item(&self, request: &Reading) -> Result<Read, ProviderError> {
        let found = match self.keep.read(&request.item) {
            Ok(found) => found,
            Err(fault) => {
                let (outcome, why, person) = trouble(fault)?;
                let read = Read::not(outcome, why);
                return Ok(if person {
                    read.needing_a_person()
                } else {
                    read
                });
            }
        };
        let Some((head, record)) = found else {
            return Ok(Read::not(Outcome::Missing, "no such item"));
        };
        let revision = head.revision.to_string();
        if request.unless_revision.as_deref() == Some(revision.as_str()) {
            return Ok(Read::unchanged(revision.as_str()).with_revision(revision, None, None));
        }
        let mut fields = Vec::new();
        if request.fields.is_empty() {
            if let Some(stored) = items::main_field(&record)
                .and_then(|name| record.fields.iter().find(|field| field.name == name))
            {
                fields.push(items::field_of(stored));
            }
        } else {
            for name in &request.fields {
                if let Some(stored) = record.fields.iter().find(|field| &field.name == name) {
                    fields.push(items::field_of(stored));
                }
            }
        }
        Ok(Read::of(fields).with_revision(revision, None, None))
    }

    fn list_items(&self, request: &Listing) -> Result<Listed, ProviderError> {
        let ids = match self.keep.ids() {
            Ok(ids) => ids,
            Err(fault) => return not_listed(fault),
        };
        let limit = request
            .limit
            .map_or(PAGE, |limit| usize::try_from(limit).unwrap_or(MOST))
            .clamp(1, MOST);
        let mut listed: Vec<guacara_api::ItemInfo> = Vec::new();
        let mut next = None;
        for id in ids.iter().filter(|id| {
            request
                .after
                .as_deref()
                .is_none_or(|after| id.as_str() > after)
        }) {
            let (head, record) = match self.keep.read(id) {
                Ok(Some(found)) => found,
                // Taken away since the names were listed, or not an item this provider wrote.
                Ok(None) | Err(Fault::Damaged(_)) => continue,
                Err(fault) => return not_listed(fault),
            };
            if !request
                .query
                .as_deref()
                .is_none_or(|query| items::holds(id, &record, query))
                || !request
                    .host
                    .as_deref()
                    .is_none_or(|host| items::is_for(&record, host))
            {
                continue;
            }
            if listed.len() == limit {
                next = listed.last().map(|last| last.id.clone());
                break;
            }
            listed.push(items::info(id, &record, head.revision));
        }
        Ok(Listed::of(listed, next))
    }

    fn write_item(&self, request: Writing) -> Result<Written, ProviderError> {
        if request.item.as_deref() == Some("") {
            return Err(bad_value("an item needs an id"));
        }
        if request.item.as_deref().is_some_and(|id| !id_fits(id)) {
            return Err(bad_value("an item's id is too long for the store"));
        }
        if request.fields.iter().any(|field| field.name.is_empty()) {
            return Err(bad_value("a field needs a name"));
        }
        if request.options.is_some() {
            return Err(bad_value("this provider takes no options"));
        }
        let outcome = (|| {
            let _held = self.keep.locked()?;
            let id = match request.item.clone() {
                Some(id) => id,
                None => loop {
                    let id = fresh_id();
                    if self.keep.head(&id)?.is_none() {
                        break id;
                    }
                },
            };
            let before = self.keep.read(&id)?;
            let current = before.as_ref().map(|(head, _)| head.revision.to_string());
            if request.create_only && current.is_some() {
                return Ok(Written::not(
                    Outcome::Conflict,
                    "the item is already there",
                    current,
                ));
            }
            if let Some(expect) = &request.expect
                && current.as_deref() != Some(expect.as_str())
            {
                return Ok(Written::not(
                    Outcome::Conflict,
                    "the item is not at the revision named",
                    current,
                ));
            }
            let (head, mut record) = match before {
                Some((head, record)) => (Some(head), record),
                None => (None, Record::new()),
            };
            if request.title.is_some() {
                record.title.clone_from(&request.title);
            }
            if let Some(kind) = &request.kind {
                record.kind.clone_from(kind);
            }
            if let Some(hosts) = &request.hosts {
                record.hosts.clone_from(hosts);
            }
            record
                .fields
                .retain(|field| !request.drop.contains(&field.name));
            for field in request.fields.iter().cloned() {
                let stored = items::stored_of(field);
                match record
                    .fields
                    .iter_mut()
                    .find(|kept| kept.name == stored.name)
                {
                    Some(kept) => *kept = stored,
                    None => record.fields.push(stored),
                }
            }
            let revision = self.keep.store(&id, &record, head)?;
            Ok(Written::done(Some(id), Some(revision.to_string())))
        })();
        settle(outcome, |outcome, why, person| {
            let mut written = Written::not(outcome, why, None);
            written.needs_person = person;
            written
        })
    }

    fn remove_item(&self, request: &Removing) -> Result<Written, ProviderError> {
        let outcome = (|| {
            let _held = self.keep.locked()?;
            let Some(head) = self.keep.head(&request.item)? else {
                return Ok(Written::not(Outcome::Missing, "no such item", None));
            };
            if let Some(expect) = &request.expect
                && head.revision.to_string() != *expect
            {
                return Ok(Written::not(
                    Outcome::Conflict,
                    "the item is not at the revision named",
                    Some(head.revision.to_string()),
                ));
            }
            self.keep.erase(&request.item, head)?;
            Ok(Written::done(Some(request.item.clone()), None))
        })();
        settle(outcome, |outcome, why, person| {
            let mut written = Written::not(outcome, why, None);
            written.needs_person = person;
            written
        })
    }
}

/// A listing that could not be made, as the store's fault says.
fn not_listed(fault: Fault) -> Result<Listed, ProviderError> {
    let (outcome, why, person) = trouble(fault)?;
    let mut listed = Listed::not(outcome, why);
    listed.needs_person = person;
    Ok(listed)
}

/// An answer, or the outcome a fault of the store reads as.
fn settle<T>(
    done: Result<T, Fault>,
    not: impl FnOnce(Outcome, String, bool) -> T,
) -> Result<T, ProviderError> {
    match done {
        Ok(answer) => Ok(answer),
        Err(fault) => {
            let (outcome, why, person) = trouble(fault)?;
            Ok(not(outcome, why, person))
        }
    }
}

impl SecretProvider for System {
    fn describe(&self) -> Result<ProviderInfo, ProviderError> {
        let mut info = ProviderInfo::new("System store");
        info.description = Some(
            "Items kept in the system's own credential store: Credential Manager, Keychain or Secret Service"
                .to_owned(),
        );
        info.can_list = self.keep.can_list();
        info.can_look = true;
        info.can_write = true;
        Ok(info)
    }

    fn read(&self, request: Reading, _host: &dyn Host) -> Result<Value, ProviderError> {
        self.read_item(&request)?.to_answer()
    }

    fn state(&self, _request: Stating, _host: &dyn Host) -> Result<Lock, ProviderError> {
        Ok(match self.keep.probe() {
            Ok(()) => Lock::unlocked(),
            Err(Fault::Locked) => Lock::locked(LOCKED, false),
            Err(Fault::Damaged(why)) => return Err(internal(why)),
            Err(Fault::Unavailable(why)) => Lock::unavailable(why),
            Err(Fault::Unreachable | Fault::Refused) => {
                Lock::unavailable("the system's store did not answer just now")
            }
        })
    }

    fn list(&self, request: Listing, _host: &dyn Host) -> Result<Listed, ProviderError> {
        if !self.keep.can_list() {
            return Err(unsupported("this system's store cannot list its entries"));
        }
        self.list_items(&request)
    }

    fn look(&self, request: Looking, _host: &dyn Host) -> Result<Looked, ProviderError> {
        Ok(match self.keep.read(&request.item) {
            Ok(Some((head, record))) => {
                Looked::of(items::info(&request.item, &record, head.revision))
            }
            Ok(None) => Looked::not(Outcome::Missing, "no such item"),
            Err(fault) => {
                let (outcome, why, person) = trouble(fault)?;
                let mut looked = Looked::not(outcome, why);
                looked.needs_person = person;
                looked
            }
        })
    }

    fn write(&self, request: Writing, _host: &dyn Host) -> Result<Value, ProviderError> {
        self.write_item(request)?.to_answer()
    }

    fn remove(&self, request: Removing, _host: &dyn Host) -> Result<Written, ProviderError> {
        self.remove_item(&request)
    }
}
