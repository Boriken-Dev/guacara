//! The cache in memory: what a read answered, kept until it must be asked again or must be forgotten.
//!
//! An entry holds its fields as `Secret` values, wiped when the entry is dropped. It is keyed by instance, item and
//! field (no field names the item's main field). It ends at the sooner of the provider's `expires_in` (the read's or
//! any field's) and the host's ceiling; `ask_again_in` says when the provider is asked again, and until then the
//! entry answers. Nothing read under a lease is ever kept.

use core::time::Duration;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use guacara_api::{Field, Read};

use crate::settings::CacheSettings;

/// Which read an entry answers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub(crate) instance: String,
    pub(crate) item: String,
    pub(crate) field: Option<String>,
}

struct Entry {
    fields: Vec<Field>,
    revision: Option<String>,
    ends: Instant,
    ask_again: Option<Instant>,
    // The lifetimes the provider gave, applied again when it answers `unchanged`.
    expires_in: Option<u64>,
    ask_again_in: Option<u64>,
}

/// What the cache knows about a read.
pub(crate) enum Lookup {
    /// Nothing, or what there was has ended.
    Miss,
    /// An entry that answers without asking the provider.
    Fresh(Read),
    /// An entry the provider is to be asked about again, by this revision.
    Due(Option<String>),
}

#[derive(Default)]
pub(crate) struct Cache {
    entries: Mutex<HashMap<Key, Entry>>,
}

impl core::fmt::Debug for Cache {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Cache").finish_non_exhaustive()
    }
}

impl Cache {
    fn held(&self) -> MutexGuard<'_, HashMap<Key, Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn lookup(&self, key: &Key, now: Instant) -> Lookup {
        let mut held = self.held();
        let Some(entry) = held.get(key) else {
            return Lookup::Miss;
        };
        if now >= entry.ends {
            held.remove(key);
            return Lookup::Miss;
        }
        match entry.ask_again {
            Some(at) if now >= at => Lookup::Due(entry.revision.clone()),
            _ => Lookup::Fresh(entry.answer(now)),
        }
    }

    /// The entry as an answer, when it has not ended: what a provider that is unreachable is answered with.
    pub(crate) fn kept(&self, key: &Key, now: Instant) -> Option<Read> {
        let held = self.held();
        held.get(key)
            .filter(|entry| now < entry.ends)
            .map(|entry| entry.answer(now))
    }

    /// Keeps what `read` answered, replacing any entry; or forgets the key when the answer has no lifetime.
    pub(crate) fn store(&self, key: Key, read: &Read, settings: &CacheSettings, now: Instant) {
        let mut seconds = settings.ceiling;
        if let Some(n) = read.expires_in {
            seconds = seconds.min(n);
        }
        for field in &read.fields {
            if let Some(n) = field.expires_in {
                seconds = seconds.min(n);
            }
        }
        let mut held = self.held();
        if seconds == 0 || read.fields.is_empty() {
            held.remove(&key);
            return;
        }
        if !held.contains_key(&key) {
            held.retain(|_, entry| now < entry.ends);
            if held.len() >= usize::try_from(settings.max_entries).unwrap_or(usize::MAX) {
                return;
            }
        }
        let ends = now + Duration::from_secs(seconds);
        let ask_again = read
            .ask_again_in
            .map(|n| (now + Duration::from_secs(n)).min(ends));
        held.insert(
            key,
            Entry {
                fields: read.fields.iter().map(crate::copy::field).collect(),
                revision: read.revision.clone(),
                ends,
                ask_again,
                expires_in: read.expires_in,
                ask_again_in: read.ask_again_in,
            },
        );
    }

    /// The provider said `unchanged`: the entry lives on, its times counted from now again.
    pub(crate) fn renew(
        &self,
        key: &Key,
        read: &Read,
        settings: &CacheSettings,
        now: Instant,
    ) -> Option<Read> {
        let mut held = self.held();
        let entry = held.get_mut(key)?;
        let ceiling = Duration::from_secs(settings.ceiling);
        let expires = read.expires_in.or(entry.expires_in);
        let again = read.ask_again_in.or(entry.ask_again_in);
        let mut seconds = Duration::from_secs(expires.unwrap_or(u64::MAX)).min(ceiling);
        for field in &entry.fields {
            if let Some(n) = field.expires_in {
                seconds = seconds.min(Duration::from_secs(n));
            }
        }
        let ends = now + seconds;
        entry.ends = ends;
        entry.ask_again = again.map(|n| (now + Duration::from_secs(n)).min(ends));
        entry.expires_in = expires;
        entry.ask_again_in = again;
        Some(entry.answer(now))
    }

    pub(crate) fn forget(&self, key: &Key) {
        self.held().remove(key);
    }

    pub(crate) fn forget_item(&self, instance: &str, item: &str) {
        self.held()
            .retain(|key, _| !(key.instance == instance && key.item == item));
    }

    pub(crate) fn forget_instance(&self, instance: &str) {
        self.held().retain(|key, _| key.instance != instance);
    }
}

impl Entry {
    fn answer(&self, now: Instant) -> Read {
        let mut read = Read::of(self.fields.iter().map(crate::copy::field).collect());
        let left = self.ends.saturating_duration_since(now).as_secs();
        read.revision.clone_from(&self.revision);
        read.expires_in = Some(left);
        read.ask_again_in = self
            .ask_again
            .map(|at| at.saturating_duration_since(now).as_secs());
        read
    }
}
