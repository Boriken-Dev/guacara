#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

extern crate alloc;

mod client;
mod dialer;
mod error;
mod identity;
mod message;
mod pair;
mod server;
mod wire;

pub use client::Link;
pub use dialer::Dialer;
pub use error::Error;
pub use identity::Identity;
pub use message::Asking;
pub use pair::{Shown, pair_answer, pair_join};
pub use server::{Serving, serve, serve_link};
pub use wire::{Wire, pipe};

pub use coqui_peer::PeerId;

use core::fmt;
use core::time::Duration;

/// The longest request taken, of either protocol; an SSH agent's own limit.
pub const MAX_REQUEST: usize = 256 * 1024;
/// The longest answer given.
pub const MAX_ANSWER: usize = 1 << 20;
/// The most requests one link holds at once.
pub const MAX_STREAMS: usize = 8;
/// The most connections served at once, proven or not.
pub const MAX_LINKS: usize = 32;
/// The most links of one peer served at once.
pub const MAX_LINKS_OF_A_PEER: usize = 4;
/// How long an answer may take: a person may have to be asked at the other end.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(150);

/// What a link carries. Each request is a stream of its own, opened under the protocol's name: one message, one answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Protocol {
    /// `ssh-agent/1`: a message of the SSH agent protocol without its length, answered with one.
    SshAgent,
    /// `guacara-secrets/1`: an [`Asking`] in Guatiao's wire format, answered with the `Listed`, `Looked` or `Read` of
    /// what it asked.
    Secrets,
}

impl Protocol {
    /// Every protocol a link carries.
    pub const ALL: [Self; 2] = [Self::SshAgent, Self::Secrets];

    /// The name a stream is opened under.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::SshAgent => "ssh-agent/1",
            Self::Secrets => "guacara-secrets/1",
        }
    }
}

impl fmt::Display for Protocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
