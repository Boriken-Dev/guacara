//! The cache's offline copy: its entries in a sealed file, as one Guatiao value in the wire encoding, with their
//! ends in seconds since the Unix epoch so they mean the same after a restart.

use core::time::Duration;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use guacara_api::guatiao::value::wire;
use guacara_api::guatiao::{Alloc, FromValue, List, Map, Number, Secret, ToValue, TryAsRef, Value};
use guacara_api::{Caller, Field, Outcome, Reference};
use guacara_sealed::{DEFAULT_LOCK_TIMEOUT, Error as SealedError, NewSlot, Sealed, create_within};
use zeroize::Zeroizing;

use super::{Cache, Entry, Key};
use crate::error::Error;
use crate::guacara::Guacara;

/// The label of the slot a password makes.
const PASSWORD_SLOT: &str = "passphrase";
/// The label of the slot a key makes.
const KEY_SLOT: &str = "key";
/// How many times a write reads the file again after another process wrote it, before it gives up.
const RETRIES: usize = 4;

/// The offline copy while the library runs: the open file, and whether its key was tried.
#[derive(Default)]
pub(super) struct Shelf {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    sealed: Option<Sealed>,
    /// The key was tried, or the cache was locked by hand: the key opens it again only through `cache_unlock`.
    key_done: bool,
}

/// Everything the file holds.
#[derive(ToValue, FromValue, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
struct Stored {
    entries: Vec<StoredEntry>,
}

/// One entry, its times in seconds since the Unix epoch.
#[derive(ToValue, FromValue)]
#[map(crate = ::guacara_api::guatiao)]
struct StoredEntry {
    instance: String,
    item: String,
    field: Option<String>,
    fields: Vec<Field>,
    revision: Option<String>,
    ends: u64,
    ask_again: Option<u64>,
    expires_in: Option<u64>,
    ask_again_in: Option<u64>,
}

fn cache_error(why: impl Into<String>) -> Error {
    Error::Cache { why: why.into() }
}

/// What a sealed file's error says, naming the setting and never a value.
fn fault(error: &SealedError) -> Error {
    match error {
        SealedError::Io(io) => cache_error(format!(
            "cache.file.path could not be read or written: {}",
            io.kind()
        )),
        SealedError::Damaged => cache_error("cache.file.path does not verify: it was altered"),
        SealedError::Replaced => cache_error("cache.file.path was replaced by another file"),
        SealedError::RolledBack => {
            cache_error("cache.file.path is an older copy than the one opened")
        }
        other => cache_error(format!("cache.file.path: {other}")),
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl Shelf {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn is_open(&self) -> bool {
        self.state().sealed.is_some()
    }

    /// Drops the open file and its master key; the key does not open it again by itself.
    pub(super) fn close(&self) {
        let mut state = self.state();
        state.sealed = None;
        state.key_done = true;
    }

    /// Writes an empty copy.
    pub(super) fn clear(&self, cache: &Cache) -> Result<(), Error> {
        let mut state = self.state();
        let Some(sealed) = state.sealed.as_mut() else {
            return Ok(());
        };
        let bytes = encode(&Stored::default())?;
        let put = put(sealed, &bytes);
        if matches!(put, Err(SealedError::RolledBack)) {
            Self::rolled_back(cache, &mut state);
        }
        put.map_err(|error| fault(&error))
    }

    /// Writes what `cache` holds now, when the file is open. A failure is logged: the cache answers all the same.
    pub(super) fn write(&self, cache: &Cache, now: Instant) {
        let mut state = self.state();
        let Some(sealed) = state.sealed.as_mut() else {
            return;
        };
        let bytes = match encode(&snapshot(cache, now)) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!(%error, "the cache file was not written; it is closed");
                state.sealed = None;
                return;
            }
        };
        match put(sealed, &bytes) {
            Ok(()) => {}
            Err(SealedError::RolledBack) => Self::rolled_back(cache, &mut state),
            // Another process holds the lock: this write is skipped, and the next change writes everything again.
            Err(SealedError::Busy) => {
                tracing::warn!("the cache file is locked by another writer; it was not written");
            }
            Err(error) => {
                let error = fault(&error);
                tracing::warn!(%error, "the cache file was not written; it is closed");
                state.sealed = None;
            }
        }
    }

    /// An older copy of the file was put in its place: what it held is dropped from memory, the file is closed, and
    /// the cache goes on from what memory holds.
    fn rolled_back(cache: &Cache, state: &mut State) {
        cache.held().retain(|_, entry| !entry.from_file);
        state.sealed = None;
        tracing::warn!(
            "an older copy of the cache file was put in its place; its entries are dropped and it is closed"
        );
    }
}

/// Writes `bytes` over the file, reading it again when another process wrote it in between.
fn put(sealed: &mut Sealed, bytes: &[u8]) -> Result<(), SealedError> {
    for _ in 0..RETRIES {
        match sealed.write(bytes) {
            Err(SealedError::Changed) => {
                sealed.read()?;
            }
            other => return other,
        }
    }
    Err(SealedError::Changed)
}

/// What the cache holds that has not ended, its times turned into seconds since the Unix epoch.
fn snapshot(cache: &Cache, now: Instant) -> Stored {
    let unix = unix_now();
    let at =
        |instant: Instant| unix.saturating_add(instant.saturating_duration_since(now).as_secs());
    let held = cache.held();
    let entries = held
        .iter()
        .filter(|(_, entry)| now < entry.ends)
        .map(|(key, entry)| StoredEntry {
            instance: key.instance.clone(),
            item: key.item.clone(),
            field: key.field.clone(),
            fields: entry.fields.iter().map(Clone::clone).collect(),
            revision: entry.revision.clone(),
            ends: at(entry.ends),
            ask_again: entry.ask_again.map(at),
            expires_in: entry.expires_in,
            ask_again_in: entry.ask_again_in,
        })
        .collect();
    Stored { entries }
}

/// Puts what the file holds into `cache` beside what it holds already, which wins; nothing that has ended, nothing
/// past the ceiling, and no more than the cache takes.
fn load(guacara: &Guacara, stored: Stored) {
    let settings = &guacara.cache_settings;
    let now = guacara.now();
    let unix = unix_now();
    let most = usize::try_from(settings.max_entries).unwrap_or(usize::MAX);
    let mut held = guacara.cache.held();
    for entry in stored.entries {
        if entry.ends <= unix {
            continue;
        }
        let key = Key {
            instance: entry.instance,
            item: entry.item,
            field: entry.field,
        };
        if held.contains_key(&key) || held.len() >= most {
            continue;
        }
        let ends = now + Duration::from_secs((entry.ends - unix).min(settings.ceiling));
        let ask_again = entry
            .ask_again
            .map(|at| (now + Duration::from_secs(at.saturating_sub(unix))).min(ends));
        held.insert(
            key,
            Entry {
                fields: entry.fields,
                revision: entry.revision,
                ends,
                ask_again,
                expires_in: entry.expires_in,
                ask_again_in: entry.ask_again_in,
                from_file: true,
            },
        );
    }
}

fn decode(bytes: &[u8]) -> Result<Stored, Error> {
    if bytes.is_empty() {
        return Ok(Stored::default());
    }
    let refused = || cache_error("cache.file.path holds no cache entries");
    let value = wire::decode_in(Alloc::wiping(), bytes).map_err(|_| refused())?;
    Stored::from_value(&value).map_err(|_| refused())
}

/// The entries in the wire encoding, built in wiped memory into a buffer sized once.
fn encode(stored: &Stored) -> Result<Zeroizing<Vec<u8>>, Error> {
    let refused = || cache_error("the cache entries could not be encoded");
    let value = stored.to_value_in(Alloc::wiping()).map_err(|_| refused())?;
    let mut bytes = Zeroizing::new(Vec::with_capacity(most_bytes(&value)));
    wire::encode(&value, &mut bytes).map_err(|_| refused())?;
    Ok(bytes)
}

/// At least as many bytes as the wire encoding of `value` takes: per node a tag and the longest length, and its text
/// or bytes; per map entry the longest length and the key.
fn most_bytes(value: &Value) -> usize {
    const LENGTH: usize = 10;
    let mut most = 0usize;
    let mut stack = vec![value];
    while let Some(node) = stack.pop() {
        most += 1 + LENGTH;
        if let Some(map) = TryAsRef::<Map>::try_as_ref(node) {
            for entry in map.entries() {
                most += LENGTH + entry.key().len();
                stack.push(entry.value());
            }
        } else if let Some(list) = TryAsRef::<List>::try_as_ref(node) {
            stack.extend(list.iter());
        } else if let Some(text) = TryAsRef::<str>::try_as_ref(node) {
            most += text.len();
        } else if let Some(number) = TryAsRef::<Number>::try_as_ref(node) {
            most += number.len();
        } else if let Some(bytes) = TryAsRef::<[u8]>::try_as_ref(node) {
            most += bytes.len();
        }
    }
    most
}

/// The 32 bytes the reference names, read for `caller` and never through the cache.
fn read_key(
    guacara: &Guacara,
    reference: &Reference,
    caller: &Caller,
) -> Result<Zeroizing<[u8; 32]>, Error> {
    let read = guacara.resolve_uncached(reference, caller)?;
    if !read.outcome.is_done() {
        return Err(cache_error(format!(
            "cache.file.key was not given: {}",
            read.why.as_deref().unwrap_or("its instance did not answer")
        )));
    }
    let field = crate::resolve::field_of(&read, reference)?;
    let refused = || cache_error("cache.file.key must name 32 bytes in base64");
    let mut buffer = Zeroizing::new([0u8; 64]);
    let len = STANDARD
        .decode_slice(
            field.value.expose().trim().as_bytes(),
            buffer.as_mut_slice(),
        )
        .map_err(|_| refused())?;
    if len != 32 {
        return Err(refused());
    }
    let mut key = Zeroizing::new([0u8; 32]);
    key.copy_from_slice(&buffer[..32]);
    Ok(key)
}

/// What opens the file.
enum Opener<'a> {
    Password(&'a [u8]),
    Key(&'a [u8; 32]),
}

/// Opens the file with `opener`, making it when it is not there; `None` when the opener opens no slot.
fn open_file(
    guacara: &Guacara,
    opener: &Opener<'_>,
    caller: &Caller,
) -> Result<Option<(Sealed, Stored)>, Error> {
    let Some(settings) = guacara.cache_settings.file.as_ref() else {
        return Err(cache_error("no cache.file is set"));
    };
    let path = &settings.path;
    if !path.exists() {
        let slot = match opener {
            Opener::Password(password) => NewSlot::password(PASSWORD_SLOT, password),
            Opener::Key(key) => NewSlot::key(KEY_SLOT, key),
        };
        // The caller's deadline bounds this wait only; later writes have no caller and wait the default.
        let limit = caller
            .deadline_ms
            .map_or(DEFAULT_LOCK_TIMEOUT, Duration::from_millis);
        match create_within(path, slot, limit) {
            Ok(mut sealed) => {
                sealed.set_lock_timeout(DEFAULT_LOCK_TIMEOUT);
                return Ok(Some((sealed, Stored::default())));
            }
            // Another process made it first: open what it made.
            Err(SealedError::Exists) => {}
            Err(error) => return Err(fault(&error)),
        }
    }
    let locked = guacara_sealed::open(path).map_err(|error| fault(&error))?;
    let opened = match opener {
        Opener::Password(password) => locked.unlock_password(password),
        Opener::Key(key) => locked.unlock_key(key),
    };
    let mut sealed = match opened {
        Ok(sealed) => sealed,
        Err(SealedError::Refused) => return Ok(None),
        Err(error) => return Err(fault(&error)),
    };
    let stored = decode(&sealed.read().map_err(|error| fault(&error))?)?;
    Ok(Some((sealed, stored)))
}

/// Keeps `sealed` open, loads what it held and writes what the cache holds back.
fn keep(guacara: &Guacara, sealed: Sealed, stored: Stored) {
    {
        let mut state = guacara.cache.file.state();
        state.sealed = Some(sealed);
        state.key_done = true;
    }
    load(guacara, stored);
    guacara.cache.file.write(&guacara.cache, guacara.now());
}

pub(super) fn unlock(
    guacara: &Guacara,
    password: Option<&Secret<String>>,
    caller: &Caller,
) -> Result<Outcome, Error> {
    let key;
    let opener = match password {
        Some(password) if password.expose().is_empty() => {
            return Err(cache_error("a password is not empty"));
        }
        Some(password) => Opener::Password(password.expose().as_bytes()),
        None => {
            let reference = guacara
                .cache_settings
                .file
                .as_ref()
                .and_then(|file| file.key.as_ref())
                .ok_or_else(|| {
                    cache_error("no password was given and cache.file.key is not set")
                })?;
            key = read_key(guacara, reference, caller)?;
            Opener::Key(&key)
        }
    };
    match open_file(guacara, &opener, caller)? {
        Some((sealed, stored)) => {
            keep(guacara, sealed, stored);
            Ok(Outcome::Done)
        }
        None => Ok(Outcome::Refused),
    }
}

pub(super) fn open_by_key(guacara: &Guacara, caller: &Caller) {
    let Some(reference) = guacara
        .cache_settings
        .file
        .as_ref()
        .and_then(|file| file.key.clone())
    else {
        return;
    };
    {
        let mut state = guacara.cache.file.state();
        if state.key_done || state.sealed.is_some() {
            return;
        }
        state.key_done = true;
    }
    let opened = read_key(guacara, &reference, caller)
        .and_then(|key| open_file(guacara, &Opener::Key(&key), caller));
    match opened {
        Ok(Some((sealed, stored))) => keep(guacara, sealed, stored),
        Ok(None) => {
            tracing::warn!("cache.file.key opens no slot of the cache file; it stays locked")
        }
        Err(error) => tracing::warn!(%error, "the cache file was not opened by its key"),
    }
}
