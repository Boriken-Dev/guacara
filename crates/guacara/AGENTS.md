# `guacara` — API header

Header-file-style reference for the `guacara` crate: every public item with its signature, contract and gotchas, so
the crate can be used without reading its source. It ships inside the package and is self-contained.
Development documentation lives with the source at <https://github.com/Boriken-Dev/guacara>.

| Feature | Adds | Default |
| --- | --- | --- |
| `memory` | the memory provider linked in, offered as `guacara_secrets_memory` | off |
| `system` | the system provider linked in, offered as `system` | off |
| `bitwarden` | the Bitwarden provider linked in, offered as `bitwarden` | off |
| `file` | the sealed-file provider linked in, offered as `file` | off |
| `config-file` | `Settings::{default_path, from_file, from_slice}` (TOML, JSON; `anycfg`, `guatiao-serde`) | off |
| `cli` | `guacara::cli` and the `guacara` binary (`clap`, `rpassword`, `tracing-subscriber`); implies `config-file`, `system`, `bitwarden` and `file` | off |

MSRV 1.89, edition 2024. A default build depends on `guacara-api`, `guatiao` (feature `load`) and `tracing`. The crate
forbids `unsafe`.

Imports: the root re-exports `Guacara`, `Builder`, `Settings`, `InstanceSettings`, `CacheSettings`,
`CacheFileSettings`, `CacheState`, `Asker`, `Ask`, `Asked`, `ProcessHost`, `Report`, `Line`, `ProviderEntry`, `InstanceInfo`, `Error`, `field_of` and the crate
`guacara_api` (which re-exports `guatiao`). With `cli`, the public module `cli`.

## Guacara

```rust
Guacara::builder() -> Builder
Builder::registry(self, Registry) -> Self        // the caller's registry; without one an empty one is made
Builder::settings(self, Settings) -> Self
Builder::host(self, impl Host + 'static) -> Self // default: ProcessHost
Builder::asker(self, impl Asker + 'static) -> Self   // optional
Builder::clock(self, impl Fn() -> Instant + Send + Sync + 'static) -> Self  // what the cache counts with; for tests
Builder::build(self) -> Result<Guacara, Error>   // Error::Loop only
```

`build` registers the linked providers (features `memory`, `system`, `bitwarden`, `file`) with `register_local`, then scans `Settings::libraries`
(only libraries that declare the kind `guacara_secrets`), then checks that no instance needs itself. A library that
fails to load never fails the build: see `Guacara::report`. `Guacara` is `Send + Sync`; instances are built the first
time they are used, since building one may need a secret from another.

Every operation blocks, takes the caller, and answers the provider's own model; what the provider says is not done
(locked, missing, refused, ...) is its `Outcome`, never an `Error`. The library starts no runtime, keeps no
process-wide state, installs no logger, prints nothing and never exits. It emits `tracing` events and never puts a
value in one.

```rust
Guacara::resolve(&self, &Reference, &Caller) -> Result<Read, Error>
Guacara::read(&self, instance: &str, Reading) -> Result<Read, Error>
Guacara::list(&self, instance: &str, Listing) -> Result<Listed, Error>
Guacara::look(&self, instance: &str, Looking) -> Result<Looked, Error>
Guacara::write(&self, instance: &str, Writing) -> Result<Written, Error>
Guacara::remove(&self, instance: &str, Removing) -> Result<Written, Error>
Guacara::act(&self, instance: &str, Acting, &Caller) -> Result<Acted, Error>
Guacara::state(&self, instance: &str, &Caller) -> Result<Lock, Error>
Guacara::unlock(&self, instance: &str, Unlocking) -> Result<Unlocked, Error>
Guacara::lock(&self, instance: &str, &Caller) -> Result<Lock, Error>
Guacara::instances(&self, &Caller) -> Vec<InstanceInfo>
Guacara::providers(&self) -> Vec<ProviderEntry>
Guacara::report(&self) -> &Report
Guacara::cache_state(&self) -> CacheState                  // Off, Locked or Open; never opens it
Guacara::cache_unlock(&self, password: Option<&Secret<String>>, &Caller) -> Result<Outcome, Error>
Guacara::cache_lock(&self)                                  // wipes every entry, closes the file
Guacara::cache_clear(&self) -> Result<(), Error>            // every entry, and the file's when open
#[non_exhaustive] pub enum CacheState { Off, Locked, Open }
field_of<'a>(&'a Read, &Reference) -> Result<&'a Field, Error>
```

- `resolve` reads the field the reference names, or the item's main field when it names none, and answers a `Read`
  with only that field. When the answer is done and the field is not in it (an item with no main field, a field
  that is not there) it is `Error::NoField`, never an empty value. `field_of` is that check, for a caller that
  reads through `read`.
- A locked answer is handled for `resolve`, `read`, `list`, `look`, `write`, `remove` and `act`, in this order:
  1. the instance has `unlock_with`: its secret is resolved through the other instance (which is unlocked the same
     way), the instance is unlocked with it and the call is made once more. Nobody is asked. If the other instance
     cannot give it the answer stays `Locked` with `needs_person` as the other said; a secret the provider refuses
     answers `Refused` with no `needs_person`.
  2. `Lock.takes_secret` and an attended caller and an `Asker`: the person is asked once (`Ask.wants` is a Guatiao
     schema: a sensitive string); text answers the secret, an object answers `Unlocking::input`.
     Declined, cancelled, timed out and nobody answer `Locked` with `needs_person`.
  3. not `takes_secret` and an attended caller: `unlock` is called once with no secret (the system shows its own
     window) and its `Waiting` is returned at once with no `needs_person`; `Done` repeats the call.
  4. otherwise, and for every unattended caller (`Caller.attended == false`): `Locked` with `needs_person`, and no
     provider call beyond `state`.
  `needs_person` on a returned answer is the library's word whatever the provider set.
- `read` of at most one field with no `lease` and no `unless_revision` goes through the cache when it is on.
- `write` and `remove` drop what the cache held of the item; `lock` drops what it held of the instance, and an
  instance seen answering `Locked` is dropped too.
- `lock` of a provider that cannot lock, and any slot a provider does not offer, is `Error::Fault` with
  `unsupported: true`.
- `instances` builds each instance without asking a person (it clones the caller with `attended = false`); one that
  cannot be built is listed with `why` and no state. It never shows a setting.
- `providers` lists what the registry offers of the kind, available or not, with the reason; a provider whose table
  does not fit the kind is listed unavailable.

## Settings (`guacara::Settings`)

```rust
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Default)]   // unknown keys refused
pub struct Settings { pub instances: BTreeMap<String, InstanceSettings>, pub cache: CacheSettings,
                      pub libraries: Vec<PathBuf> }
pub struct InstanceSettings { pub provider: String, pub settings: Map, pub unlock_with: Option<Reference> }
pub struct CacheSettings { pub enabled: bool /* false */, pub ceiling: u64 /* 300 s */,
                           pub serve_when_unreachable: bool /* false */, pub max_entries: u32 /* 1024 */,
                           pub file: Option<CacheFileSettings>, pub file_allowed: bool /* true */,
                           pub serve_fresh_from_file: bool /* false */ }
pub struct CacheFileSettings { pub path: PathBuf, pub key: Option<Reference> /* text */ }
// feature config-file
Settings::default_path() -> Result<PathBuf, Error>        // %APPDATA%\guacara.toml; $XDG_CONFIG_HOME/guacara.toml, else ~/.config/
Settings::from_file(&Path) -> Result<Settings, Error>     // .toml or .json, or a first line #!json; relative `libraries` and
                                                          // `cache.file.path` are made relative to the file's directory
Settings::from_slice(&[u8], name: &str) -> Result<Settings, Error>   // `name`'s extension chooses the format; default TOML
```

`InstanceSettings::settings` is the provider's own settings: they are checked against the provider's schema before it
is built, and an unknown key is refused. `unlock_with` is a reference in text (`secret:keys/master#password`). A
setting the provider's schema marks sensitive (at any depth) may be written as a reference and is resolved through
that instance before the provider is built; a text there that begins `secret:` must parse as a reference
(`Error::Settings` otherwise), so a literal secret that begins `secret:` cannot be written there. `Debug` of
`InstanceSettings` and `Settings` never prints a provider's settings. A secret written literally in a file is as
safe as the file.

The cache (`CacheSettings`): entries are keyed by instance, item and field and hold their fields as `Secret` values,
wiped when dropped. An entry ends at the sooner of the read's `expires_in`, any field's `expires_in` and `ceiling`
(none of them zero); until `ask_again_in` it answers without a call; past it the provider is asked with
`unless_revision` and an `unchanged` answer keeps the entry (its times counted again), a new revision replaces it.
A provider answering `Unreachable` past `ask_again_in` is answered from the entry only with
`serve_when_unreachable` and only before the entry's end; any other outcome drops the entry. A read under a lease
(asked or answered) is never kept. A full cache (`max_entries`) keeps what it has.

The offline copy (`cache.file`, feature `file`): a `guacara-sealed` file the entries are also written to while it
is open, whole, on every change (each entry's end and `ask_again_in` in seconds since the Unix epoch), so they
outlive the process. It is off (`CacheState::Off`) unless `enabled`, `file` and `file_allowed` are all set and the
feature is on. It opens by `cache_unlock` with a password (a password slot `passphrase`) or with none by the key
`file.key` names (32 bytes in base64, read without the cache and never kept in it; a key slot `key`); a file
that is not there is made with that one slot, and a wrong password or key is `Outcome::Refused`. With `key` it
also opens by itself, once, the first time a read goes through the cache; a failure is logged and leaves it
locked. Opening loads what it holds that has not ended (its life cut to `ceiling`), beside what memory holds,
which wins. An entry loaded from it answers only when its provider answers `Unreachable` and
`serve_when_unreachable` is on, or, with `serve_fresh_from_file`, until its `ask_again_in`; once the provider
answers, it is an ordinary entry. `cache_lock` wipes every entry and closes the file, and the key opens it again
only through `cache_unlock`. A write that fails closes the file and is logged; the cache answers all the same.
Two processes on one file: each writes what it holds, so the last writer's entries are what the file keeps.

## Asking a person (`guacara::{Asker, Ask, Asked}`)

```rust
pub trait Asker: Send + Sync { fn ask(&self, ask: Ask) -> Asked; }
#[non_exhaustive] pub struct Ask { pub title: String, pub wants: Value, pub instance: String,
                                   pub item: Option<String>, pub why: Option<String> }
#[non_exhaustive] pub enum Asked { Answered(Value) /* sensitive */, Declined, Cancelled, TimedOut, Nobody }
```

Called from the calling thread, for an attended caller only, and the call waits for the answer.

## The host (`guacara::ProcessHost`)

`ProcessHost` is a `Host` (`Debug, Clone, Copy, Default`): its base environment is the calling process's own, plus
`Run.env` minus `Run.remove_env`; a service supplies its own `Host` with the minimal environment it wants. It
writes `Run.input` to its standard input, and answers a `Ran` in wiped memory. `timeout_ms` ends the program and every process it started (a job object on Windows, a process group on Unix) and
answers a `Ran` with no status; output past `output_limit` ends them too and is a fault (the output is wiped, the
message quotes nothing); a program that cannot start is a fault. A program that exits but leaves a process behind is
not done until that process ends. On Windows it has no console window. It does not end a process that left the job or
the group on its own (a daemon in its own session), search anywhere but the calling process's `PATH`, or limit what
the program may touch. The Unix behaviour is written and cross-checked, not run.

## Reports (`guacara::{Report, Line, ProviderEntry, InstanceInfo}`)

```rust
pub struct Report { pub loaded: Vec<Line>, pub skipped: Vec<Line>, pub failed: Vec<Line> }   // Report::is_clean()
pub struct Line { pub source: String, pub what: String }
#[non_exhaustive] pub struct ProviderEntry { pub id: String, pub name: String, pub version: String,
                                             pub library: Option<String>, pub available: bool, pub why: Option<String> }
#[non_exhaustive] pub struct InstanceInfo { pub name: String, pub provider: String, pub title: Option<String>,
                                            pub state: Option<LockState>, pub why: Option<String>,
                                            pub unlock_with: Option<String> }
```

## Errors (`guacara::Error`)

`#[non_exhaustive]`, `Debug, Clone, PartialEq, Eq, Display, std::error::Error`. No message holds a value.

| Variant | When |
| --- | --- |
| `UnknownInstance { name }` | no instance of that name is configured |
| `Loop { instances }` | instances need each other in a circle; the names, the first repeated at the end |
| `UnknownProvider { instance, provider }` | the registry does not offer the provider |
| `ProviderUnavailable { instance, provider, why }` | offered, but not available here or its table does not fit the kind |
| `Settings { instance, why }` | the settings fail the provider's schema or the provider refuses them; `why` names a key |
| `NotGiven { instance, why }` | a setting's reference could not be read (locked, missing, ...) |
| `NoField { instance, item, field }` | the answer is done and has no such field (`None`: no main field to give) |
| `Fault { instance, unsupported, message }` | a provider's fault |
| `Config { why }` | the configuration could not be read: path and position, never a line |
| `Cache { why }` | the cache's offline copy is off (the reason), locked when clearing, or cannot be read, made or verified |

## Command line (feature `cli`: `guacara::cli`)

```rust
pub fn run(cli: Cli, out: &mut dyn Write, err: &mut dyn Write) -> u8     // the exit status
pub fn status_of(&Outcome) -> u8
pub struct Cli { pub config, pub format: Format, pub who, pub no_prompt, pub command: Command }   // clap Parser
pub enum Format { Text, Json }
pub const DONE: u8 = 0; FAILED = 1; USAGE = 2; LOCKED = 3; MISSING = 4; WAITING = 5; REFUSED = 6; UNAVAILABLE = 7; INTERRUPTED = 130;
```

`run` is everything the binary does after parsing: it reads the configuration (`--config`, `GUACARA_CONFIG`, else
the default path; a missing default file is no instances), prompts only when standard input and error are
terminals and `--no-prompt` is not given, and prints. Subcommands: `providers`, `instances`, `state [instance]`,
`list <instance> [--query] [--host]`, `look <reference>`, `get [--show] <reference>`, `set [--expect <revision>]
[--create-only] <reference>`, `remove (--yes | --dry-run) [--expect <revision>] <reference>`, `act <reference or
instance> <action> [--input key=value]...`, `unlock <instance>`, `lock <instance>`, `cache state`,
`cache unlock [--key]`, `cache lock`, `cache clear [--key]`.

- A secret (`set`, `unlock`, `cache unlock`, an `--input key=-`) is read from standard input when it is not a terminal (one
  trailing newline dropped), else from a prompt that does not echo; never from an argument.
- `get` prints state, field names, kinds and revision; with `--show` the value alone and one newline on standard
  output (with `--format json` it is in the document). Nothing else prints a value. `act` never prints a lease or a
  token. `set` with no field in the reference writes the field `password`.
- `--format json` is one pretty-printed document on standard output; an answer that is not done still prints it,
  with its `outcome` word (`done`, `missing`, `locked`, `unavailable`, `unreachable`, `waiting`, `refused`,
  `conflict`, `needs_input`, `ambiguous`) and says why on standard error.
- Status: 0 done, 1 failed (also conflict, ambiguous and faults), 2 wrong invocation (also an unknown instance),
  3 locked, 4 missing (also a field that is not there), 5 waiting or needs input, 6 refused, 7 unavailable or
  unreachable, 130 interrupted at a prompt. `state` with no name answers the highest status of any instance.
- `cache` prints the cache file's state word (`off`, `locked`, `open`). Each run is its own process: `cache
  unlock` checks the password (or with `--key` the key) and makes the file when it is not there, and the next run
  finds it locked; `cache lock` wipes only that run's memory; `cache clear` opens it first. A run that reads
  secrets uses the file only when `cache.file.key` opens it.

## Environment variables

| Name | Effect |
| --- | --- |
| `GUACARA_CONFIG` | the configuration file; the `--config` flag overrides it |
| `GUACARA_LOG` | the `tracing` filter of the binary's diagnostics on standard error; default `warn` |
| `NO_COLOR` | no colour in those diagnostics |

The library reads none; precedence is the flag, then the variable, then the file, then the default.

## Gotchas

- The models of `guacara_api` are `#[non_exhaustive]`: build a request with `Default` or its constructor and assign
  its fields.
- A `Caller` is the host's claim; `attended` is whether a person can be asked, and the library believes it.
- Two libraries offering one provider id load once; the rest is in `Report::skipped`.
- Keep the plugin libraries' directory out of the working directory's reach: a relative `libraries` path read from
  a file is relative to that file.
- The library holds the registry behind a lock only to find an offer; provider calls run outside it.
