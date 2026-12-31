#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

extern crate alloc;

#[cfg(not(target_family = "wasm"))]
pub mod asking;
pub mod desk;
#[cfg(not(target_family = "wasm"))]
pub mod door;
#[cfg(not(target_family = "wasm"))]
pub mod host;
#[cfg(feature = "library")]
pub mod library;
pub mod login;
pub mod message;
#[cfg(not(target_family = "wasm"))]
pub mod pairings;
#[cfg(not(target_family = "wasm"))]
pub mod registration;
#[cfg(not(target_family = "wasm"))]
pub mod relay;
#[cfg(not(target_family = "wasm"))]
pub mod service;
pub mod site;

#[cfg(not(target_family = "wasm"))]
pub use asking::{Asking, Question};
pub use desk::{Desk, Person, Standing, Subject, UpdateLogin, Vaults, Verdict};
#[cfg(not(target_family = "wasm"))]
pub use host::Host;
pub use message::{Answer, Filled, Login, Match, Outcome, Pairing, Refusal, Request, Want};
#[cfg(not(target_family = "wasm"))]
pub use service::{Paired, Service};
pub use site::Site;

/// The name the extension starts its native host by, and the manifest's file name.
pub const NATIVE_HOST: &str = "dev.boriken.guacara";

/// The extension's id in Chrome and Edge while it is loaded from its folder: the hash of the `key` in its manifest.
pub const EXTENSION: &str = "mhjneijkbnmjkkjafgcfcmpahbioaopl";

/// The extension's id in Firefox, as its manifest names it.
pub const FIREFOX_EXTENSION: &str = "guacara@boriken.dev";
