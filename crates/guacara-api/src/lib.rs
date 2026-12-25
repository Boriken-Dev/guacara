//! The kinds and models of Guácara: what a provider of secrets implements and a host calls.
//!
//! A provider is somewhere secrets come from: an operating system's store, a password manager, a vault that lends
//! what it holds. [`SecretProvider`] is the kind each of them implements; the models in [`model`] are what crosses
//! it; a [`Reference`] is the text a configuration keeps in a secret's place. Guácara keeps no secret itself.
//!
//! Every answer that is not a fault is data: an item that is not there, a store that is locked, a request somebody
//! else must approve are an [`Outcome`], so a caller with nobody at the screen can go on instead of waiting.
//!
//! No model prints a value: `Debug` shows names, states and revisions.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod error;
pub mod kinds;
pub mod model;
pub mod reference;

pub use guatiao;

pub use kinds::{Host, SecretProvider};
pub use model::{
    Acted, Acting, ActionInfo, Caller, EnvVar, Field, FieldInfo, ItemInfo, Listed, Listing, Lock,
    LockState, Outcome, ProviderInfo, Ran, Read, Reading, Removing, Run, Unlocking, Writing,
    Written,
};
pub use reference::{Reference, ReferenceError};

/// The prefix of every kind's name.
pub const PREFIX: &str = "guacara";

/// Every kind, for `guatiao::library::kind::kind_document`: the description other languages' kinds are generated
/// from (`include/guacara.kinds.json`).
pub const KINDS: &[guatiao::library::kind::Describe] = &[
    <dyn SecretProvider as guatiao::library::Kind>::describe,
    <dyn Host as guatiao::library::Kind>::describe,
];
