#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

mod ask;
mod builtin;
mod cache;
#[cfg(feature = "config-file")]
mod config;
mod error;
mod guacara;
mod host;
mod report;
mod resolve;
mod settings;
mod unlock;

#[cfg(feature = "cli")]
#[cfg_attr(docsrs, doc(cfg(feature = "cli")))]
pub mod cli;

pub use ask::{Ask, Asked, Asker};
pub use cache::CacheState;
pub use error::Error;
pub use guacara::{Builder, Guacara};
pub use host::ProcessHost;
pub use report::{InstanceInfo, Line, ProviderEntry, Report};
pub use resolve::field_of;
pub use settings::{CacheFileSettings, CacheSettings, InstanceSettings, Settings};

pub use guacara_api;
