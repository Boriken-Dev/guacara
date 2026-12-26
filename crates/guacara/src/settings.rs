//! What the library is configured with, described once by Guatiao.

use alloc::collections::BTreeMap;
use core::fmt;
use std::path::PathBuf;

use guacara_api::Reference;
use guacara_api::guatiao::{FromValue, Map, Schema, ToValue};

use crate::agents::AgentSettings;

/// The whole configuration: instances by name, the cache, and where provider libraries are loaded from. Unknown
/// keys are refused.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Default)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct Settings {
    /// Each instance by name. A name is what a reference's `<instance>` part says.
    pub instances: BTreeMap<String, InstanceSettings>,
    /// The cache in memory; off unless it says otherwise.
    pub cache: CacheSettings,
    /// What agents may do through a tool server (`guacara mcp`): nothing, unless it says otherwise.
    pub agents: AgentSettings,
    /// Which SSH keys `guacara ssh-agent` offers: none, unless it says otherwise.
    pub ssh_agent: SshAgentSettings,
    /// Directories (or single files) provider libraries are loaded from. Only libraries that declare the kind
    /// `guacara_secrets` are loaded. A relative path read from a file is relative to that file's directory.
    pub libraries: Vec<PathBuf>,
}

/// One instance: one configuration of one provider.
#[derive(ToValue, FromValue, Schema, Clone, PartialEq, Default)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct InstanceSettings {
    /// The provider's id, as `guacara providers` lists it.
    pub provider: String,
    /// The provider's own settings, checked against its schema before it is built. A setting the provider marks
    /// sensitive may be written as a reference (`secret:<instance>/<item>#<field>`) and is then read from that
    /// instance first; a text that begins `secret:` there must be a reference.
    pub settings: Map,
    /// The secret of another instance that unlocks this one, asked for whenever this one answers locked.
    #[map(as_text)]
    pub unlock_with: Option<Reference>,
}

impl fmt::Debug for InstanceSettings {
    // The provider's settings may hold a secret written in the file: they are never printed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InstanceSettings")
            .field("provider", &self.provider)
            .field("unlock_with", &self.unlock_with)
            .finish_non_exhaustive()
    }
}

/// The cache in memory, and its offline copy in a sealed file. Entries are keyed by instance, item and field and
/// dropped at the sooner of what the provider says and `ceiling`.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct CacheSettings {
    /// Whether anything is kept. Off, every read goes to its provider.
    pub enabled: bool,
    /// The most seconds an entry lives, whatever the provider says.
    pub ceiling: u64,
    /// Whether an entry past its `ask_again_in` but not past its end may be answered when the provider is
    /// unreachable. Off, an unreachable provider is answered as it is.
    pub serve_when_unreachable: bool,
    /// The most entries kept; a full cache keeps what it has and does not take more.
    pub max_entries: u32,
    /// The offline copy: a sealed file the entries are also written to while it is open, and loaded from when it
    /// opens, so they outlive the process. Needs `enabled` and the feature `file`.
    pub file: Option<CacheFileSettings>,
    /// Whether a host allows the offline copy at all. False, `file` is never opened and unlocking it is refused.
    pub file_allowed: bool,
    /// Whether an entry loaded from the file answers without asking its provider until its `ask_again_in`. Off,
    /// such an entry answers only when its provider is unreachable and `serve_when_unreachable` is on.
    pub serve_fresh_from_file: bool,
}

/// What the SSH agent offers. Unknown keys are refused; every default is the safest answer.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct SshAgentSettings {
    /// The keys it offers: an instance (`vault`, every item of kind `key` it holds) or one item (`vault/github`). Empty,
    /// none.
    pub keys: Vec<String>,
    /// The keys whose every use a person is asked about, written as in `keys`. With nobody to ask, such a key is not
    /// used.
    pub confirm: Vec<String>,
    /// Where it listens: a socket's path, or `\\.\pipe\NAME` on Windows. Absent,
    /// `$XDG_RUNTIME_DIR/guacara-ssh-agent.sock`, or `\\.\pipe\guacara-ssh-agent`.
    pub endpoint: Option<PathBuf>,
}

/// Where the cache's offline copy is kept and what opens it.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct CacheFileSettings {
    /// The sealed file. Unlocking makes it when it is not there. A relative path read from a configuration file is
    /// relative to that file's directory.
    pub path: PathBuf,
    /// A reference to a 32-byte key in base64 (`secret:<instance>/<item>#<field>`) that opens the file's key slot.
    /// With it the file opens by itself the first time the cache is used; without it only a password opens it.
    #[map(as_text)]
    pub key: Option<Reference>,
}

impl Default for CacheFileSettings {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            key: None,
        }
    }
}

impl Default for CacheSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            ceiling: 300,
            serve_when_unreachable: false,
            max_entries: 1024,
            file: None,
            file_allowed: true,
            serve_fresh_from_file: false,
        }
    }
}
