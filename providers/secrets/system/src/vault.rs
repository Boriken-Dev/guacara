//! What the provider needs of a store: named entries of bytes, and a way to list them where the system can.

use core::fmt;

use zeroize::Zeroizing;

/// Why a store call did not give what was asked. Never holds a value or the system's own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fault {
    /// The store is locked or refuses this process; a person has to open it in the system.
    Locked,
    /// There is no store here, or it was not opened; says why.
    Unavailable(String),
    /// The store did not answer just now.
    Unreachable,
    /// The store refused an entry (too long, not allowed).
    Refused,
    /// What the store holds is not what this provider wrote.
    Damaged(&'static str),
}

/// A store of named entries of bytes, all under one service.
pub(crate) trait Vault: Send + Sync + fmt::Debug {
    /// The entry `user`, or none when there is none.
    fn get(&self, user: &str) -> Result<Option<Zeroizing<Vec<u8>>>, Fault>;
    /// Keeps `bytes` as the entry `user`, replacing one that is there.
    fn set(&self, user: &str, bytes: &[u8]) -> Result<(), Fault>;
    /// Takes the entry `user` away; one that is not there is no fault.
    fn delete(&self, user: &str) -> Result<(), Fault>;
    /// Whether this store can name its entries.
    fn can_list(&self) -> bool;
    /// The names of every entry under the service. Only a store that [`can_list`](Vault::can_list) answers.
    fn users(&self) -> Result<Vec<String>, Fault>;
}
