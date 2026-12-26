# Changelog

All notable changes to this project are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `guacara-api`: the Guatiao kind `guacara_secrets` (`SecretProvider`: `describe`, `read`, `state`, `unlock`, `lock`,
  `list`, `look`, `write`, `remove`, `act`; `state` and `lock` take a `Stating` and a `Locking` naming the caller) and
  the object kind `guacara_host` (`Host::run`), with the models that cross them. Missing, locked, unavailable,
  unreachable, waiting, refused, conflicting and ambiguous are an `Outcome` in the answer, never a fault; a word an
  older build does not know reads as `Outcome::Unknown`, which is not done, and a lock state it does not know reads
  as `LockState::Unknown`, which does not answer now (`LockState::is_unlocked`).
  No answer defaults how it ended: one without its `outcome` (a `Lock` without its `state`) fails to decode. A field
  is secret unless it says `public`. Every value is a `Secret<String>`, a slot that carries one answers a `Value` in
  wiped memory (`Answer`), and no model prints a value. `Reference` parses and prints
  `secret:<instance>/<item>#<field>`.
- `guacara-api`: leases (a check out answers one, a `Secret<String>`, with `lease_ends_in`; reads and check ins name
  it; checking in one already gone is done), writes that name no item, `create_only`, `drop` and `expect`, `hosts`
  that are left (absent), replaced (a list) or cleared (an empty list), reads of the main field (never a seed or a
  private key) and `unless_revision`, listing by exact host, actions of the provider itself, a second step for
  `unlock`, and `Caller::on_behalf` and `deadline_ms`. Every model whose fields allow it is `Clone`.
- `guacara-api`: what `needs_person` means (nothing the host could give would do; only a person can: a locked provider
  that takes a secret does not set it), how `unlock` behaves for an attended and an unattended caller (a provider
  never waits for a person inside a call), and the environment of `Host::run` (the host chooses the base; a provider
  relies only on what it names in `env` and names in `remove_env` what must not be there), each said once.
- `guacara-api` feature `testing`: `NoHost`, `NoisyHost`, `Setup` and `suite`, the contract every provider passes:
  capability flags agree with unsupported slots, revisions are never a digest of a value, two writers at once leave
  one done and one conflict, the main field is never a seed or a key, an encoded field comes back as written, leases
  are exclusive or not as `Setup::exclusive_leases` says, and no answer quotes a program's output.
  `Setup::with_host` lends the provider a host of its own (a stand-in for the program it runs) on every call but the
  noisy-host check, and `Setup::with_unlock_without_secret` says a provider is opened by the system's own window:
  unattended `unlock` answers `locked` with `needs_person`, attended it answers `waiting` or done at once.
- `guacara-api`: `include/guacara.kinds.json`, the description other languages' kinds are generated from, and
  `include/guacara.schemas.json`, each model's schema by name for script SDKs; the kinds' tables, the models'
  required keys and both documents are pinned by a test.
- `guacara-api`: the slots and models are generation 0. From here a kind grows only by appending slots with a default
  body, and a model only by adding fields that default; the contract test fails on any other change to a signature.
- `guacara-secrets-memory` and its plugin library: a provider that keeps items in the instance, with a password that
  locks it and `set_password` to change it, paging, revisions, and `check_out` and `check_in` with leases on
  lendable items, exclusive or, with `exclusive_leases` off, many at once.
- `guacara`: the library a host links. `Settings` (described by Guatiao, unknown keys refused) name instances by
  provider and provider settings, checked against the provider's schema before it is built; a setting the provider
  marks sensitive may be a reference read through another instance, and a circle of instances is refused with an
  error naming them. `Guacara::builder()` takes the caller's registry, the settings, a `Host` (by default one that
  runs programs with `std::process`) and an `Asker`. `resolve`, `read`, `list`, `look`, `write`, `remove`, `act`,
  `state`, `unlock`, `lock`, `instances` and `providers` all block and take the caller; a missing field of a done
  answer is an error naming the instance, item and field, never an empty value.
- `guacara`: a locked instance is unlocked by the secret of another (`unlock_with`), by the host's `Asker` for an
  attended caller, or by calling `unlock` once for a system that shows its own window; otherwise it answers `Locked`
  with `needs_person` and returns at once. The library never prompts. `ProcessHost` starts programs from the calling
  process's environment and ends every process a program started when its time or output limit is passed (a job
  object on Windows, a process group on Unix); a service supplies its own host.
- `guacara`: a cache in memory, off unless turned on: wiped entries keyed by instance, item and field, dropped at the
  sooner of the provider's end and the configured ceiling, asked again at `ask_again_in` (an unreachable provider is
  answered from the entry only when the settings allow it), replaced by a new revision, emptied by `lock`, and never
  holding a read made under a lease.
- `guacara` features: `memory` (the memory provider linked in), `config-file` (TOML or JSON through anycfg) and
  `cli`.
- `guacara` command: `providers`, `instances`, `state`, `list`, `look`, `get`, `set`, `remove`, `act`, `unlock` and
  `lock`; `--config` (`GUACARA_CONFIG`), `--format text|json`, `--who`, `--no-prompt`; a secret comes from standard
  input or a prompt that does not echo, never an argument, and a value is printed only by `get --show`. Exit
  statuses: 0 done, 1 failed, 2 wrong invocation, 3 locked, 4 missing, 5 waiting or needs input, 6 refused,
  7 unavailable or unreachable, 130 interrupted.
- `guacara-secrets-system` and its plugin library: a provider over the system's own credential store (Windows
  Credential Manager, the macOS Keychain, the Linux Secret Service through `keyring-core`), with the id `system` and a
  `service` setting that names the entries it keeps. An item is one encoded record, so its fields, kinds, hosts and
  title survive; a record over what Credential Manager holds is cut into chunks, written before the head that names
  them, so a write that stops half way leaves the old value. Revisions are a counter of the service, which goes with its last item (so an emptied service leaves nothing in the
  store and counts again from 1), and a check and its write hold a lock file shared between processes. A locked store answers `locked` with `needs_person`. It never
  opens the real store in a test process or when `GUACARA_NO_REAL_STORE=1` is set (every call answers `unavailable`).
  `unlock` asks the system to open its store: unattended it answers `locked` with `needs_person`, attended it asks for
  the system's own window and answers `waiting` at once (`lock` is unsupported, `can_lock` is true). Credential
  Manager is never locked. On the Secret Service the default collection's lock is read before each call, a missing
  service answers `unavailable` at once (kept for ten seconds) and a call is time-limited; the Keychain has no read of
  its lock that cannot prompt, so its prompt appears when the store is next used. Run on Windows; the macOS and Linux
  stores are type-checked, not run.
- `guacara` feature `system` links the system provider in; `cli` turns it on.
- `guacara-secrets-bitwarden` and its plugin library: a provider over a Bitwarden or Vaultwarden vault through the `bw`
  command line, with the id `bitwarden`. It lists, looks at and reads items (`username`, `password`, the current `totp`
  code with the seconds it lasts, `notes`, custom fields), tells a locked, an unlocked and an unauthenticated vault
  apart, and unlocks with the master password, keeping the session key in memory only. `bw` runs only through the
  host, with the credential in the program's environment and never in an argument; an inherited `BW_*` credential is
  removed from every call. Nothing `bw` prints is quoted. It offers no write. Settings: `program`, `server`,
  `allow_http`, `data_dir`, `session`, `password`, `client_id`, `client_secret`, `timeout_secs`, `ttl_secs`. Tested
  against a stand-in for the host that answers what `bw` prints; a test against a real vault is ignored unless asked.
- `guacara` feature `bitwarden` links the Bitwarden provider in; `cli` turns it on.
- `guacara-sealed`: an encrypted file like LUKS, with nothing of Guácara in it. One random master key encrypts the
  payload (XChaCha20-Poly1305, a fresh HKDF-SHA256 payload key and a fresh 192-bit nonce on every write) and each key
  slot wraps it under a password (Argon2id, 64 MiB, 3 passes, 1 lane) or a 32-byte key (HKDF-SHA256). A header code
  under a key derived from the master key covers the slot table and the payload's salt, so a slot added, removed,
  altered or spliced in is found once a slot opens; Argon2id costs under a floor or over a ceiling and lengths past
  their bounds are refused before anything is derived or allocated. Adding, changing and removing a slot rewrite only
  the header; `rekey` draws a new master key. Writes are whole (a temporary file renamed over the file), one at a time
  through a lock file, and answer `Changed` when another writer wrote since the file was read. The master key and the
  opened payload are wiped when dropped. The format is documented field by field and pinned by a known-answer test.
- `guacara-secrets-file` and its plugin library: a provider with the id `file` that keeps its items in a sealed file,
  as one Guatiao value in its wire encoding. It lists, looks at, reads, writes with revisions from one counter and
  removes; every call reads the file again, and a write that meets another writer's change reads again and retries,
  so two instances on one file lose no update. It starts locked and opens with a password, or by itself with a
  32-byte `key` (base64, usually a reference) until it is locked by hand. Its own actions are `set_up` (make the
  file, offered when `create` is set), `add_password`, `change_password` and `remove_password` (never the last).
  Settings: `path`, `create`, `locks_after_secs`, `key`.
- `guacara` feature `file` links the sealed-file provider in; `cli` turns it on.
- `guacara`'s cache keeps an offline copy in a sealed file (`cache.file = { path, key }`, feature `file`): while
  it is open every change to the entries is written to it, and opening it loads them, so they outlive the
  process. It opens by `Guacara::cache_unlock` with a password, or by the key `cache.file.key` names (also by
  itself on first use); `cache_state` says off, locked or open, `cache_lock` wipes memory and closes it, and
  `cache_clear` forgets every entry. A lease read never lands in it and an entry never answers past its end; an
  entry loaded from it answers when its provider is unreachable and `serve_when_unreachable` allows it, or
  while fresh with `serve_fresh_from_file`. `cache.file_allowed = false` refuses it. New error `Error::Cache`.
- `guacara cache state|unlock|lock|clear` on the command line; the password comes from standard input or a
  prompt that does not echo.
