//! A store in memory with the limits of Credential Manager, and a lock a test can close.

use alloc::collections::BTreeMap;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use zeroize::Zeroizing;

use crate::vault::{Fault, Requested, Standing, Vault};

/// The most bytes Credential Manager keeps in one entry.
pub(super) const ENTRY_LIMIT: usize = 2560;

/// What the person at the system does with its window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Person {
    /// The window stays up: nobody has answered it yet.
    Waits,
    /// The store is open at once.
    Opens,
    /// The window is closed and the store stays locked.
    Closes,
}

/// Entries in memory, under one service.
#[derive(Debug)]
pub(crate) struct Double {
    entries: Mutex<BTreeMap<String, Vec<u8>>>,
    locked: AtomicBool,
    listable: bool,
    /// Whether the store can say it is locked without a call that prompts (a Secret Service can, a Keychain cannot).
    probing: AtomicBool,
    /// What the person does with the window the system shows: opens the store, or closes it.
    person: Mutex<Person>,
    /// How many windows the store was asked to show.
    windows: AtomicUsize,
    /// How many entries a call may still write before the store fails it, to stop a write half way.
    writes_left: Mutex<Option<usize>>,
}

impl Double {
    pub(super) fn new(listable: bool) -> Self {
        Self {
            entries: Mutex::new(BTreeMap::new()),
            locked: AtomicBool::new(false),
            listable,
            probing: AtomicBool::new(true),
            person: Mutex::new(Person::Waits),
            windows: AtomicUsize::new(0),
            writes_left: Mutex::new(None),
        }
    }

    /// Closes the store as a locked keychain is: every call is refused until it opens.
    pub(super) fn lock(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }

    /// Makes the store unable to say whether it is locked, as a Keychain is.
    pub(super) fn stop_probing(&self) {
        self.probing.store(false, Ordering::SeqCst);
    }

    /// What the person does with the next window.
    pub(super) fn person_will(&self, person: Person) {
        *self.person.lock().unwrap() = person;
    }

    /// How many windows the store was asked to show.
    pub(super) fn windows(&self) -> usize {
        self.windows.load(Ordering::SeqCst)
    }

    /// Lets this many more entries be written, then fails every write.
    pub(super) fn fail_writes_after(&self, writes: usize) {
        *self.writes_left.lock().unwrap() = Some(writes);
    }

    /// The names of the entries held.
    pub(super) fn names(&self) -> Vec<String> {
        self.entries.lock().unwrap().keys().cloned().collect()
    }

    fn check(&self) -> Result<(), Fault> {
        if self.locked.load(Ordering::SeqCst) {
            Err(Fault::Locked)
        } else {
            Ok(())
        }
    }
}

impl Vault for Double {
    fn get(&self, user: &str) -> Result<Option<Zeroizing<Vec<u8>>>, Fault> {
        self.check()?;
        Ok(self
            .entries
            .lock()
            .unwrap()
            .get(user)
            .map(|bytes| Zeroizing::new(bytes.clone())))
    }

    fn set(&self, user: &str, bytes: &[u8]) -> Result<(), Fault> {
        self.check()?;
        if bytes.len() > ENTRY_LIMIT {
            return Err(Fault::Refused);
        }
        if let Some(left) = self.writes_left.lock().unwrap().as_mut() {
            if *left == 0 {
                return Err(Fault::Unreachable);
            }
            *left -= 1;
        }
        self.entries
            .lock()
            .unwrap()
            .insert(user.to_owned(), bytes.to_vec());
        Ok(())
    }

    fn delete(&self, user: &str) -> Result<(), Fault> {
        self.check()?;
        self.entries.lock().unwrap().remove(user);
        Ok(())
    }

    fn can_list(&self) -> bool {
        self.listable
    }

    fn users(&self) -> Result<Vec<String>, Fault> {
        self.check()?;
        Ok(self.entries.lock().unwrap().keys().cloned().collect())
    }

    fn is_locked(&self) -> Result<Standing, Fault> {
        Ok(if !self.probing.load(Ordering::SeqCst) {
            Standing::Unknown
        } else if self.locked.load(Ordering::SeqCst) {
            Standing::Locked
        } else {
            Standing::Open
        })
    }

    fn request_unlock(&self) -> Result<Requested, Fault> {
        if !self.probing.load(Ordering::SeqCst) {
            return Ok(Requested::ByUse);
        }
        if !self.locked.load(Ordering::SeqCst) {
            return Ok(Requested::Open);
        }
        self.windows.fetch_add(1, Ordering::SeqCst);
        let person = *self.person.lock().unwrap();
        match person {
            Person::Waits => Ok(Requested::Asked),
            Person::Opens => {
                self.locked.store(false, Ordering::SeqCst);
                Ok(Requested::Asked)
            }
            Person::Closes => Ok(Requested::Dismissed),
        }
    }
}
