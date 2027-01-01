# guacara: contributor orientation

For an agent or a person changing this repository. Each crate's own `AGENTS.md` is its API header; this file says how
the repository fits together and how to work in it.

| Header | Covers |
| --- | --- |
| `crates/guacara-api/AGENTS.md` | the kinds, the models, `Reference`, `Answer`, the `testing` suite |
| `crates/guacara/AGENTS.md` | the library: settings, instances, the resolver, unlocking, the cache |
| `crates/guacara-providers/AGENTS.md` | the list of the providers built in |
| `crates/guacara-cli/AGENTS.md` | the `guacara` command: its subcommands, exit statuses and variables |
| `crates/guacara-browser/AGENTS.md` | the link a browser's extension asks for a login, or to save one, over: pairing, the site rule, the relay, its registration |
| `crates/guacara-sealed/AGENTS.md` | the sealed file: one master key under password and key slots, its layout |
| `providers/secrets/memory/AGENTS.md` | the memory provider and its settings |
| `providers/secrets/memory/plugin/AGENTS.md` | the memory provider's plugin library |
| `providers/secrets/system/AGENTS.md` | the system provider (Credential Manager, Keychain, Secret Service) and its settings |
| `providers/secrets/system/plugin/AGENTS.md` | the system provider's plugin library |
| `providers/secrets/bitwarden/AGENTS.md` | the Bitwarden provider (the server's API, through the host's `fetch`) and its settings |
| `providers/secrets/bitwarden/plugin/AGENTS.md` | the Bitwarden provider's plugin library |
| `providers/secrets/file/AGENTS.md` | the provider that keeps items in a sealed file, the one that keeps them in memory, their settings and actions |
| `providers/secrets/file/plugin/AGENTS.md` | the sealed-file provider's plugin library |
| `providers/secrets/remote/AGENTS.md` | the provider over another machine's Guácara and its settings |
| `providers/secrets/remote/plugin/AGENTS.md` | the remote provider's plugin library |
| `crates/guacara-link/AGENTS.md` | the paired link: identities, pairing, `ssh-agent/1` and `guacara-secrets/1` |
| `crates/guacara-app/AGENTS.md` | the kind `guacara_app` the desktop app calls, its models and `AppProvider` |
| `crates/guacara-native/AGENTS.md` | the desktop app's native file |
| `clients/browser/AGENTS.md` | the browser extension: its parts and the rules for secrets there |
| `app/AGENTS.md` | the desktop app: its layout, the library's isolate, the rules for secrets in Dart |

## Layout

| Path | What |
| --- | --- |
| `crates/guacara-api/` | the kinds and models a host and every provider compile against; re-exports `guatiao` |
| `crates/guacara-api/include/guacara.kinds.json` | the kinds' description, generated |
| `crates/guacara-api/include/guacara.schemas.json` | each model's schema by name, generated, for script SDKs |
| `crates/guacara/` | the library a host links; it depends on no provider |
| `crates/guacara-providers/` | the only list of the providers built into the command and the app, one feature each |
| `crates/guacara-cli/` | the `guacara` command: one module per subcommand; `src/bin/guacara.rs` only parses |
| `crates/guacara-browser/` | the browser link: the app's service, the relay behind `guacara native-host`; it depends on `guacara` only with its feature `library` |
| `crates/guacara-web/` | the engine of the browser extension's own vaults, for `wasm32-unknown-unknown`; built by `clients/browser/tools/build.mjs` |
| `crates/guacara-sealed/` | the sealed file, with no dependency on the rest of the workspace so it can move unchanged |
| `crates/guacara-link/` | the link between two machines; it carries requests and decides nothing: grants are `crates/guacara/src/peers.rs` |
| `providers/secrets/<name>/` | one provider: an ordinary library, tested without a host |
| `providers/secrets/<name>/plugin/` | that provider as a `cdylib`: one `providers!` line and nothing else |
| `crates/guacara-app/` | the kind the desktop app calls, over the library; `describes/` is what the app's Dart is generated from |
| `crates/guacara-native/` | the desktop app's native file: the app's kind and guatiao's C surfaces |
| `clients/browser/` | the browser extension (Manifest V3, plain JavaScript, no dependency) |
| `app/` | the desktop app (Flutter on caney); its build output stays in `app/build/`, ignored |

## Commands

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo build -p guacara --locked   # the default build: no provider, anycfg or HTTP client
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked
GUACARA_WRITE_KINDS=1 cargo test -p guacara-api --test contract   # regenerate the kinds' and the models' descriptions
GUACARA_WRITE_DESCRIBES=1 cargo test -p guacara-app --test describes   # the app kind's documents; then, in app/: dart run tool/generate.dart
```

The app's own commands (Flutter at caney's revision) are in `app/README.md`, the extension's (Node) in
`clients/browser/README.md`.

## Rules

- No provider is named outside its own folder and `guacara-providers`: not its id, a setting or a word of its own, in Rust,
  Dart or JavaScript (`crates/guacara-providers/tests/names.rs`). A provider loaded from a file must work everywhere with
  nothing written for it (`crates/guacara-app/tests/stranger.rs`); what a host must know, the provider says, in
  `ProviderInfo` or with `SettingUse` on a setting.
- Providers name Guatiao only through `guacara_api::guatiao`, and pass `crate = ::guacara_api::guatiao` to its
  derives and attributes.
- Each kind is one generation until a release (no `#[guatiao(since = N)]`): a new slot is appended with a default body, a
  model grows by fields that default. `tests/contract.rs` pins each kind's hash, each model's required keys and the two
  committed descriptions; a change to them is in the same commit.
- Every answer that is not a fault is an `Outcome`. A `ProviderError` is for a fault; its message names a field or a
  setting and never holds a value. No model prints a value, and no argument of a program is a secret.
- The library keeps no process-global state, installs no logger, and neither prints nor exits. `unsafe` is
  forbidden. `guacara-api` is `no_std` with `alloc`.
- `guacara` keeps no process-global state, installs no logger, prints nothing and never prompts: a person is asked only
  through the host's `Asker`, for an attended caller. Only `guacara-cli` prints and only its `src/bin/guacara.rs`
  installs a log subscriber. A default build pulls no optional dependency.
- A secret is a `Secret` or a wiped allocation, and appears in no error, log line, `Debug` or argument; a test of a
  command asserts the marker secret never reaches standard error.
- The plugin crate is a `cdylib` and nothing else; nothing depends on it except a provider's own tests, as a
  dev-dependency never named in code.
- Every provider passes `guacara_api::testing::suite::run_all`.
- A provider over a person's own store never opens it in a test: it refuses in its own test process and whenever
  `GUACARA_NO_REAL_STORE=1` is set, and its test of the real store is ignored unless `GUACARA_TEST_REAL_STORE=1`.
- What serves others (`ssh_agent`, `peers`) offers nothing by default, decides every request from who is proven to ask, and
  records it under the target `guacara::served` without a value. SSH keys, PINs and identities are made by the tests;
  a test sets `SSH_AUTH_SOCK` on its own children only.
- No test writes the user's registry or a browser's own folder, or opens the user's own door: the registration is given a
  folder or a stand-in registry, the link a pipe or socket of the test's own.
- A test listens on `127.0.0.1` or `[::1]` alone: on Windows a program that listens wider has the firewall ask the person at the
  screen, for each new build of it. One that must listen wider is skipped there, with the reason.
- Every text file is LF. No binary is committed: tests make their fixtures.

## CI and release

`.github/workflows/test.yml` runs by hand (`workflow_dispatch`, with a `ref`) or on a pushed `ci-*` tag: format,
clippy with warnings as errors, tests and strict docs on Linux, Windows and macOS, on the newest stable compiler and
on the minimum one (1.89); and the browser extension's lint and tests, the whole way through the relay among them, on
Linux. Nothing is published; `publish = false` stays until a release is chosen.
