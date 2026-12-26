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
- **Tools for agents.** `guacara mcp` serves list, look, add, update, use and (only where the settings allow it) read over the
  Model Context Protocol; `agents` in the settings says what an agent may write, run and read, and it is nothing until
  it says so.
- **Use without reading.** `inject` runs a program with secrets in its environment, on its input or in a file, and
  masks them in its output; `guacara run` is that on the command line.
- **An SSH agent.** `guacara ssh-agent` lets `ssh`, `git` and `ssh-add -l` use the SSH keys the instances hold: a key is
  read for one signature inside this process and is never handed out, and only the keys the settings name are offered.
- **Between two machines.** `guacara serve` lets a paired machine sign with the keys and read the secrets its settings
  grant, which is nothing until they are named, and asks a person at every signature and every read unless told not
  to.
- **The `guacara` command**, behind the feature `cli`.

## Installation

```bash
cargo add guacara --git https://github.com/Boriken-Dev/guacara
```

| Feature | Adds | Needed for | Default |
| --- | --- | --- | --- |
| `memory` | the memory provider, linked in as `guacara_secrets_memory` | tests, and a host's own tests | off |
| `system` | the provider over the system's own store (Credential Manager, Keychain, Secret Service), linked in as `system` | a host that keeps secrets in the system's store | off |
| `file` | the provider that keeps items in a sealed file opened by a password or a key, linked in as `file`; and the cache's offline copy in a sealed file (`cache.file`) | a host that keeps secrets in an encrypted file, or cache entries across restarts | off |
| `bitwarden` | the provider over a Bitwarden or Vaultwarden vault through the server's API, linked in as `bitwarden`; implies `http` | a host that reads secrets from a vault | off |
| `http` | `ProcessHost::fetch`: HTTP exchanges for providers, through the system's proxy and certificate verifier (`ureq` with `coqui-syshttp`) | a host whose providers talk to servers | off |
| `config-file` | `Settings::from_file`, `from_slice`, `default_path` (TOML and JSON, through anycfg) | reading a configuration file | off |
| `sign` | `Guacara::sign` with the SSH key an item holds, and `Guacara::public_keys` | a host that signs | off |
| `ssh-agent` | `guacara::ssh_agent`: the SSH agent protocol over those keys; implies `sign` | a host that serves an SSH agent | off |
| `peers` | `guacara::peers`: that agent and reads of secrets for paired machines; implies `ssh-agent` | a host that serves other machines | off |
| `remote` | the provider over another machine's Guácara, linked in as `remote` | a host that reads another machine's secrets | off |
| `cli` | the `guacara` binary and `guacara::cli` (clap, a no-echo prompt, a log subscriber); implies `config-file`, `http`, `peers`, `remote`, `system`, `bitwarden` and `file` | the command line | off |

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
guacara places vault --deep                        # its folders as a tree
guacara list vault --under Work --deep             # the items in Work and every folder beneath it
guacara look secret:vault/github
guacara get secret:vault/github#password          # state, field names, revision: never the value
guacara get --show secret:vault/github#password    # the value, alone on standard output
echo "$VALUE" | guacara set secret:vault/github#password
guacara set secret:vault/github --place Work/Code  # where it sits; --no-place puts it back at the top
guacara remove --yes secret:vault/github           # --dry-run says what would go
guacara act secret:vault/github check_out
echo "$PASSWORD" | guacara unlock vault
guacara lock vault
guacara cache state                                # the cache file: off, locked or open
echo "$PASSWORD" | guacara cache unlock            # opens it for this run, making it when it is not there
guacara cache clear --key                          # opened by cache.file.key, then emptied
guacara copy secret:vault/a#password secret:vault/b#password
guacara run --env TOKEN=secret:vault/github#password -- ./deploy.sh   # use a secret without reading it
```

Global flags: `--config <path>` (or `GUACARA_CONFIG`), `--format text|json`, `--who <name>`, `--no-prompt`. A secret
is read from standard input when it is not a terminal, else from a prompt that does not echo; it is never an
argument. `--format json` never holds a value unless `get --show` is given. Diagnostics are on standard error;
`GUACARA_LOG` is their filter (default `warn`, and one line for each request that is served).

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
- **A program that is given a secret has it.** It can send it anywhere, and masking does nothing against that: masking
  only guards against a value printed by accident. Whoever chooses the program and its arguments, an agent included, can
  make it send the secret away.
- What else it cannot promise: a program can print its secret in another form (base64, hex, split over lines, a hash) and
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

### An SSH agent: `guacara ssh-agent`

An item of kind `key` whose field `private_key` is an OpenSSH private key (Ed25519, ECDSA P-256, P-384 or P-521, RSA)
without a passphrase can sign. Keep one, name it in the settings, and serve it:

```bash
guacara set secret:vault/github --kind key --from-file private_key=./id_ed25519 --public public_key="$(cat id_ed25519.pub)"
guacara ssh-agent            # prints SSH_AUTH_SOCK=..., and serves until it is interrupted
```

```toml
[ssh_agent]
keys = ["vault/github", "lab"]      # one item, or every key of an instance; empty: none is offered
confirm = ["vault/github"]          # asked about on this terminal at every signature; with nobody to ask, refused
# endpoint = "/run/user/1000/keys/agent.sock"    # a socket's path, or \\.\pipe\NAME on Windows
```

The desktop app runs the same agent, over the same settings, while `in_app = true` stands under `[ssh_agent]`; its
settings page writes it.

Give the printed `SSH_AUTH_SOCK` to `ssh`, `git` or `ssh-add -l` in their environment, or name it in `ssh_config` as
`IdentityAgent`. By default it is `$XDG_RUNTIME_DIR/guacara-ssh-agent.sock`, or on Windows
`\\.\pipe\guacara-ssh-agent-<SID>` with your own SID, since all users of a machine share those names; the OpenSSH that
comes with Windows opens it. The name stays the same from one run to the next.

- It lists keys and signs. Adding, removing and locking keys and every extension are refused, and so is an RSA
  signature with SHA-1. `public_key` is optional: without it the public half is worked out from the private key once.
- Only this user can connect. **Any program of this user can**, and can then sign with a key that is not in `confirm`
  for as long as the agent runs. It cannot take the key.
- On Windows, another user of the machine can take the pipe's name while the agent is not running. The agent then says so
  and does not start; a program that still has the name in `SSH_AUTH_SOCK` talks to that user, who gets no key.
- `keys` and `confirm` name an item by its id as it is stored, letter for letter: `guacara list` shows it. An entry of
  `keys` in another spelling offers nothing. An entry of `confirm` that is no stored id makes every key of its instance
  ask, and one whose instance is locked or does not answer makes every key ask, so it asks too often and never too
  seldom.
- A question is answered by what is typed after it is shown, `y` or `yes` and Enter. One nobody answers is refused two
  minutes after it was asked.
- Each request leaves one line on standard error: which process, which key and how it ended.

### Between two machines

One machine holds the keys and secrets (`desk`), another asks for them (`laptop`). Pair them once:

```bash
desk$   guacara peers pair laptop --listen 0.0.0.0:7722        # shows a PIN and waits
laptop$ guacara peers pair desk --to desk.example.org:7722     # asks for the PIN
```

A PIN is good for one guess. A wrong one brings another PIN on `desk`, with a word that it came, and the third wrong one
ends the pairing and says so: if it was not you, someone else reaches that address.

Each writes the other's id to its configuration file, as `[peers.<name>]`, and **grants nothing**. On `desk`, say what
`laptop` may use and serve it:

```toml
[serve]
listen = "0.0.0.0:7722"              # no default; `--listen` says it too

[peers.laptop]
id = "sha256:..."                    # written by pairing
keys = ["vault/github"]              # SSH keys it may sign with: an instance, or one item by its id
secrets = ["vault/npm", "lab"]       # secrets it may read
confirm = true                       # the default: asked on desk's terminal at every signature and every read of a value
```

```bash
desk$   guacara serve
laptop$ guacara ssh-agent --from desk                          # SSH_AUTH_SOCK=...: desk's keys, used from here
```

With `confirm`, a use is refused when nobody is at `desk`'s terminal, when the question is not answered within two
minutes, and while another question for the same machine waits. Looking at a granted item and listing what is granted
(titles, field names, never a value) ask nobody: of a locked instance they say that it is locked. Reading a value of a
locked instance, or using the keys in it, asks on `desk`'s terminal for its password. `keys` and `secrets` name an item
by its stored id, letter for letter.

To read secrets, `laptop` names `desk` as an instance of the provider
[`remote`](https://github.com/Boriken-Dev/guacara/tree/main/providers/secrets/remote), and reads
`secret:desk/vault%2Fnpm#token`. `guacara peers list` shows what each machine may use, and `guacara peers remove laptop`
ends it.

What is protected, and what is not:

- **A machine that read a secret has it.** `confirm` decides when a value is given, not what happens to it after, and
  taking the grant away does not take the value back: change the secret. A value says when to stop keeping it (at most
  300 seconds, none when it was confirmed), which a machine that means harm can ignore.
- **Signing never gives the key away.** The key stays on `desk`. Without `confirm`, though, `laptop`, and any program of
  its user while `ssh-agent --from` runs, can sign whatever it likes for as long as the grant stands. With `confirm` the
  question names the key and the machine; it cannot say what the signature is for.
- A grant in `secrets` opens every field of the item, an SSH private key's too. To let a machine use a key without having
  it, name the item in `keys` and in no `secrets`.
- Who asks is the key its connection proved, checked at every request against the file as it is then: a change to
  `[peers]` counts at once, and a file that cannot be read grants nothing. The key is `guacara/identity.pem` in the
  configuration directory (`serve.identity`): whoever copies it from `laptop` is `laptop` to `desk`.
- What `desk` itself reads from a third machine is never served onwards, and neither is an item of kind `session`.
- The connection is encrypted and both ends are proven, on any network. A stranger can see that something listens and is
  given nothing. Connections that have proved no key have places of their own, 16 in all and 4 for one address, for at
  most five seconds. Whoever keeps opening them never takes the place of a machine already connected, but can keep one
  from connecting for as long as it goes on: from the address that machine comes from (behind one router, say), or from
  many addresses at once.
- Each request leaves a line on `desk`'s standard error: the machine, the item and how it ended, never a value.

### For agents: `guacara mcp`

`guacara mcp` serves the tools of an agent host over the Model Context Protocol on standard input and output. Register
it with the host as a subprocess; the generic form is:

```json
{ "mcpServers": { "guacara": { "command": "guacara", "args": ["mcp"] } } }
```

(add `"--config", "<path>"` to `args` when the configuration is not in the default place). The tools are
`list_instances`, `state`, `list_items`, `list_places` and `look_item`, which never give a value; `add_item` and `update_item`, whose
fields come from references to other secrets, generated values or public text; `use_secret`, which runs a program with
secrets in its environment, on its input or in a file, as `guacara run` does, and answers its exit status and its
masked output; and `read_secret`, which gives a value only where the host allows it. Every call is made as the caller
`mcp`, on behalf of the client the host named, unattended, with the call's `purpose`: the server never prompts, so a
locked instance answers `locked` and says a person has to unlock it. Every answer is a JSON document with an `outcome`
word, and a refusal says which setting would allow it.

What an agent may do is the `agents` section of the configuration. Without it an agent can look: it sees the instances,
the items' titles, kinds, hosts and field names, and no value. It reads, writes and runs nothing until the section says
so:

```toml
[agents]
accept_values = false      # a plain secret value in an add_item/update_item call (it would already be in the agent's context)
run = "never"              # use_secret may run: "never", "allowlist" (the programs below) or "any"
programs = ["backup-lab"]  # with run = "allowlist": each program exactly as the agent will name it
variables = ["BACKUP_PASSWORD"]    # with run = "allowlist": the variables an agent may set for them; empty: none
write = ["lab"]            # add_item in these instances, update_item of these instances or items; empty: none
hosts = false              # an agent may say which sites an item's login is filled in on
reveal = ["scratch"]       # read_secret may give a value of these instances or items; empty: none
```

- `accept_values` allows `{"name": "password", "value": "..."}` in a field; with it off, a field is `{"reference":
  "secret:..."}`, `{"generate": {"length": 24}}` or `{"public": "..."}`.
- `run` and `programs` decide which programs `use_secret` may start. The agent names a program as the entry does, and what
  starts is the file this server finds for the entry: a bare name in the absolute folders of its own `PATH`, never in
  the current directory (on Windows a `.bat` or `.cmd` is written with its extension), or an absolute path. The agent
  sets only the variables in `variables`, so it cannot change what the program loads.
- **Allowing a program allows everything its arguments, its configuration and the files of the current directory can make
  it do.** A shell, an interpreter, or a program that starts others or connects where it is told is as good as
  `run = "any"`. An agent that may run a program with a secret can make that program send the secret away. Masking only
  guards against accidents. The safest entry is a script of your own that does one thing and takes no arguments.
- `write` says where an agent may add or change items, moving one to another place included. An item's `hosts` decide
  which sites the browser extension offers its login on, so setting them takes `hosts = true` too. While `reveal` is
  empty, an agent may copy any secret of an open instance to where it may write: do not let it write where a paired
  machine reads without being asked about.
- `reveal` says which values `read_secret` gives: an entry is an instance (`lab`) or one item of it (`vault/github`).
  Otherwise it is refused and the answer points to `use_secret`. While `reveal` names anything, an agent copies only
  what it may read, so no copy brings another value there. What was put into an instance before you name it is readable
  with the rest of it.
- In `write` and `reveal`, an item is named by its stored id, letter for letter.

### For a browser: `guacara native`

The browser extension reaches the desktop app through this command, which the browser starts itself. Say once where
it is:

```bash
guacara native install                     # Chrome, Chromium, Edge and Firefox of this user
guacara native install --browser edge      # only that one; can be repeated
guacara native install --extension <id>    # also an id a store gave the extension
guacara native status                      # which browsers know it, and whether the program is still there
guacara native uninstall
```

It writes one manifest for each browser and, on Windows, a key of the current user that names it; nothing outside this
user's own places. The manifest names the program that ran `install`, so run it again after moving that. What the
browser starts (`guacara native-host`) opens no vault: it relays to the app, which decides
([`guacara-browser`](https://github.com/Boriken-Dev/guacara/tree/main/crates/guacara-browser)).

## API overview

| Item | Purpose |
| --- | --- |
| `Guacara`, `Builder` | the instances and every operation; `Guacara::builder()` |
| `Settings`, `InstanceSettings`, `CacheSettings`, `CacheFileSettings` | what it is built from, described by Guatiao |
| `CacheState` | where the cache's offline copy stands: `cache_state`, `cache_unlock`, `cache_lock`, `cache_clear` |
| `Asker`, `Ask`, `Asked` | the host's callback for a person |
| `ProcessHost` | the default host: runs programs with `std::process`, a time or output limit ending the whole process tree; with `http`, makes HTTP exchanges through the system's proxy and certificate verifier |
| `Report`, `ProviderEntry`, `InstanceInfo` | what loaded, what is offered, what is configured |
| `Error`, `field_of` | the library's errors, and the field a reference names in an answer |
| `ssh_agent` | the SSH agent (feature `ssh-agent`) |
| `PeerSettings`, `ServeSettings`, `peers` | paired machines and what each may use (feature `peers` to serve them) |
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
