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
  read made under a lease.
- **Providers loaded or linked.** Libraries are loaded from directories the settings name, and the registry is the
  caller's to share; a library that fails to load is in the report and takes nothing else down.
- **A host that runs programs** with `std::process` by default, for providers that drive a command.
- **Use without reading.** `inject` runs a program with secrets in its environment, on its input or in a file, and
  masks them in its output; `guacara run` is that on the command line.
- **The `guacara` command**, behind the feature `cli`.

## Installation

```bash
cargo add guacara --git https://github.com/Boriken-Dev/guacara
```

| Feature | Adds | Needed for | Default |
| --- | --- | --- | --- |
| `memory` | the memory provider, linked in as `guacara_secrets_memory` | tests, and a host's own tests | off |
| `system` | the provider over the system's own store (Credential Manager, Keychain, Secret Service), linked in as `system` | a host that keeps secrets in the system's store | off |
| `bitwarden` | the provider over a Bitwarden or Vaultwarden vault through the server's API, linked in as `bitwarden`; implies `http` | a host that reads secrets from a vault | off |
| `http` | `ProcessHost::fetch`: HTTP exchanges for providers, through the system's proxy and certificate verifier (`ureq` with `coqui-syshttp`) | a host whose providers talk to servers | off |
| `config-file` | `Settings::from_file`, `from_slice`, `default_path` (TOML and JSON, through anycfg) | reading a configuration file | off |
| `cli` | the `guacara` binary and `guacara::cli` (clap, a no-echo prompt, a log subscriber); implies `config-file`, `http`, `system` and `bitwarden` | the command line | off |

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
guacara copy secret:vault/a#password secret:vault/b#password
guacara run --env TOKEN=secret:vault/github#password -- ./deploy.sh   # use a secret without reading it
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

### Using a secret without reading it

`guacara run` hands secrets to a program and never shows them to the caller, so a script or an agent can use a
secret it is not meant to read:

```bash
guacara run --env DB_PASSWORD=secret:vault/db#password -- psql -h db.example.org app
guacara run --stdin secret:vault/token -- docker login --password-stdin registry.example.org
guacara run --file KUBECONFIG=secret:vault/cluster#config --timeout 60 -- kubectl get pods
```

- `--env NAME=<reference>` puts the value in the program's environment only. `--stdin <reference>` writes it to the
  program's standard input and closes it (this command's own input is then not passed on). `--file NAME=<reference>`
  writes it to a new file only its owner can read (mode 0600 in a 0700 directory on Unix; the user's own temporary
  directory on Windows), gives the path in the variable `NAME`, and removes the file when the program ends.
- Every reference is resolved first, with the same unlocking rules as `get`. One that is not done ends the command
  with that outcome's status, naming the reference and never a value, and the program is not started.
- The program's output passes through with every value replaced by `****` (`--no-mask` turns that off), also when a
  value is split across the chunks it is written in. A value shorter than 4 bytes is not masked, and a warning on
  standard error says so once. The program's output is no longer a terminal.
- The status is the program's (128 plus the signal on Unix; one that does not fit a byte is 255). Before the
  program starts, and when it cannot start (127 not found, 126 not startable) or is ended (124 by `--timeout`, which
  ends everything it started; 130 by an interrupt), the status is as the table says. The program gets this
  process's environment plus the named variables, and no value is ever an argument, a log line or an error.
- What it cannot promise: a program can print its secret in another form (base64, hex, split over lines, a hash) and
  that is not masked; a program that hands the value to something else, or writes it to a file of its own, is beyond
  it; a file is removed when the program ends, on an interrupt or a time limit, but not when this process is killed
  hard, in which case it stays readable by its owner only.

There is no `guacara env` that prints `export` lines: that would show the values. `run` is the way.

### Adding and updating without a value on screen

```bash
guacara set secret:vault/db --generate password=32 --charset symbols --public username=app --title "App database"
guacara set secret:vault/db --from-env password=NEW_PASSWORD        # from this command's own environment
guacara set secret:vault/tls --from-file key=./key.pem --host db.example.org
guacara set secret:vault/db --drop old_password --expect 7 --create-only
guacara copy secret:vault/db#password secret:backup/db#password     # read one, write the other, print nothing
```

`set` keeps the item named: `--from-env NAME=VAR` and `--from-file NAME=PATH` read the value of the field `NAME`
from this command's environment or a file (one trailing newline dropped), `--generate NAME[=LENGTH]` makes one from
the system's random source (`--charset alnum|alpha|lower|upper|digits|hex|symbols` or the characters themselves) and
prints it only with `--show`, `--public NAME=VALUE` keeps text that is not a secret, and `--title`, `--kind`,
`--host` (repeat), `--drop` (repeat), `--create-only` and `--expect <revision>` say what else changes. With none of
these, the value is read from standard input or a prompt that does not echo, as before; `--field NAME` names the
field it goes to. `list` and `look` never hold a value (public fields are described, not given).

## API overview

| Item | Purpose |
| --- | --- |
| `Guacara`, `Builder` | the instances and every operation; `Guacara::builder()` |
| `Settings`, `InstanceSettings`, `CacheSettings` | what it is built from, described by Guatiao |
| `Asker`, `Ask`, `Asked` | the host's callback for a person |
| `ProcessHost` | the default host: runs programs with `std::process`, a time or output limit ending the whole process tree; with `http`, makes HTTP exchanges through the system's proxy and certificate verifier |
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
