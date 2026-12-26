# guacara

[![Version](https://img.shields.io/badge/version-planned-lightgrey.svg)](https://github.com/Boriken-Dev/guacara/blob/main/CHANGELOG.md#unreleased)
[![Rust version](https://img.shields.io/badge/rust-1.89%2B-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/Cargo.toml)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Boriken-Dev/guacara/test.yml)](https://github.com/Boriken-Dev/guacara/actions/workflows/test.yml)

**One way to obtain secrets from many providers, with no secret kept by this crate.** It builds named instances of
Guatiao providers of the kind `guacara_secrets` from a configuration, resolves references
(`secret:<instance>/<item>#<field>`), unlocks a locked instance with the secret of another or through the host's
own prompt, keeps an optional cache in memory, and ships the `guacara` command.

## Features

- **Instances from settings.** Each is a provider id and that provider's settings, checked against its schema before
  it is built. A setting the provider marks sensitive may be written as a reference and is read through another
  instance first; a circle of instances is refused with an error that names them.
- **Answers are data.** Locked, missing, waiting, refused and unreachable come back as an `Outcome` inside the
  provider's own model; an `Error` is for what stopped the call.
- **Nobody is prompted by the library.** A locked instance is opened by `unlock_with` (the secret of another
  instance), by the host's `Asker` for an attended caller, or by letting the system show its own window; otherwise
  it answers `Locked` with `needs_person` and returns at once.
- **A cache in memory**, off unless the settings turn it on: entries in wiped memory, dropped at the sooner of the
  provider's end and the host's ceiling, asked about again at `ask_again_in`, emptied by `lock`, never holding a
  read made under a lease. With the feature `file`, an offline copy in a sealed file keeps the entries across
  restarts, opened by a password or a key and answering when a provider is unreachable.
- **Providers loaded or linked.** Libraries are loaded from directories the settings name, and the registry is the
  caller's to share; a library that fails to load is in the report and takes nothing else down.
- **A host that runs programs** with `std::process` by default, for providers that drive a command.
- **The `guacara` command**, behind the feature `cli`.

## Installation

```bash
cargo add guacara --git https://github.com/Boriken-Dev/guacara
```

| Feature | Adds | Needed for | Default |
| --- | --- | --- | --- |
| `memory` | the memory provider, linked in as `guacara_secrets_memory` | tests, and a host's own tests | off |
| `system` | the provider over the system's own store (Credential Manager, Keychain, Secret Service), linked in as `system` | a host that keeps secrets in the system's store | off |
| `bitwarden` | the provider over a Bitwarden or Vaultwarden vault through the `bw` command line, linked in as `bitwarden` | a host that reads secrets from a vault | off |
| `file` | the provider that keeps items in a sealed file opened by a password or a key, linked in as `file`; and the cache's offline copy in a sealed file (`cache.file`) | a host that keeps secrets in an encrypted file, or cache entries across restarts | off |
| `config-file` | `Settings::from_file`, `from_slice`, `default_path` (TOML and JSON, through anycfg) | reading a configuration file | off |
| `cli` | the `guacara` binary and `guacara::cli` (clap, a no-echo prompt, a log subscriber); implies `config-file`, `system`, `bitwarden` and `file` | the command line | off |

A default build depends on `guacara-api`, `guatiao` and `tracing` only.

## Quick start

```rust
use guacara::{Error, Guacara, Settings};
use guacara_api::{Caller, Reference};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let guacara = Guacara::builder().settings(Settings::default()).build()?;
let reference: Reference = "secret:vault/github#password".parse()?;
// No instance is configured, so there is nothing to ask: an error of the library's own.
let error = guacara.resolve(&reference, &Caller::new("my-service")).unwrap_err();
assert_eq!(error, Error::UnknownInstance { name: "vault".into() });
# Ok(())
# }
```

A configuration names instances; `settings` is the provider's own:

```toml
libraries = ["providers"]            # directories provider libraries are loaded from

[cache]
enabled = true                       # off unless turned on
ceiling = 300                        # the most seconds an entry lives
serve_when_unreachable = true        # an unreachable provider is answered from an entry that has not ended

[cache.file]                         # feature `file`: the entries also kept in a sealed file
path = "cache.sealed"
key = "secret:keys/cache#key"        # 32 bytes in base64 that open it; without it, `cache_unlock` with a password

[instances.keys]
provider = "guacara_secrets_memory"

[instances.vault]
provider = "guacara_secrets_memory"
unlock_with = "secret:keys/master#password"   # the secret of another instance opens this one
[instances.vault.settings]
password = "secret:keys/master#password"      # a sensitive setting written as a reference
```

## Command line

```bash
guacara providers                                  # what is on offer
guacara instances                                  # configured instances and whether each is locked
guacara state [instance]
guacara list vault --query github --host github.com
guacara look secret:vault/github
guacara get secret:vault/github#password          # state, field names, revision: never the value
guacara get --show secret:vault/github#password    # the value, alone on standard output
echo "$VALUE" | guacara set secret:vault/github#password
guacara remove --yes secret:vault/github           # --dry-run says what would go
guacara act secret:vault/github check_out
echo "$PASSWORD" | guacara unlock vault
guacara lock vault
guacara cache state                                # the cache file: off, locked or open
echo "$PASSWORD" | guacara cache unlock            # opens it for this run, making it when it is not there
guacara cache clear --key                          # opened by cache.file.key, then emptied
```

Global flags: `--config <path>` (or `GUACARA_CONFIG`), `--format text|json`, `--who <name>`, `--no-prompt`. A secret
is read from standard input when it is not a terminal, else from a prompt that does not echo; it is never an
argument. `--format json` never holds a value unless `get --show` is given. Diagnostics are on standard error;
`GUACARA_LOG` is their filter (default `warn`).

| Status | Meaning |
| --- | --- |
| 0 | done |
| 1 | failed |
| 2 | wrong invocation (also: an unknown instance) |
| 3 | locked, and nobody could unlock it |
| 4 | missing: the item, the field |
| 5 | waiting for somebody else, or more input is needed |
| 6 | refused |
| 7 | the provider is unavailable here or unreachable now |
| 130 | interrupted at a prompt |

## API overview

| Item | Purpose |
| --- | --- |
| `Guacara`, `Builder` | the instances and every operation; `Guacara::builder()` |
| `Settings`, `InstanceSettings`, `CacheSettings`, `CacheFileSettings` | what it is built from, described by Guatiao |
| `CacheState` | where the cache's offline copy stands: `cache_state`, `cache_unlock`, `cache_lock`, `cache_clear` |
| `Asker`, `Ask`, `Asked` | the host's callback for a person |
| `ProcessHost` | the default host: runs programs with `std::process`; a time or output limit ends the whole process tree |
| `Report`, `ProviderEntry`, `InstanceInfo` | what loaded, what is offered, what is configured |
| `Error`, `field_of` | the library's errors, and the field a reference names in an answer |
| `cli` | the command line (feature `cli`) |

## Development

```bash
cargo test -p guacara --all-features
```

The tests load the memory provider's plugin library from beside the test binary, count the reads that reach a
provider to test the cache, and run the built `guacara` binary for each subcommand.

### Releasing

Nothing is published yet.

## License

[MPL-2.0](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE).
