# `guacara-cli` — API header

Header-file-style reference for the `guacara-cli` crate: the program `guacara` and the library `guacara_cli` behind it.
It ships inside the package and is self-contained. Development documentation lives with the source at
<https://github.com/Boriken-Dev/guacara>.

| Feature | Adds | Default |
| --- | --- | --- |
| `memory` | the memory provider among those built in | off |

MSRV 1.89, edition 2024. The program is `guacara` (`src/bin/guacara.rs`, which only parses and installs the log
subscriber); each subcommand is a module. It offers the providers of `guacara-providers` (`file`, `system`, `bitwarden`,
`remote`, `temporary`) and those of the libraries the configuration names, and treats none apart. The crate forbids `unsafe`.

## The library behind the program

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
`ssh-agent [--endpoint PATH] [--from PEER]`, `serve [--listen ADDRESS] [--announce] [--http ADDR:PORT]`, `peers list`, `peers near [--wait s]`,
`peers pair <name> [[--listen ADDRESS] [--announce] | --to ADDRESS [--certificate HASH] [--address ADDRESS]]`, `peers remove <name>`, `clients list`, `clients add <name> [--access LEVEL] [--unasked] [--runs-programs]`, `clients remove <name>`,
`native install [--browser B]... [--extension ID]... [--profile DIR]`, `native uninstall [--browser B]... [--profile DIR]`, `native status [--browser B]... [--profile DIR]`, `native-host`,
`cache state`, `cache unlock [--key]`, `cache lock`, `cache clear [--key]`.

- A secret (`set`, `unlock`, `cache unlock`, an `--input key=-`) is read from standard input when it is not a terminal (one
  trailing newline dropped), else from a prompt that does not echo; never from an argument. The prompt asks twice for a password
  that is made there: `cache unlock` where the file is not there yet, and a field of an instance's action with `format: new-password`.
- `get` prints state, field names, kinds and revision; with `--show` the value alone and one newline on standard
  output (with `--format json` it is in the document). `clients add` prints the key it made, once. Nothing else prints a value. `act` never prints a lease or a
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
  `guacara_cli::native_host()` runs it. It owns standard input and output, so the caller may hold no lock on either.
- `cache` prints the cache file's state word (`off`, `locked`, `open`). Each run is its own process: `cache
  unlock` checks the password (or with `--key` the key) and makes the file when it is not there, and the next run
  finds it locked; `cache lock` wipes only that run's memory; `cache clear` opens it first. A run that reads
  secrets uses the file only when `cache.file.key` opens it, or with `cache.file.ask`, the password typed at the terminal.
- A command with a person at the terminal has what is locked read through the desktop app where `serve.programs_in_app` is on
  and the person allowed `guacara`, before it asks for a password. Its key for that is `program.pem` beside the
  configuration file. `serve`, `ssh-agent` and `mcp` never do.
- `ssh-agent` serves the keys `ssh_agent.keys` names until it is interrupted, and prints one line first,
  `SSH_AUTH_SOCK=<endpoint>` (`endpoint` in the JSON document). A key in `ssh_agent.confirm` is asked about on the
  terminal: `y` or `yes` and Enter, one question at a time, keys pressed before it was shown thrown away, and refused by
  itself two minutes after it was asked, its wait for its turn included.
- `ssh-agent --from <peer>` offers the keys the machine at `peers.<peer>.address` grants this one, and none of its own.
- `serve` prints `listening <address>` and `id <this machine's id>`, then serves until it is interrupted. `[peers]` is read
  from the file again for every request; one that cannot be read grants nothing. Instances are those of the start.
- `peers pair <name>` prints `listening`, `pin` and how long it stands, and waits; a wrong PIN spends it, and the three
  lines come again with another, three in all, with a word on standard error; `--to` reads the PIN from standard input
  or a prompt. Both write `[peers.<name>]` with `id` (and `address`, from `--address`, else `--to`) in the
  configuration file, whose other lines stay, and grant what `--access none|read|modify|full` says of the other machine: `none`
  unless given. `peers remove` takes the table out. A `.json` file is written whole.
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

Precedence is the flag, then the variable, then the file, then the default.
