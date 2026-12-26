# guacara-app

[![Version](https://img.shields.io/badge/version-planned-lightgrey.svg)](https://github.com/Boriken-Dev/guacara/blob/main/CHANGELOG.md#unreleased)
[![Rust version](https://img.shields.io/badge/rust-1.89%2B-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/Cargo.toml)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE)

**What Guácara's desktop app asks of the library, as one Guatiao kind.** `AppProvider` opens a configuration file
with the library and serves the kind `guacara_app` over it: the instances and their locks, unlock and lock, the items
of an instance, one item with its public values, one value at a time, writing and removing items, actions, a password
generator, and adding, changing and removing instances in the configuration file.

## Features

- **Answers are data.** A locked instance, a refused password, a missing item and an unreachable server are an
  `Outcome` with words for a person; a slot fails only when its arguments are not what it takes.
- **One value at a time.** `list` and `look` never carry a secret; `read_field` reads the one field a reference names,
  answered in memory that is wiped.
- **Nobody is prompted.** Every call is made for the caller `guacara-app`, attended, and the library gets no `Asker`: a
  locked answer comes back as data, and the app draws its own unlock form and calls `unlock`.
- **What the app must not hold is held here.** A second unlock step's token, an action's token and a lease stay in the
  provider and are given with the next call.
- **Settings are saved with references only.** A sensitive setting must name where it is kept
  (`secret:<instance>/<item>#<field>`); one written as a value is refused, naming the setting. A form is given the
  settings with each secret replaced by a placeholder, and the placeholder is put back on save.

- **Browsers are let in by the person.** The link the browser extension uses
  ([`guacara-browser`](https://github.com/Boriken-Dev/guacara/tree/main/crates/guacara-browser)) is off until the app turns it
  on, and gives nothing from a vault that is not already unlocked.
- **Programs and machines are let in by the person.** The SSH agent and the listener for paired machines are off until the
  app turns them on, offer nothing until it is named, and put each use to the person unless they were told not to. Neither
  opens a vault.

## Usage

```rust
use guacara_app::{App, AppProvider, AppSettings, Listing};

let app = AppProvider::try_from(AppSettings { config: Some("guacara.toml".into()), ..AppSettings::default() })?;
for row in app.instances()?.instances {
    println!("{} ({}): {:?}", row.name, row.provider_name, row.state);
}
let items = app.list("vault", Listing::default())?;
# Ok::<(), guatiao::library::ProviderError>(())
```

The desktop app loads it from `guacara-native`, its one native file; `describes/` holds the kind's description and its
models' schemas, from which the app's Dart classes are generated.

## License

MPL-2.0.
