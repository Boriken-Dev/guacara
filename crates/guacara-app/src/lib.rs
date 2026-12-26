#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

extern crate alloc;

mod browsers;
pub mod generate;
pub mod kinds;
pub mod model;
mod provider;

pub use browsers::BROWSER_CALLER;
pub use kinds::{App, KINDS};
pub use model::*;
pub use provider::{AppProvider, CALLER, PLACEHOLDER};
