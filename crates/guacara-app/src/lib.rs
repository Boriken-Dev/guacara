#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

extern crate alloc;

mod browsers;
#[cfg(unix)]
mod files;
pub mod generate;
mod grants;
mod introductions;
pub mod kinds;
pub mod model;
mod provider;
mod registering;
mod requests;
mod serving;

pub use browsers::BROWSER_CALLER;
pub use guacara::Access;
pub use kinds::{App, KINDS};
pub use model::*;
pub use provider::{AppProvider, CALLER, PLACEHOLDER};
pub use serving::{KEYS_CALLER, MACHINES_CALLER};
