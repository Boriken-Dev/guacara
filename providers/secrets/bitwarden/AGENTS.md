# `guacara-secrets-bitwarden` — API header

Header-file-style reference for the `guacara-secrets-bitwarden` crate: every public item with its signature, contract
and gotchas, so the crate can be used without reading its source. It ships inside the package and is self-contained.
Development documentation lives with the source at <https://github.com/Boriken-Dev/guacara>.

No Cargo features. MSRV 1.89, edition 2024. Depends on `guacara-api` and `guatiao-serde` (to read `bw`'s JSON). The
crate forbids `unsafe` and starts no process: every call of `bw` goes through the `Host` the caller passes.

```rust
#[derive(Provider)]   // id "bitwarden", name "Bitwarden", config = BitwardenSettings
pub struct Bitwarden { /* private */ }          // SecretProvider; Debug (shows no secret)
impl TryFrom<BitwardenSettings> for Bitwarden { type Error = ProviderError; }

pub struct BitwardenSettings {                  // Default; ToValue, FromValue, Schema, Debug, Clone
    pub program: String,                        // "bw"
    pub server: Option<String>,                 // https unless allow_http
    pub allow_http: bool,                       // false
    pub data_dir: Option<String>,               // BITWARDENCLI_APPDATA_DIR
    pub session: Option<Secret<String>>,        // not with password
    pub password: Option<Secret<String>>,
    pub client_id: Option<String>,              // with client_secret
    pub client_secret: Option<Secret<String>>,
    pub timeout_secs: u64,                      // 60
    pub ttl_secs: Option<u64>,                  // ask_again_in
}
```

Settings refuse an unknown key. `TryFrom` is a bad value for an empty `program`, a zero `timeout_secs` or
`ttl_secs`, a blank `data_dir` or `session`, a `server` that is not `https` (or `http` with `allow_http`) or names no
host, `client_id` without `client_secret` (or the reverse), `session` with `password`, and `session` with an API key.
Building an instance runs nothing.

## Slots

| Slot | Answer |
| --- | --- |
| `describe` | title `Bitwarden`; `can_list`, `can_look` and `can_lock` true; `can_write` and `can_act` false |
| `state` | `Unlocked`; `Locked` with `takes_secret: true` when there is no password to unlock with; `Unavailable` with a why when the CLI is missing, not logged in (and no API key and password are set) or does not answer |
| `unlock` | the master password in `secret` runs `bw unlock`; `Refused` for a wrong one; `Locked` ("the master password is needed") for none |
| `lock` | forgets the session key; the instance stays locked until a caller unlocks it |
| `read` | fields by name; none named reads `password`, else `notes`; `totp` is the current code with `expires_in`; `unless_revision` answers `unchanged`; `Missing` for a non-id or an item not there |
| `look`, `list` | as `read` for the item; `list` pages by id (default 100, most 1000), `query` loose over id, title and hosts, `host` equal to one host of the item's URIs without regard to case |
| `write`, `remove`, `act` | unsupported |

Every slot answers a failure of `bw` as data: `Locked`, `Unavailable` (not installed, not logged in, host runs no
program, logged in to another server), `Unreachable` (stopped for the time limit, or `bw` failed) or `Refused`. A
call whose output is not what `bw` prints is a fault (`internal`) that quotes none of it. A `why` never quotes `bw`.

## Gotchas

- Give each instance a `data_dir` of its own: `bw` keeps one login per directory, and `lock` or a server change
  affects that login.
- `bw` is run with `--nointeraction`; the credential is in the program's environment (`BW_SESSION`,
  `BW_PASSWORD`, `BW_CLIENTID`, `BW_CLIENTSECRET`), and the other three are removed from a call that sets one.
- Reads see the vault as `bw` last synced it.
- The plugin library offers one provider; build instances from a configuration.
