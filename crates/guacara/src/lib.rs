#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

mod agents;
mod ask;
mod builtin;
mod cache;
#[cfg(feature = "config-file")]
mod config;
#[cfg(feature = "ssh-agent")]
mod confirm;
mod error;
#[cfg(feature = "http")]
mod fetch;
mod guacara;
mod host;
#[cfg(feature = "inject")]
pub mod inject;
#[cfg(feature = "mcp")]
#[cfg_attr(docsrs, doc(cfg(feature = "mcp")))]
pub mod mcp;
#[cfg(feature = "peers")]
#[cfg_attr(docsrs, doc(cfg(feature = "peers")))]
pub mod peers;
mod report;
mod resolve;
mod settings;
mod sign;
#[cfg(feature = "ssh-agent")]
#[cfg_attr(docsrs, doc(cfg(feature = "ssh-agent")))]
pub mod ssh_agent;
mod unlock;
#[cfg(any(feature = "cli", feature = "mcp"))]
mod view;

#[cfg(feature = "cli")]
#[cfg_attr(docsrs, doc(cfg(feature = "cli")))]
pub mod cli;

pub use agents::{AgentSettings, Denied, RunPolicy};
pub use ask::{Ask, Asked, Asker};
pub use cache::CacheState;
pub use error::Error;
pub use guacara::{Builder, Guacara};
pub use host::ProcessHost;
pub use report::{InstanceInfo, Line, ProviderEntry, Report};
pub use resolve::field_of;
pub use settings::{
    CacheFileSettings, CacheSettings, InstanceSettings, PeerSettings, ServeSettings, Settings,
    SshAgentSettings,
};
#[cfg(feature = "sign")]
#[cfg_attr(docsrs, doc(cfg(feature = "sign")))]
pub use sign::KeyInfo;

pub use guacara_api;
