//! A store in memory with the limits of Credential Manager, and a lock a test can close.

use alloc::collections::BTreeMap;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use zeroize::Zeroizing;

use crate::vault::{Fault, Vault};

/// The most bytes Credential Manager keeps in one entry.
pub(super) const ENTRY_LIMIT: usize = 2560;

/// Entries in memory, under one service.
#[derive(Debug)]
pub(crate) struct Double {
    entries: Mutex<BTreeMap<String, Vec<u8>>>,
    locked: AtomicBool,
    listable: bool,
    /// How many entries a call may still write before the store fails it, to stop a write half way.
    writes_left: Mutex<Option<usize>>,
}

impl Double {
    pub(super) fn new(listable: bool) -> Self {
        Self {
            entries: Mutex::new(BTreeMap::new()),
            locked: AtomicBool::new(false),
            listable,
            writes_left: Mutex::new(None),
        }
    }

    /// Closes the store as a locked keychain is: every call is refused until it opens.
    pub(super) fn lock(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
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
}
