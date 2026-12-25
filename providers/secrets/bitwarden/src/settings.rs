//! The Bitwarden provider's settings.

use guacara_api::guatiao::{FromValue, Schema, Secret, ToValue};

/// What an instance of the Bitwarden provider is built from.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct BitwardenSettings {
    /// The `bw` program, found on the host's search path when it is not a path. Default `bw`.
    #[schema(title = "Bitwarden CLI")]
    pub program: String,
    /// The vault's address, such as a Vaultwarden's; `https`. The CLI's own choice (Bitwarden's cloud, or what it was
    /// last pointed at) when absent.
    #[schema(title = "Server")]
    pub server: Option<String>,
    /// Whether an `http` server address is accepted. With it the vault is still encrypted, but the API key and the
    /// proof of the master password cross the network in the clear. Default false.
    #[schema(title = "Allow an unencrypted server address")]
    pub allow_http: bool,
    /// The directory the CLI keeps its state in (`BITWARDENCLI_APPDATA_DIR`). Give an instance a directory of its
    /// own, so it never logs out or locks a CLI a person uses; the CLI's own directory when absent.
    #[schema(title = "CLI state directory")]
    pub data_dir: Option<String>,
    /// The key of a session already unlocked (`bw unlock --raw`), a secret. Instead of `password`.
    #[schema(title = "Session key", sensitive)]
    pub session: Option<Secret<String>>,
    /// The master password the instance unlocks the vault with when it is first needed, a secret. Without it and
    /// without `session` the instance starts locked and a caller unlocks it with the master password.
    #[schema(title = "Master password", sensitive)]
    pub password: Option<Secret<String>>,
    /// The API key's `client_id` (`user.<uuid>`), to log the CLI in when it is not. Needs `client_secret`.
    #[schema(title = "API key's client ID")]
    pub client_id: Option<String>,
    /// The API key's `client_secret`, a secret. Needs `client_id`.
    #[schema(title = "API key's client secret", sensitive)]
    pub client_secret: Option<Secret<String>>,
    /// How many seconds one call to `bw` may take; a call past it is stopped. Default 60.
    #[schema(title = "A call may take", format = "seconds")]
    pub timeout_secs: u64,
    /// How many seconds a host may keep what it read before it asks again (`Read::ask_again_in`); none when absent.
    #[schema(title = "Keep a read for", format = "seconds")]
    pub ttl_secs: Option<u64>,
}

impl Default for BitwardenSettings {
    fn default() -> Self {
        Self {
            program: "bw".to_owned(),
            server: None,
            allow_http: false,
            data_dir: None,
            session: None,
            password: None,
            client_id: None,
            client_secret: None,
            timeout_secs: 60,
            ttl_secs: None,
        }
    }
}
