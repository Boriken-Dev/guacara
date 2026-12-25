//! What one item is when it is kept: the record of its fields, and the small head that says which copy is current.

use guacara_api::guatiao::value::wire;
use guacara_api::guatiao::{Alloc, FromValue, Secret, ToValue};
use zeroize::Zeroizing;

/// The most one entry of the store holds in bytes. Credential Manager refuses more than 2,560 bytes of a secret, so a
/// record is cut below that, on every system, and put together again when it is read.
pub(crate) const CHUNK: usize = 2048;

/// One field of an item as it is kept.
#[derive(ToValue, FromValue, Debug, Clone)]
#[map(crate = ::guacara_api::guatiao)]
pub(crate) struct StoredField {
    pub name: String,
    pub value: Secret<String>,
    pub kind: String,
    pub public: bool,
    pub encoding: Option<String>,
}

/// One item as it is kept: everything but its id and its revision.
#[derive(ToValue, FromValue, Debug, Clone)]
#[map(crate = ::guacara_api::guatiao)]
pub(crate) struct Record {
    pub title: Option<String>,
    pub kind: String,
    pub hosts: Vec<String>,
    pub fields: Vec<StoredField>,
}

impl Record {
    /// A new item with no field.
    pub(crate) fn new() -> Self {
        Self {
            title: None,
            kind: "login".to_owned(),
            hosts: Vec::new(),
            fields: Vec::new(),
        }
    }

    /// The record as bytes in Guatiao's wire encoding, in memory that is wiped when it is dropped.
    pub(crate) fn encode(&self) -> Option<Zeroizing<Vec<u8>>> {
        let value = self.to_value_in(Alloc::wiping()).ok()?;
        let mut bytes = Zeroizing::new(Vec::new());
        wire::encode(&value, &mut bytes).ok()?;
        Some(bytes)
    }

    /// The record `bytes` hold, or none when they are not one.
    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let value = wire::decode_in(Alloc::wiping(), bytes).ok()?;
        Self::from_value(&value).ok()
    }
}

/// Which copy of an item is current: its revision, and how many chunks of what size make it up.
#[derive(ToValue, FromValue, Debug, Clone, Copy, PartialEq, Eq)]
#[map(crate = ::guacara_api::guatiao)]
pub(crate) struct Head {
    pub revision: u64,
    pub chunks: u64,
    pub len: u64,
}

impl Head {
    pub(crate) fn encode(self) -> Vec<u8> {
        let mut bytes = Vec::new();
        if let Ok(value) = self.to_value() {
            let _ = wire::encode(&value, &mut bytes);
        }
        bytes
    }

    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let value = wire::decode(bytes).ok()?;
        Self::from_value(&value).ok()
    }
}
