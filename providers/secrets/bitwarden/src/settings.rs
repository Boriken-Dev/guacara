//! The Bitwarden provider's settings.

use guacara_api::guatiao::{FromValue, Schema, Secret, ToValue};

/// What an instance of the Bitwarden provider is built from.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct BitwardenSettings {
    /// The vault's address: `https://vault.bitwarden.com` (the default), `https://vault.bitwarden.eu`, or a
    /// self-hosted server's or a Vaultwarden's. `https` unless `allow_http` is set.
    #[schema(title = "Server")]
    pub server: Option<String>,
    /// The identity service's address, for a server that keeps it apart; `<server>/identity` when absent (Bitwarden's
    /// own clouds have theirs built in).
    #[schema(title = "Identity service")]
    pub identity_url: Option<String>,
    /// The API's address, for a server that keeps it apart; `<server>/api` when absent.
    #[schema(title = "API")]
    pub api_url: Option<String>,
    /// Whether `http` addresses are accepted for this server. With it the vault is still encrypted, but the API key,
    /// the proof of the master password and the access token cross the network in the clear. Default false.
    #[schema(title = "Allow an unencrypted server address")]
    pub allow_http: bool,
    /// The account's e-mail address: the master key is salted with it, and a password login names it.
    #[schema(title = "E-mail address")]
    pub email: Option<String>,
    /// The master password the instance unlocks the vault with when it is first needed, a secret. Without it the
    /// instance starts locked and a caller unlocks it with the master password.
    #[schema(title = "Master password", sensitive)]
    pub password: Option<Secret<String>>,
    /// The personal API key's `client_id` (`user.<uuid>`): logs in without two-step login. Needs `client_secret`.
    #[schema(title = "API key's client ID")]
    pub client_id: Option<String>,
    /// The personal API key's `client_secret`, a secret. Needs `client_id`.
    #[schema(title = "API key's client secret", sensitive)]
    pub client_secret: Option<Secret<String>>,
    /// The identifier this instance gives the server as its device: a UUID. Not a secret. One is made when the
    /// instance is built if absent; keep it in the configuration, or the server sees a new device every time.
    #[schema(title = "Device identifier")]
    pub device_id: Option<String>,
    /// How many seconds one exchange with the server may take. Default 60.
    #[schema(title = "A call may take", format = "seconds")]
    pub timeout_secs: u64,
    /// How many seconds the encrypted vault is kept in memory before it is fetched again, and how long a host may
    /// keep what it read (`Read::ask_again_in`). Absent: fetched for every call, and no `ask_again_in`.
    #[schema(title = "Keep the vault for", format = "seconds")]
    pub ttl_secs: Option<u64>,
}

impl Default for BitwardenSettings {
    fn default() -> Self {
        Self {
            server: None,
            identity_url: None,
            api_url: None,
            allow_http: false,
            email: None,
            password: None,
            client_id: None,
            client_secret: None,
            device_id: None,
            timeout_secs: 60,
            ttl_secs: None,
        }
    }
}
