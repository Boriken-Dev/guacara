# `guacara` — API header

Header-file-style reference for the `guacara` crate: every public item with its signature, contract and gotchas, so
the crate can be used without reading its source. It ships inside the package and is self-contained.
Development documentation lives with the source at <https://github.com/Boriken-Dev/guacara>.

| Feature | Adds | Default |
| --- | --- | --- |
| `memory` | the memory provider linked in, offered as `guacara_secrets_memory` | off |
| `system` | the system provider linked in, offered as `system` | off |
| `file` | the sealed-file provider linked in, offered as `file` | off |
| `bitwarden` | the Bitwarden provider linked in, offered as `bitwarden`; implies `http` | off |
| `http` | `ProcessHost::fetch` (`ureq` through `coqui-syshttp`: system proxy, OS certificate verifier) | off |
| `config-file` | `Settings::{default_path, from_file, from_slice}` (TOML, JSON; `anycfg`, `guatiao-serde`) | off |
| `inject` | `guacara::inject`: run a program with secrets handed to it and its output masked, and generate a value (`getrandom`) | off |
| `mcp` | `guacara::mcp`: the tool server for agents (the Model Context Protocol over a reader and a writer; JSON through `guatiao-serde`); implies `inject` | off |
| `sign` | `Guacara::sign` with the key an item holds, `Guacara::public_keys`, `KeyInfo` (`ssh-key`, `rsa`) | off |
| `ssh-agent` | `guacara::ssh_agent`: the SSH agent protocol over those keys, on a Unix socket or a Windows named pipe (`ssh-agent-lib`, `ssh-encoding`, `coqui-transport-pipe`); implies `sign` | off |
| `peers` | `guacara::peers`: what paired machines may use, served over `guacara-link`; implies `ssh-agent` | off |
| `remote` | the remote provider linked in, offered as `remote` | off |
| `cli` | `guacara::cli` and the `guacara` binary (`clap`, `rpassword`, `crossterm`, `ctrlc`, `tracing-subscriber`); implies `config-file`, `http`, `inject`, `mcp`, `peers`, `remote`, `system`, `bitwarden` and `file`, and brings `guacara-browser` | off |

MSRV 1.89, edition 2024. A default build depends on `guacara-api`, `guatiao` (feature `load`) and `tracing`. The crate
forbids `unsafe`.

Imports: the root re-exports `Guacara`, `Builder`, `Settings`, `InstanceSettings`, `CacheSettings`,
`CacheFileSettings`, `CacheState`, `Asker`, `Ask`, `Asked`, `ProcessHost`, `Report`, `Line`, `ProviderEntry`, `InstanceInfo`, `Error`, `SshAgentSettings`, `PeerSettings`, `ServeSettings`, `field_of`, with `sign` `KeyInfo`, and the crate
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
Guacara::find(&self, instance: &str, item: &str, &Caller) -> Result<Looked, Error>  // by its stored id exactly, else Missing
Guacara::places(&self, instance: &str, Placing) -> Result<Placed, Error>
Guacara::write(&self, instance: &str, Writing) -> Result<Written, Error>
Guacara::remove(&self, instance: &str, Removing) -> Result<Written, Error>
Guacara::act(&self, instance: &str, Acting, &Caller) -> Result<Acted, Error>
Guacara::sign(&self, instance: &str, Signing) -> Result<Signed, Error>   // see "Signing"
Guacara::public_keys(&self, instance: &str, item: Option<&str>, &Caller) -> Vec<KeyInfo>     // feature sign
Guacara::state(&self, instance: &str, &Caller) -> Result<Lock, Error>
Guacara::unlock(&self, instance: &str, Unlocking) -> Result<Unlocked, Error>
Guacara::lock(&self, instance: &str, &Caller) -> Result<Lock, Error>
Guacara::instances(&self, &Caller) -> Vec<InstanceInfo>
Guacara::providers(&self) -> Vec<ProviderEntry>
Guacara::report(&self) -> &Report
Guacara: Clone                                             // another handle on the same library, for another thread or asker
Guacara::with_asker(self, impl Asker + 'static) -> Self    // this handle asks a person through it
Guacara::without_unlocking(self) -> Self                   // this handle opens nothing: a locked instance answers Locked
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
- A locked answer is handled for `resolve`, `read`, `list`, `look`, `places`, `write`, `remove` and `act`, in this order:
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
  `list`, `look` and `places` never do.
- `places` is the provider's answer as it is: a provider that keeps no places is `Error::Fault` with `unsupported:
  true` (see `ProviderInfo::can_place`). A reference never names a place; an item is found by its id wherever it
  sits.
- `write` and `remove` drop what the cache held of the item; `lock` drops what it held of the instance, and an
  instance seen answering `Locked` is dropped too.
- `lock` of a provider that cannot lock, and any slot a provider does not offer, is `Error::Fault` with
  `unsupported: true`.
- `instances` builds each instance without asking a person (it clones the caller with `attended = false`); one that
  cannot be built is listed with `why` and no state. It never shows a setting.
- `providers` lists what the registry offers of the kind, available or not, with the reason; a provider whose table
  does not fit the kind is listed unavailable.

Changing instances while the library runs, for a host that edits the configuration (the desktop app):

```rust
Guacara::settings_schema(&self, provider: &str) -> Option<Value>       // the provider's settings schema; None if not offered
Guacara::instance_settings(&self, instance: &str) -> Option<&InstanceSettings>
Guacara::describe(&self, instance: &str, &Caller) -> Result<ProviderInfo, Error>   // builds it if needed
Guacara::check_instance(&self, name: &str, &InstanceSettings) -> Result<(), Error>
Guacara::set_instance(&mut self, name: &str, InstanceSettings) -> Result<(), Error>
Guacara::remove_instance(&mut self, name: &str) -> Result<InstanceSettings, Error>   // UnknownInstance if absent
```

- `check_instance` refuses an empty name, an `unlock_with` naming the instance itself, a provider not offered or not
  available, settings the provider's schema refuses, and **every sensitive setting that is not a reference** to
  another instance (`Error::Settings`, naming the setting, never its value). So settings saved this way never hold a
  secret; a file written by hand still may.
- `set_instance` checks, adds or replaces the instance (built again at its next use) and refuses a circle of
  references (`Error::Loop`) leaving the old one in place. Neither writes a file: see `Settings::write_file`.

## Using a secret without reading it (feature `inject`: `guacara::inject`)

```rust
pub enum Target { Env(String), Stdin, File(String) }
pub struct Binding { pub target: Target, pub reference: Reference }
pub fn resolve(&Guacara, &[Binding], &Caller) -> Result<Resolved, ResolveError>
pub enum ResolveError { Invalid(String), NotDone { reference, outcome, why, needs_person }, Failed { reference, error: Box<Error> } }
Resolved::short_values(&self) -> usize          // values under MIN_MASKED (4) bytes, which are not masked

#[non_exhaustive] pub struct Program { pub program: String, pub args: Vec<String>, pub timeout: Option<Duration>,
                                       pub mask: bool /* true */, pub inherit_stdin: bool /* false */,
                                       pub not_from_current_dir: bool /* false; Windows */ }
Program::new(program, args) -> Program
pub fn launch(&Program, Resolved, interrupt: &AtomicBool, sink: &mut dyn FnMut(Stream, &[u8]) -> bool)
    -> Result<Ended, LaunchError>
pub enum Stream { Out, Err }
pub enum Ended { Exited(i32), TimedOut, Interrupted, Stopped }
pub enum LaunchError { Scratch, Start(String), Wait }

pub struct Patterns; Patterns::new(values) -> Patterns; Patterns::masker() -> Masker   // Masker::{push, finish}
pub const MASK: &[u8] = b"****"; pub const MIN_MASKED: usize = 4;
pub fn generate(length: Option<usize>, charset: Option<&str>) -> Result<Secret<String>, GenerateError>
pub fn charset(name: &str) -> String            // alnum alpha lower upper digits hex symbols; else the characters themselves
pub const DEFAULT_LENGTH: usize = 24; pub const MAX_LENGTH: usize = 4096;
```

- `resolve` reads each binding with `Guacara::resolve` (the unlocking rules above) and stops at the first that is not
  done. An environment variable name twice, an empty one, one with `=`, or two for standard input is `Invalid`.
  Nothing it returns prints a value.
- `launch` runs the program over the calling process's environment plus the named variables, never an argument. A
  value for `Stdin` is written to a pipe that is then closed; without one the program's input is null, or this
  process's own with `inherit_stdin`. A `File` value is written to `secret-<n>` in a new directory (`0700`; files
  `0600` on Unix; on Windows the user's own temporary directory's permissions) whose path is the value of the
  variable; the directory is removed when `launch` returns. Output goes to `sink` in the order it arrives, masked
  when `Program::mask`: every value of 4 bytes or more, longest first, also when split across reads (a value is held
  back only while it could still become one). `sink` answering `false` ends the program.
- The program and everything it started (a job object on Windows, a process group on Unix) end at the time limit,
  when `interrupt` is raised, or when `sink` says stop. `Exited` is the code, or 128 plus the signal on Unix. A
  program that exits but leaves a process holding its output is waited for until that ends or a limit passes.
- Not promised: a value printed in another encoding is not masked; files stay after a hard kill of the calling
  process (owner-only).
- `generate` draws evenly (no modulo bias) from the operating system's random source; a charset of fewer than two
  different characters, or a length of 0 or over 4096, is refused.

```rust
pub enum Source { Reference(Reference), Generate { length: Option<usize>, charset: Option<String> }, Public(String),
                  Value(Secret<String>) }                       // #[non_exhaustive]
pub struct FieldSpec { pub name: String, pub source: Source }
pub fn build_fields(&Guacara, &[FieldSpec], &Caller) -> Result<Built, ResolveError>
pub struct Built { pub fields: Vec<Field>, pub generated: Vec<(String, Secret<String>)> }
```

- `build_fields` makes the fields of a `Writing`: a `Reference` is read inside the process with the unlocking rules
  of `resolve` (its kind and encoding come along; one that is not done is `NotDone`, naming it), a generated value is
  also given back in `generated` for a caller that may show it, `Public` marks the field public. A name empty or
  used twice, or a value that cannot be generated, is `Invalid`.

## Tools for agents (feature `mcp`: `guacara::mcp`; `guacara mcp`)

```rust
pub fn serve(&Guacara, &AgentSettings, interrupt: &AtomicBool, input: impl BufRead, output: impl Write)
    -> std::io::Result<()>          // until `input` ends
pub const REVISIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
```

The Model Context Protocol, `tools` only, as newline-delimited JSON-RPC 2.0 (what an agent host starts as a
subprocess), one request at a time, JSON read and written with `guatiao-serde`. `initialize` is answered with the
client's revision when it is in `REVISIONS`, else the first; `ping`, `tools/list` and `tools/call` are served;
notifications get no answer; a bad line is a `-32700` answer and the server goes on; an unknown method is `-32601`
and an unknown tool `-32602`. Nothing but protocol messages is written to `output`. Every tool call is made as the
caller `who = "mcp"`, `on_behalf` = the client's `clientInfo` (`name version`), `attended = false`, `purpose` = the
call's `purpose` argument; the server never prompts, so a locked instance answers `locked` with `needs_person`.

A result is `content` (the document as text) and `structuredContent` (the same document), with `isError` true for
any outcome that is not done. The document always has an `outcome` word (`done`, `missing`, `locked`, `refused`,
`conflict`, `unavailable`, ..., or `invalid` for arguments that do not fit) and, when it is not done, a `why`; no
error carries a value.

| Tool | Arguments (all take `purpose`) | Result |
| --- | --- | --- |
| `list_instances` | none | `instances`: name, provider, title, state |
| `state` | `instance` | `state`; `needs_person` when locked |
| `list_items` | `instance`, `query?`, `host?`, `under?`, `deep?` | `items` (at most 500, `truncated`): fields by name, kind and `public`, and `places`, never a value |
| `list_places` | `instance`, `under?`, `deep?` | `places`: `place` (as people write it), `segments`, `title`, `kind`, `writable`, `items` |
| `look_item` | `reference` | `item` as above |
| `add_item` | `instance`, `item?`, `title?`, `kind?`, `hosts?`, `places?`, `fields[]` | `item`, `revision`, `generated` (names only); a conflict when the item is there; only where `agents.write` names the instance |
| `update_item` | as `add_item` plus `drop[]`, `expect?`; `item` required | as `add_item`; `missing` when no item is stored under exactly that id; only where `agents.write` names the instance or the item |
| `use_secret` | `program`, `args[]`, `env{NAME: ref}`, `stdin: ref`, `files{NAME: ref}`, `timeout_seconds` (1 to 600, default 60) | `exit_status` (or `timed_out`/`stopped`), `stdout`, `stderr` masked and at most 64 KiB each (`output_limit_reached`) |
| `read_secret` | `reference` | `field` and `value`, only where `agents.reveal` names it |

A field of `add_item` and `update_item` is `{name}` plus exactly one of `reference` (another secret, read inside the
server), `generate` (`{length?, charset?}`, a new random value never returned), `public` (text, kept public) or
`value` (a plain secret, accepted only with `agents.accept_values`). A place is text as people write it
(`Work/Servers`, `\/` for a slash inside a name, `/` the top); `places` replaces where the item sits, `[]` is the
top.

The `agents` settings (all refuse by default; unknown keys are refused; a tool they refuse stays listed and answers
`refused` with the setting's name). The other tools change nothing:

| Setting | Default | Allows |
| --- | --- | --- |
| `agents.accept_values` | `false` | a plain secret value in an `add_item`/`update_item` call; refused, the answer says to use a reference or `generate` |
| `agents.run` | `"never"` | `use_secret` to run a program: `"allowlist"` (only the strings in `agents.programs`, matched exactly as the agent names the program) or `"any"`; refused, the answer names the setting |
| `agents.programs` | `[]` | with `run = "allowlist"`, the programs: a bare name, looked for in the absolute folders of the server's own `PATH` and never in the current directory (on Windows a `.bat` or `.cmd` with its extension), or an absolute path. The file found is what starts |
| `agents.variables` | `[]` | with `run = "allowlist"`, the names `env` and `files` may use, exactly (on Windows in any letter case); with `"any"`, every name |
| `agents.reveal` | `[]` | `read_secret` to give a value: `"<instance>"` or `"<instance>/<item>"` entries, the item by its stored id letter for letter; refused, the answer names the setting and suggests `use_secret`. Once it names anything, a `reference` in `add_item` and `update_item` is accepted only for what it names, wherever the copy goes |
| `agents.write` | `[]` | writing: `"<instance>"` (`add_item`, and `update_item` of any item) or `"<instance>/<item>"` (`update_item` of the item stored under exactly that id) |
| `agents.hosts` | `false` | `hosts` in `add_item` and `update_item`, also an empty list: an item's hosts decide which sites its login is filled in on |

The command's `mcp` subcommand serves on standard input and output with the configuration's `agents` settings; an
interrupt or termination ends a running program, removes its files and ends the server one second later. A program
`use_secret` runs has the server's environment and current directory plus the named variables, and its output is masked
as `run` masks it; with an allowlist, on Windows, `NoDefaultCurrentDirectoryInExePath` too. Allowing a program allows
everything its arguments, its configuration and the files of the current directory can make it do: an allowlist does
not hold back a shell, an interpreter or a program that starts others (`git -c alias.x=!…`).

## Settings (`guacara::Settings`)

```rust
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Default)]   // unknown keys refused
pub struct Settings { pub instances: BTreeMap<String, InstanceSettings>, pub cache: CacheSettings, pub agents: AgentSettings,
                      pub ssh_agent: SshAgentSettings, pub peers: BTreeMap<String, PeerSettings>,
                      pub serve: ServeSettings, pub libraries: Vec<PathBuf> }
pub struct PeerSettings { pub id: String, pub address: Option<String>, pub keys: Vec<String> /* [] */,
                          pub secrets: Vec<String> /* [] */, pub confirm: bool /* true */ }
pub struct ServeSettings { pub listen: Option<String> /* none */, pub identity: Option<PathBuf>,
                           pub in_app: bool /* false */ }
pub struct SshAgentSettings { pub keys: Vec<String> /* [] */, pub confirm: Vec<String> /* [] */,
                              pub endpoint: Option<PathBuf>, pub in_app: bool /* false */ }
pub struct InstanceSettings { pub provider: String, pub settings: Map, pub unlock_with: Option<Reference> }
pub struct CacheSettings { pub enabled: bool /* false */, pub ceiling: u64 /* 300 s */,
                           pub serve_when_unreachable: bool /* false */, pub max_entries: u32 /* 1024 */,
                           pub file: Option<CacheFileSettings>, pub file_allowed: bool /* true */,
                           pub serve_fresh_from_file: bool /* false */ }
pub struct CacheFileSettings { pub path: PathBuf, pub key: Option<Reference> /* text */ }
pub struct AgentSettings { pub accept_values: bool /* false */, pub run: RunPolicy /* never */,
                           pub programs: Vec<String> /* [] */, pub variables: Vec<String> /* [] */, pub reveal: Vec<String> /* [] */,
                           pub write: Vec<String> /* [] */, pub hosts: bool /* false */ }
pub enum RunPolicy { Never, Allowlist, Any }          // "never" | "allowlist" | "any" in a file
AgentSettings::check_value(&self) -> Result<(), Denied>
AgentSettings::check_run(&self, program: &str) -> Result<String, Denied>   // what to start: with an allowlist an absolute file
AgentSettings::check_variable(&self, name: &str) -> Result<(), Denied>     // a name in `env` or `files`
AgentSettings::check_reveal(&self, instance: &str, item: &str) -> Result<(), Denied>
AgentSettings::check_copy(&self, instance: &str, item: &str) -> Result<(), Denied>   // of a `reference` source
AgentSettings::check_write(&self, instance: &str, item: Option<&str>) -> Result<(), Denied>   // no item: adding one
AgentSettings::check_hosts(&self) -> Result<(), Denied>
pub struct Denied { pub why: String }                 // names the setting that would allow it; never a value
// feature config-file
Settings::default_path() -> Result<PathBuf, Error>        // %APPDATA%\guacara.toml; $XDG_CONFIG_HOME/guacara.toml, else ~/.config/
Settings::from_file(&Path) -> Result<Settings, Error>     // .toml or .json, or a first line #!json; relative `libraries`,
                                                          // `cache.file.path` and `serve.identity` are made relative to the file's directory
Settings::from_slice(&[u8], name: &str) -> Result<Settings, Error>   // `name`'s extension chooses the format; default TOML
Settings::to_text(&self, name: &str) -> Result<String, Error>        // JSON for a `.json` name, else TOML; LF, trailing newline
Settings::write_file(&self, &Path) -> Result<(), Error>              // makes the folder, writes `.<name>.new` beside it, renames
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
An older copy of the file put in its place while it is open drops what the file had given the cache, closes it and
logs a warning; the cache goes on from memory. A write that cannot take the file's lock within 5 seconds is skipped
and logged. Two processes on one file: each writes what it holds, so the last writer's entries are what the file keeps.

## Signing (`Guacara::sign`; feature `sign`: `Guacara::public_keys`, `guacara::KeyInfo`)

```rust
#[non_exhaustive] pub struct KeyInfo { pub instance: String, pub item: String, pub title: Option<String>,
                                       pub public_key: String /* one OpenSSH line */ }
```

`sign` asks a provider that signs itself (`can_sign`). For any other, with the feature `sign`, the item is one of kind
`key` whose field of kind `key` (`private_key` when several are) is an OpenSSH private key: Ed25519, ECDSA over P-256,
P-384 or P-521, RSA with SHA-256 or SHA-512 (the default). The field is read past the cache for each signature, wiped
after it and never in an answer. `Refused`: an algorithm the key does not have, one that hashes with SHA-1 (whoever
signs), a key under a passphrase, an item that is no key. Without the feature: `Fault` with `unsupported`.

`public_keys` answers the items of kind `key` an instance holds (or the one item), each with its public key: the
item's public field `public_key`, else worked out from the private key, read once for each revision of the item. What
does not answer gives none, and a warning in the log says why.

## The SSH agent (feature `ssh-agent`: `guacara::ssh_agent`; `guacara ssh-agent`)

```rust
pub struct SshAgent<'a>;                                              // Debug
SshAgent::new(&'a Guacara, SshAgentSettings, Caller) -> SshAgent<'a>
SshAgent::without_relaying(self) -> Self                              // offers no key of an instance that `relays`
SshAgent::confirming_every_use(self, every: bool) -> Self             // asks about every key, whatever `confirm` names
SshAgent::answer(&self, from: &str, request: &[u8]) -> Vec<u8>        // one message in, one out, both without their length
pub fn listen(endpoint: Option<&Path>) -> Result<Listener, Error>     // coqui_transport_pipe::Listener; None: this user's own
pub fn serve(&Listener, stop: &AtomicBool, answer: &(dyn Fn(&str, &[u8]) -> Vec<u8> + Sync))   // blocks until `stop`
pub fn failure() -> Vec<u8>                                           // SSH_AGENT_FAILURE
pub fn is_answered(request: &[u8]) -> bool                            // listing or signing
pub const MAX_MESSAGE: usize = 256 KiB; MAX_CONNECTIONS: usize = 32;
```

It answers `SSH_AGENTC_REQUEST_IDENTITIES` and `SSH_AGENTC_SIGN_REQUEST`; every other request, a malformed one and one
past `MAX_MESSAGE` is `SSH_AGENT_FAILURE`, decided by its number before anything is decoded. `keys` and `confirm` name
an instance (`vault`: every item of kind `key`) or one item (`vault/github`, its id letter for letter as it is stored);
an identity's comment is `<instance>/<item>`. A `keys` entry a provider finds by a title or another spelling offers
nothing, and the log names the stored id. A `confirm` entry that is no stored id asks about every key of its instance,
one that names no instance, or one that is locked or does not answer, about every key, and a key two entries hold is
asked about when either says so. A key in `confirm` is used only when `caller.attended`, the library has an `Asker` and it answers
`true`, asked at every use; otherwise refused. An RSA key signs with SHA-256 or SHA-512 as the request's flags say, and
a request with neither (SHA-1) or with a flag it does not know is refused. A certificate is not offered.

With no endpoint named it is `$XDG_RUNTIME_DIR/guacara-ssh-agent.sock` (or in `$TMPDIR`), and on Windows, where all users
share the names, `\\.\pipe\guacara-ssh-agent-<SID>` with this user's SID: read it from `Listener::name`, or from the line
the command prints. The endpoint opens to this user alone: a socket of mode 0600, refused in a directory others write to, or a pipe whose
descriptor names this user and takes no client of another machine; a connection whose user is not this one is closed.
A message has ten seconds to come in once it began. Every request leaves a `tracing` event at `info` with the target
`guacara::served`: `from`, `instance`, `item`, `outcome`, `why`; never the data or the signature.

## Paired machines (feature `peers`: `guacara::peers`; `guacara serve`, `guacara peers`)

```rust
pub struct Peers;                                                     // Debug; impl guacara_link::Serving
Peers::new(Arc<Guacara>, Caller, now: impl Fn() -> BTreeMap<String, PeerSettings> + Send + Sync + 'static) -> Peers
pub const KEPT_FOR: u64 = 300;                                        // seconds
/// Each field once: the secret ones the item holds first, then those it does not say it has, then the public ones.
pub fn fields_in_question(item: &ItemInfo, fields: &[String]) -> Vec<String>;
```

`guacara_link::serve(&listener, &identity, &(Arc::new(Peers::new(..)) as Arc<dyn Serving>), &stop)` serves them. `now` is
called for every request and once a second while one runs, so it should answer from what is true then. A peer is the one entry whose `id` is the
key its link proved; two entries with one id are refused both.

- `keys` and `secrets` name an instance or one item (`vault/github`) by its id letter for letter as it is stored: an item
  a provider finds by its title or another spelling is refused, with a warning that names the stored id. `keys` opens
  signing only, `secrets` reading only, and every field of it.
- Not granted, not there and not a name are one answer, `Refused`. Also refused: an instance whose `describe` says
  `relays` (or that cannot be described), an item of kind `session`, a read that names a lease, over 32 fields.
- `confirm`: asked through the `Asker` at every signature and every read, naming the machine, its id, the item and the
  fields (`fields_in_question`); refused unless the answer is `true`, and at once when `caller` is not attended. A read
  of so many names the item does not say it has that the question could not name each is refused unasked. Listing and
  looking, which give no value, ask nobody, not to unlock either: they are made for an unattended caller. For a read or
  a signature the instance may ask to be unlocked, for an attended caller, by `unlock_with` or the `Asker`, whose `why`
  then says for whom.
- One question waits for each peer, of any kind and over all its links: until it is answered, a request of that peer that
  needs another is refused (`Asked::Busy`), and one that needs none is answered.
- A peer's settings changed while a request ran give nothing.
- A `Read` done carries `expires_in`: at most `KEPT_FOR`, and 0 when it was confirmed. Its lease is never passed on. The
  library's own cache may answer it.
- A peer sees an item as `<instance>/<item>`, without actions. A page of `list` may be short or empty and have a `next`.
- Every request leaves an event at `info`, target `guacara::served`: `peer`, `request`, `item`, `outcome`, `why`.

## Asking a person (`guacara::{Asker, Ask, Asked}`)

```rust
pub trait Asker: Send + Sync { fn ask(&self, ask: Ask) -> Asked; }
#[non_exhaustive] pub struct Ask { pub title: String, pub wants: Value, pub instance: String,
                                   pub item: Option<String>, pub why: Option<String> }
#[non_exhaustive] pub enum Asked { Answered(Value) /* sensitive */, Declined, Cancelled, TimedOut, Busy, Nobody }
```

`title` and `why` hold no control, format or line separator character, whatever an item's title, a provider or a machine
says (`guacara_api::question::plain`), each such part at most 200 characters; `item` is the id as it is stored.
Called from the calling thread, for an attended caller only, and the call waits for the answer. `wants` is a schema: a
sensitive string for a secret, an object for a form, or a boolean for a yes or no (the use of a key marked for
confirmation), where only `Answered(true)` is a yes. A host that serves is asked from several threads at once. An asker
ends a question nobody answers by itself (`TimedOut`) and lets nothing typed before it was shown answer it; `Busy` is
for one that was not put, since whoever it is for has one waiting.

## The host (`guacara::ProcessHost`)

`ProcessHost` is a `Host` (`Debug, Clone, Copy, Default`): its base environment is the calling process's own, plus
`Run.env` minus `Run.remove_env`; a service supplies its own `Host` with the minimal environment it wants. It
writes `Run.input` to its standard input, and answers a `Ran` in wiped memory. `timeout_ms` ends the program and every process it started (a job object on Windows, a process group on Unix) and
answers a `Ran` with no status; output past `output_limit` ends them too and is a fault (the output is wiped, the
message quotes nothing); a program that cannot start is a fault. A program that exits but leaves a process behind is
not done until that process ends. On Windows it has no console window. It does not end a process that left the job or
the group on its own (a daemon in its own session), search anywhere but the calling process's `PATH`, or limit what
the program may touch. The Unix behaviour ran on Linux and macOS: both limits end the program and a sleeper it started, and no process is left.

With the feature `http`, `fetch` makes one exchange with `ureq` through `coqui-syshttp`: the system's proxy and the
operating system's certificate verifier. It refuses an `http` URL unless `Fetch::allow_http` is set, follows at most
five redirects and only within the URL's origin (scheme, host and port; another origin's redirect comes back as the
answer), and applies `timeout_ms` (default 60 s) to the whole exchange and `max_response_bytes` (default 64 MiB) to
the body. A name that does not resolve, a refused connection, a proxy or certificate failure is `error::unreachable`;
the time limit is `timed_out`; the size limit is `too_large`; no message quotes the server. Any status is an answer.
It starts no async runtime. Without the feature, `fetch` is the kind's default: unsupported.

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
| `Serve { why }` | an endpoint could not be made: its name is taken, is no endpoint or is in a shared directory |
| `Cache { why }` | the cache's offline copy is off (the reason), locked when clearing, or cannot be read, made or verified |

## Command line (feature `cli`: `guacara::cli`)

```rust
pub fn run(cli: Cli, out: &mut dyn Write, err: &mut dyn Write) -> u8     // the exit status
pub fn status_of(&Outcome) -> u8
pub fn started_by_browser(&[String]) -> bool
pub fn native_host() -> u8
pub struct Cli { pub config, pub format: Format, pub who, pub no_prompt, pub command: Command }   // clap Parser
pub enum Format { Text, Json }
pub const DONE: u8 = 0; FAILED = 1; USAGE = 2; LOCKED = 3; MISSING = 4; WAITING = 5; REFUSED = 6; UNAVAILABLE = 7; INTERRUPTED = 130;
```

`run` is everything the binary does after parsing: it reads the configuration (`--config`, `GUACARA_CONFIG`, else
the default path; a missing default file is no instances), prompts only when standard input and error are
terminals and `--no-prompt` is not given, and prints. Subcommands: `providers`, `instances`, `state [instance]`,
`list <instance> [--query] [--host] [--under <place> [--deep]]`, `places <instance> [--under <place>] [--deep]`,
`look <reference>`, `get [--show] <reference>`, `set <reference> [--expect
<revision>] [--create-only] [--title T] [--kind K] [--host H]... [--drop F]... [--field NAME] [--from-env NAME=VAR]...
[--from-file NAME=PATH]... [--generate NAME[=LENGTH]]... [--charset SET] [--public NAME=VALUE]... [--place
PLACE]... [--no-place] [--show]`,
`copy <from> <to> [--create-only] [--expect <revision>]`, `remove (--yes | --dry-run) [--expect <revision>]
<reference>`, `act <reference or instance> <action> [--input key=value]...`, `unlock <instance>`, `lock <instance>`,
`run [--env NAME=ref]... [--stdin ref] [--file NAME=ref]... [--mask|--no-mask] [--timeout s] -- <program> [args]...`, `mcp`,
`ssh-agent [--endpoint PATH] [--from PEER]`, `serve [--listen ADDR:PORT]`, `peers list`,
`peers pair <name> [--listen ADDR:PORT | --to HOST:PORT [--address HOST:PORT]]`, `peers remove <name>`,
`native install [--browser B]... [--extension ID]... [--profile DIR]`, `native uninstall`, `native status`, `native-host`,
`cache state`, `cache unlock [--key]`, `cache lock`, `cache clear [--key]`.

- A secret (`set`, `unlock`, `cache unlock`, an `--input key=-`) is read from standard input when it is not a terminal (one
  trailing newline dropped), else from a prompt that does not echo; never from an argument.
- `get` prints state, field names, kinds and revision; with `--show` the value alone and one newline on standard
  output (with `--format json` it is in the document). Nothing else prints a value. `act` never prints a lease or a
  token. `set` with no field in the reference writes the field `password`.
- `set` builds a `Writing` from its flags. The value on standard input (or a prompt) is kept in the field `--field`
  names, else the reference's field, else `password`, and is read only when `--field` is given or no other flag gives
  the item something to change (`--title`, `--kind`, `--host`, `--drop`, a `--from-*`, `--generate` or `--public`
  alone never read it). `--from-env` reads the command's own environment, `--from-file` a file (one trailing newline
  dropped), `--generate` the system's random source (`--charset`; `alnum` by default, length 24); a field named twice
  is a wrong invocation. Generated values are printed only with `--show`, once the write is done: alone on a line
  for one, `name=value` lines for several, in the JSON document as `generated`. `--host` replaces the item's hosts.
  A public field (`--public`) is kept marked public. Nothing else prints a value.
- A place on the command line is text as people write it: `Work/Servers`, `\/` for a slash inside a name, `/` the
  top. `list --under` keeps to the items directly in it (`--deep`: and beneath); `places` prints an indented tree
  (name, `[kind]`, the count of items directly in it, `read-only`) and in JSON each place as `place`, `segments`,
  `title`, `kind`, `writable` and `items`; `look` and `list` print an item's places as `place:` lines. `set --place`
  (repeatable) replaces the item's places, `--no-place` puts it at the top; an instance that keeps no places keeps
  the item where it was and a line on standard error says so.
- `copy` reads `<from>` (the unlocking rules of `get`) and writes it to `<to>` inside the process: the field is
  `<to>`'s, else `<from>`'s, else `password`; its kind and encoding come along. It prints only the outcome, the item
  and the revision. A source that is not done ends it with that status before anything is written.
- `--format json` is one pretty-printed document on standard output; an answer that is not done still prints it,
  with its `outcome` word (`done`, `missing`, `locked`, `unavailable`, `unreachable`, `waiting`, `refused`,
  `conflict`, `needs_input`, `ambiguous`) and says why on standard error.
- Status: 0 done, 1 failed (also conflict, ambiguous and faults), 2 wrong invocation (also an unknown instance),
  3 locked, 4 missing (also a field that is not there), 5 waiting or needs input, 6 refused, 7 unavailable or
  unreachable, 130 interrupted at a prompt. `state` with no name answers the highest status of any instance.
- `native` and `native-host` read no configuration and open no vault. `native install` registers the running program
  with this user's browsers (`guacara-browser`'s `registration`); `--profile` writes into one Chromium `--user-data-dir`
  instead. `native status` ends with 4 when no browser knows it. `native-host` is the relay a browser starts for the
  extension: the binary also takes a browser's own arguments for it (`started_by_browser`) before parsing, and
  `cli::native_host()` runs it. It owns standard input and output, so the caller may hold no lock on either.
- `cache` prints the cache file's state word (`off`, `locked`, `open`). Each run is its own process: `cache
  unlock` checks the password (or with `--key` the key) and makes the file when it is not there, and the next run
  finds it locked; `cache lock` wipes only that run's memory; `cache clear` opens it first. A run that reads
  secrets uses the file only when `cache.file.key` opens it.
- `ssh-agent` serves the keys `ssh_agent.keys` names until it is interrupted, and prints one line first,
  `SSH_AUTH_SOCK=<endpoint>` (`endpoint` in the JSON document). A key in `ssh_agent.confirm` is asked about on the
  terminal: `y` or `yes` and Enter, one question at a time, keys pressed before it was shown thrown away, and refused by
  itself two minutes after it was asked, its wait for its turn included.
- `ssh-agent --from <peer>` offers the keys the machine at `peers.<peer>.address` grants this one, and none of its own.
- `serve` prints `listening <address>` and `id <this machine's id>`, then serves until it is interrupted. `[peers]` is read
  from the file again for every request; one that cannot be read grants nothing. Instances are those of the start.
- `peers pair <name>` prints `listening`, `pin` and how long it stands, and waits; a wrong PIN spends it, and the three
  lines come again with another, three in all, with a word on standard error; `--to` reads the PIN from standard input
  or a prompt. Both write `[peers.<name>]` with `id` (and `address`, from `--address`, else `--to`) at the end of the
  configuration file, whose other lines stay, and grant nothing. `peers remove` takes the table out; a table written
  another way is left, with an error saying to edit it by hand. A `.json` file is written whole.
- `run` resolves every reference first (the unlocking rules of `get`); one that is not done ends the command with
  that outcome's status, a line on standard error naming the reference ("not started") and no program. Then the
  program's output passes through masked (`inject`), and the status is the program's: its code (255 when it does not
  fit a byte), 128 plus the signal on Unix. When it does not run to its end: 124 past `--timeout`, 130 interrupted
  (the program is ended and its files removed), 127 not found, 126 could not be started. No `env` subcommand prints
  `export` lines: that would show the values.
- Run by hand on Linux (aarch64 and x86-64) and macOS 15 (x86-64), with throwaway data: `run` with `--env`, `--stdin`
  and `--file` (the file 0600 in a 0700 directory while the program ran, gone after it ended, after `--timeout` (124)
  and after SIGINT and SIGTERM (130), no sleeper it started left; output masked, and shown with `--no-mask`); a
  reference that is missing ends it with status 4 and no program; `mcp` answered `initialize`, `tools/list`,
  `list_instances` and a refused `read_secret` (it names `agents.reveal`, no value on either stream); the offline
  cache opened by `cache unlock --key`, 0600, no plaintext in it, and with `serve_fresh_from_file` it answered a read
  while the instance's file was away. A command that reads a password (`cache clear` without `--key`) waits on a
  standard input that is not a terminal until it ends.

## Environment variables

| Name | Effect |
| --- | --- |
| `GUACARA_CONFIG` | the configuration file; the `--config` flag overrides it |
| `GUACARA_LOG` | the `tracing` filter of the binary's diagnostics on standard error; default `warn,guacara::served=info` (what is served is recorded) |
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
