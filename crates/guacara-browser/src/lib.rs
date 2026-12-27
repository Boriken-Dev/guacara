#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod asking;
pub mod door;
pub mod host;
pub mod login;
pub mod message;
pub mod pairings;
pub mod registration;
pub mod relay;
pub mod service;
pub mod site;

pub use asking::{Asking, Question, Subject, UpdateLogin};
pub use host::Host;
pub use message::{Answer, Filled, Login, Match, Outcome, Pairing, Request, Want};
pub use service::{Paired, Service, Standing, Vaults};
pub use site::Site;

/// The name the extension starts its native host by, and the manifest's file name.
pub const NATIVE_HOST: &str = "dev.boriken.guacara";

/// The extension's id in Chrome and Edge while it is loaded from its folder: the hash of the `key` in its manifest.
pub const EXTENSION: &str = "mhjneijkbnmjkkjafgcfcmpahbioaopl";

/// The extension's id in Firefox, as its manifest names it.
pub const FIREFOX_EXTENSION: &str = "guacara@boriken.dev";
