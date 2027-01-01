//! The Bitwarden provider's settings.

use guacara_api::SettingUse;
use guacara_api::guatiao::{FromValue, Schema, Secret, ToValue};

/// What an instance of the Bitwarden provider is built from.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct BitwardenSettings {
    /// The vault's address: `https://vault.bitwarden.com` (the default), `https://vault.bitwarden.eu`, or a
    /// self-hosted server's or a Vaultwarden's. `https` unless `allow_http` is set.
    #[schema(
        title = "Server",
        destination,
        description = "Leave empty for bitwarden.com. For Bitwarden's other service or a server of your own, type its address, for example https://vault.example.com.",
        order = 2
    )]
    pub server: Option<String>,
    /// The identity service's address, for a server that keeps it apart; `<server>/identity` when absent (Bitwarden's
    /// own clouds have theirs built in).
    #[schema(
        title = "Identity service",
        destination,
        description = "Only for a server that keeps its sign-in service at another address. Leave empty to use the server's own.",
        advanced
    )]
    pub identity_url: Option<String>,
    /// The API's address, for a server that keeps it apart; `<server>/api` when absent.
    #[schema(
        title = "API address",
        destination,
        description = "Only for a server that keeps its API at another address. Leave empty to use the server's own.",
        advanced
    )]
    pub api_url: Option<String>,
    /// Whether `http` addresses are accepted for this server. With it the vault is still encrypted, but the API key,
    /// the proof of the master password and the access token cross the network in the clear. Default false.
    #[schema(
        title = "Allow an unencrypted server address",
        destination,
        description = "Lets you use an address that starts with http instead of https. Your vault stays encrypted, but your sign-in details cross the network in the clear. Leave it off unless you know the connection is safe.",
        advanced
    )]
    pub allow_http: bool,
    /// The account's e-mail address: the master key is salted with it, and a password login names it.
    #[schema(
        title = "E-mail address",
        description = "The address you sign in to Bitwarden with.",
        order = 1
    )]
    pub email: Option<String>,
    /// The master password the instance unlocks the vault with when it is first needed, a secret. Without it the
    /// instance starts locked and a caller unlocks it with the master password.
    #[schema(
        title = "Master password",
        description = "Where the master password is kept, in another vault, so that this vault unlocks itself. Leave it empty to type the password each time you unlock.",
        sensitive,
        order = 3
    )]
    pub password: Option<Secret<String>>,
    /// Whether a two-step code is asked for once and not at every login: the server is asked to remember this device, and what
    /// it gives for that is kept by the host (`Host::keep`), where it opens nothing without the master password. How long it
    /// counts is the server's to say. Off, what was kept is forgotten at the next login. Default true.
    #[schema(
        title = "Remember two-step sign-in",
        description = "Asks for the two-step code once, and then only when the server wants a new one. What is kept on this computer for it lets nobody in without the master password. Turn it off to be asked at every sign-in.",
        order = 4
    )]
    pub remember_two_step: bool,
    /// The personal API key's `client_id` (`user.<uuid>`): logs in without two-step login. Needs `client_secret`.
    #[schema(
        title = "API key: client ID",
        description = "To sign in with a personal API key instead of your password, which skips the two-step sign-in. It starts with user. and needs the client secret too.",
        advanced
    )]
    pub client_id: Option<String>,
    /// The personal API key's `client_secret`, a secret. Needs `client_id`.
    #[schema(
        title = "API key: client secret",
        description = "Where the secret that goes with the client ID is kept, in another vault.",
        sensitive,
        advanced
    )]
    pub client_secret: Option<Secret<String>>,
    /// The identifier this instance gives the server as its device: a UUID. Not a secret. A host
    /// that keeps an installation id fills it in where it is absent; without either one is made when the instance is built,
    /// and the server sees a new device every time.
    #[schema(
        title = "Device ID",
        description = "How this app names itself to the server. Leave it empty: one is made for you and kept.",
        advanced,
        annotate("x-guacara-use", SettingUse::INSTALLATION_ID)
    )]
    pub device_id: Option<String>,
    /// How many seconds one exchange with the server may take. Default 60.
    #[schema(
        title = "A call may take",
        description = "How long to wait for the server to answer before giving up. The default is 60 seconds.",
        format = "seconds",
        advanced
    )]
    pub timeout_secs: u64,
    /// How many seconds the encrypted vault is used before the server is asked whether it changed, and how long a host may
    /// keep what it read (`Read::ask_again_in`). Absent: asked with every call, and no `ask_again_in`.
    #[schema(
        title = "Keep the vault for",
        description = "How long the downloaded vault is used before the server is asked whether it changed. Leave empty to ask every time; it is downloaded again only when it changed.",
        format = "seconds",
        advanced
    )]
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
            remember_two_step: true,
            client_id: None,
            client_secret: None,
            device_id: None,
            timeout_secs: 60,
            ttl_secs: None,
        }
    }
}
