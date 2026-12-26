<picture>
  <source media="(prefers-color-scheme: dark)" srcset="app/brand/banner.svg">
  <img src="app/brand/banner-light.svg" alt="Guácara: a cave's mouth with a light inside in the shape of a keyhole, and the name">
</picture>

# guacara

[![Version](https://img.shields.io/badge/version-planned-lightgrey.svg)](https://github.com/Boriken-Dev/guacara/blob/main/CHANGELOG.md#unreleased)
[![Rust version](https://img.shields.io/badge/rust-1.89%2B-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/Cargo.toml)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Boriken-Dev/guacara/test.yml)](https://github.com/Boriken-Dev/guacara/actions/workflows/test.yml)

Guácara is **one way to obtain secrets from many providers**: an operating system's credential store, a password
manager, a vault that lends what it holds. It keeps no secret itself. A provider is a Guatiao plugin of the kind
`guacara_secrets`; what a host gets back is data (found, missing, locked, waiting, refused), so a caller with
nobody at the screen can go on instead of waiting.

## Features

- **[`guacara-api`](https://github.com/Boriken-Dev/guacara/tree/main/crates/guacara-api)**: the kinds
  `guacara_secrets` and `guacara_host`, the models that cross them, `Reference` (`secret:<instance>/<item>#<field>`)
  and, behind `testing`, the contract suite every provider passes.
- **[`guacara`](https://github.com/Boriken-Dev/guacara/tree/main/crates/guacara)**: the library a host links: named
  instances built from a configuration, references resolved through them, one instance unlocking another, an
  optional cache in memory, an SSH agent over the keys they hold, and the `guacara` command line behind the feature
  `cli`.
- **[`guacara-secrets-memory`](https://github.com/Boriken-Dev/guacara/tree/main/providers/secrets/memory)**: a
  provider that keeps items in memory, for tests, with a plugin library beside it.
- **[`guacara-secrets-system`](https://github.com/Boriken-Dev/guacara/tree/main/providers/secrets/system)**: a
  provider over the system's own store (Windows Credential Manager, the macOS Keychain, the Linux Secret Service),
  with a plugin library beside it.
- **[`guacara-secrets-bitwarden`](https://github.com/Boriken-Dev/guacara/tree/main/providers/secrets/bitwarden)**: a
  provider over a Bitwarden or Vaultwarden vault that speaks the server's API itself, with a plugin library beside
  it.
- **[`guacara-secrets-file`](https://github.com/Boriken-Dev/guacara/tree/main/providers/secrets/file)**: a provider
  that keeps items in an encrypted file opened by a password or a key, with a plugin library beside it.
- **[`guacara-secrets-remote`](https://github.com/Boriken-Dev/guacara/tree/main/providers/secrets/remote)**: a provider
  over another machine's Guácara, with a plugin library beside it.
- **[`guacara-link`](https://github.com/Boriken-Dev/guacara/tree/main/crates/guacara-link)**: the link between two
  machines: pairing by a PIN, proven keys, and signing and reading over it. What a paired machine may use is nothing
  until the other's configuration grants it.
- **[`guacara-browser`](https://github.com/Boriken-Dev/guacara/tree/main/crates/guacara-browser)**: the link a browser's
  extension asks the running desktop app for a login over: paired once in the app, every request decided there.
- **[`guacara-sealed`](https://github.com/Boriken-Dev/guacara/tree/main/crates/guacara-sealed)**: the encrypted file
  itself, one master key under password and key slots, with nothing of Guácara in it.
- **[`guacara-app`](https://github.com/Boriken-Dev/guacara/tree/main/crates/guacara-app)** and
  **[`guacara-native`](https://github.com/Boriken-Dev/guacara/tree/main/crates/guacara-native)**: what the desktop
  app asks of the library, as one Guatiao kind, and the native file the app ships it in.
- **[`clients/browser`](https://github.com/Boriken-Dev/guacara/tree/main/clients/browser)**: the browser extension that
  fills logins from the running desktop app, for Chrome and Edge.
- **[`app/`](https://github.com/Boriken-Dev/guacara/tree/main/app)**: the desktop app (Windows, macOS, Linux) on
  caney: the instances and their locks, the items of each, and one item at a time, a secret read only when it is
  revealed or copied.
- Items are records of typed fields, listed without their values, read several fields at once, written against a
  revision, and offer actions such as check out and check in.

## Installation

```toml
[dependencies]
guacara-api = { git = "https://github.com/Boriken-Dev/guacara" }
```

| Feature | Adds | Needed for |
| --- | --- | --- |
| `guacara-api/testing` | `NoHost` and the contract suite | testing a provider or a host |
| `guacara/memory` | the memory provider linked in | tests of a host |
| `guacara/system` | the system provider linked in, as `system` | keeping secrets in the system's store |
| `guacara/bitwarden` | the Bitwarden provider linked in, as `bitwarden` | reading secrets from a vault |
| `guacara/file` | the sealed-file provider linked in, as `file` | keeping secrets in an encrypted file |
| `guacara/ssh-agent` | an SSH agent over the keys the instances hold | serving SSH keys |
| `guacara/peers` | the agent and reads of secrets for paired machines | serving other machines |
| `guacara/remote` | the remote provider linked in, as `remote` | reading another machine's secrets |
| `guacara/config-file` | `Settings::from_file` (TOML, JSON) | reading a configuration file |
| `guacara/cli` | the `guacara` command (and the system, Bitwarden, file and remote providers) | the command line |

## Quick start

A provider's test runs the whole contract against one instance:

```rust,ignore
use guacara_api::testing::{Setup, suite};

suite::run_all(&guacara_secrets_memory::Memory::new(), &Setup::new());
```

## API overview

| Crate | Purpose |
| --- | --- |
| `guacara-api` | kinds, models, references, the contract suite |
| `guacara` | instances, the resolver, unlocking, the cache, the command line |
| `guacara-secrets-memory` | the provider that keeps items in memory |
| `guacara-secrets-memory-plugin` | that provider as a library a host loads |
| `guacara-secrets-system` | the provider over the system's own store |
| `guacara-secrets-system-plugin` | that provider as a library a host loads |
| `guacara-secrets-bitwarden` | the provider over a Bitwarden or Vaultwarden server's API |
| `guacara-secrets-bitwarden-plugin` | that provider as a library a host loads |
| `guacara-secrets-file` | the provider that keeps items in a sealed file |
| `guacara-secrets-file-plugin` | that provider as a library a host loads |
| `guacara-secrets-remote` | the provider over another machine's Guácara |
| `guacara-secrets-remote-plugin` | that provider as a library a host loads |
| `guacara-link` | the paired link between two machines |
| `guacara-browser` | the browser link: pairing, which logins match a site, the relay a browser starts |
| `guacara-sealed` | the sealed file: one master key under password and key slots |

## Development

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
```

### Releasing

Nothing is published yet.

## License

[MPL-2.0](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE).
