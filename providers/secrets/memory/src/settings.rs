//! The memory provider's settings: what an instance starts with.

use guacara_api::SettingUse;
use guacara_api::guatiao::{FromValue, Schema, Secret, ToValue};

/// One field of an item an instance starts with.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct SeedField {
    /// Its name within the item (`password`, `username`).
    #[schema(identity)]
    pub name: String,
    /// Its value.
    pub value: Secret<String>,
    /// What it holds (`password`, `url`, `totp`, `text`); empty is chosen from the name.
    pub kind: String,
    /// Whether the value is no secret: a listing says so and never holds the value either way. A field is secret
    /// unless it says so.
    pub public: bool,
}

/// One item an instance starts with.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct SeedItem {
    /// What every request names it by.
    #[schema(identity)]
    pub id: String,
    /// Its name for people.
    pub title: Option<String>,
    /// What it is (`login`, `token`, `note`); empty means `login`.
    pub kind: String,
    /// The hosts or addresses it is for.
    pub hosts: Vec<String>,
    /// Its fields.
    pub fields: Vec<SeedField>,
    /// Whether it can be checked out and checked in.
    pub lendable: bool,
    /// The folders it sits in, each written as people write a path (`Work/Servers`, `\/` for a slash inside a
    /// name); none is the top.
    pub places: Vec<String>,
}

/// What an instance of the memory provider is built from. Every setting has a default: an instance with none is
/// open, empty and keeps what it is given.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct MemorySettings {
    /// What unlocks this vault. When set, the vault starts locked and this opens it; when absent it is never locked.
    pub password: Option<Secret<String>>,
    /// The items it starts with.
    #[schema(annotate("x-guacara-use", SettingUse::DEMONSTRATION_ITEMS))]
    pub items: Vec<SeedItem>,
    /// How many seconds a check out lasts at most.
    pub lend_seconds: u64,
    /// Whether a check out is exclusive: while one is held, another caller waits and the item shows its status. When
    /// false, every check out is a lease of its own, many at once, and the item shows no status.
    pub exclusive_leases: bool,
}

impl Default for MemorySettings {
    fn default() -> Self {
        Self {
            password: None,
            items: Vec::new(),
            lend_seconds: 3600,
            exclusive_leases: true,
        }
    }
}
