# guacara-secrets-bitwarden

[![Version](https://img.shields.io/badge/version-planned-lightgrey.svg)](https://github.com/Boriken-Dev/guacara/blob/main/CHANGELOG.md#unreleased)
[![Rust version](https://img.shields.io/badge/rust-1.89%2B-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/Cargo.toml)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Boriken-Dev/guacara/test.yml)](https://github.com/Boriken-Dev/guacara/actions/workflows/test.yml)

A Guácara provider over **a Bitwarden or Vaultwarden vault**, through the `bw` command line. The vault is decrypted
on this host by `bw`; the provider keeps no secret of its own and holds the session key in memory only.

## Features

- Lists, looks at and reads items. An item's id is Bitwarden's own id. Fields: `username`, `password` (the main
  field), `totp` (the current code, with the seconds it lasts), `totp_seed`, `uri`, `notes` and every custom field by
  its name. A note with no password reads its `notes` as the main field.
- `list` takes a `query` (loose over id, title and hosts) and a `host` (equal to one host of the item's addresses,
  without regard to case); the hosts come from the item's URIs.
- Locked, unlocked and unauthenticated are told apart: a locked vault takes the master password through `unlock`; an
  unauthenticated CLI is `unavailable` with a reason.
- `bw` runs only through the host the caller passes, with the credential in the program's environment, never in an
  argument. A `BW_SESSION`, `BW_PASSWORD`, `BW_CLIENTID` or `BW_CLIENTSECRET` the host's own environment holds is
  removed from every call that does not set it.
- What `bw` prints is never quoted in an answer, a `why` or an error.

## Installation

```bash
cargo add guacara-secrets-bitwarden --git https://github.com/Boriken-Dev/guacara
```

With the `guacara` library, turn on its feature `bitwarden` (the `cli` feature does); a host that loads providers
from files loads the plugin crate `guacara-secrets-bitwarden-plugin`. Either way the provider's id is `bitwarden`.
The `bw` program must be installed and, unless an API key is given, logged in (`bw login`).

## Quick start

```toml
[instances.vault]
provider = "bitwarden"
[instances.vault.settings]
data_dir = "/home/me/.guacara/bw"     # a state directory of its own
server = "https://vault.example"
client_id = "user.0000..."
```

```bash
guacara unlock vault
guacara get --show secret:vault/6b1e4f2a-...#password
```

## Configuration

| field | default | what |
| --- | --- | --- |
| `program` | `bw` | the Bitwarden CLI, found on the host's search path when not a path |
| `server` | the CLI's own | the vault's address; `https` only unless `allow_http` is set; set once while the CLI is logged out, and an instance whose CLI is logged in to another server is `unavailable` |
| `allow_http` | `false` | accept an `http` server address: the vault stays encrypted, but the API key and the proof of the master password cross the network in the clear |
| `data_dir` | the CLI's own | the CLI's state directory (`BITWARDENCLI_APPDATA_DIR`); give each instance its own, so it never logs out or locks a CLI a person uses |
| `session` | none | a session key already made (`bw unlock --raw`), a secret; not with `password` |
| `password` | none | the master password the instance unlocks with when first needed, a secret |
| `client_id`, `client_secret` | none | an API key, to log the CLI in when it is not; set together |
| `timeout_secs` | `60` | how long one call of `bw` may take |
| `ttl_secs` | none | how long a host may keep what it read (`ask_again_in`); a code's own end wins when sooner |

An unknown key is refused.

## Behaviour worth knowing

- **Session.** The key `unlock` or the configured password makes is kept in the instance, in memory. A key that
  lapsed is replaced once from the configured password; with none, the vault answers `locked` and a caller unlocks it.
  `lock` forgets the key and keeps the vault locked for this instance until a caller unlocks it; it runs `bw lock`
  only when the instance has a `data_dir` of its own.
- **Reads see the vault as `bw` last synced it.** Run `bw sync` to see a change made elsewhere.
- **No write.** `can_write` is false: `write` and `remove` are unsupported. Items are made in a Bitwarden client.
- **Ids.** A name is not an id: a read of anything but a Bitwarden id (8-4-4-4-12 hexadecimal digits) is `missing`
  and `bw` is not asked.
- **Listing.** One call of `bw list items` per page, ordered by id, a page of 100 by default and 1000 at most.
- **Not done.** Attachments, cards, identities and keys (they list; only login and note fields read), organisations'
  collections, `bw sync`, and the item kind `session`.

## API overview

| Item | Purpose |
| --- | --- |
| `Bitwarden` | the provider, `SecretProvider` and a Guatiao provider with the id `bitwarden` |
| `BitwardenSettings` | its settings |

## Development

```bash
cargo test -p guacara-secrets-bitwarden
GUACARA_TEST_BW_PASSWORD=... GUACARA_TEST_BW_ITEM=<id> cargo test -p guacara-secrets-bitwarden --test live -- --ignored
```

The contract suite and the behaviour tests run against a stand-in for the host that answers what `bw` prints; no real
`bw` runs. The live test needs a logged-in `bw` and is ignored unless asked for.

### Releasing

Nothing is published yet.

## License

[MPL-2.0](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE).
