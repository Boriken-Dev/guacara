# Guácara for the desktop

The secrets of every vault in one window: the vaults and their locks on the left, the items of the one chosen in
the middle, the item chosen on the right. It runs on Windows, macOS and Linux, on
[caney](https://github.com/Boriken-Dev/caney) (windows, shell, widgets) and
[guatiao](https://github.com/Boriken-Dev/guatiao) (the library's kind and the forms). The library itself is the Rust
workspace around this folder, built into one native file, `crates/guacara-native`.

## Build and run

Flutter at the revision caney names (`tool/flutter.lock` in caney), and Rust ([rustup](https://rustup.rs)): a run, a
build and a test build the native file from source, so the first takes minutes.

```
flutter run -d windows                      # or macos, linux
flutter build windows --release             # build\windows\<arch>\runner\Release\guacara.exe
```

The app opens the configuration the library always reads (`%APPDATA%\guacara.toml`,
`$XDG_CONFIG_HOME/guacara.toml`), or another named by `--config <file>` or `GUACARA_CONFIG`. A file to try it with,
whose vault unlocks with `demo`:

```toml
[instances.demo]
provider = "guacara_secrets_memory"

[instances.demo.settings]
password = "demo"

[[instances.demo.settings.items]]
id = "mail"
title = "Mail"
kind = "login"
hosts = ["mail.example.com"]
fields = [
  { name = "username", value = "ana", kind = "text", public = true },
  { name = "password", value = "correct horse battery staple" },
]
```

```
guacara.exe --config demo.toml
```

## What is where

- **Left:** the vaults, each with its provider and a lock mark; under an open one its folders as a tree, or the kinds
  of item where it has none; a search over titles and hosts; and a button that adds a vault: a file, Bitwarden
  or the system's store (and Memory, which keeps nothing, in a debug build or beside a memory vault), its settings drawn from the provider's schema, what few people change folded under
  Advanced. A setting that would hold a secret holds where it is kept instead, `secret:<vault>/<item>#<field>`, typed
  or chosen from the open vaults.
- **Middle:** the items, those directly in the folder chosen (or everything beneath it), or the unlock form in their
  place while the vault is locked (a password, the form a provider asks for next, a button that asks the system for
  its own window, or the password that creates a file vault not made yet).
- **Right:** the item: the folders it sits in, each a link; its hosts as links, its public fields, its secrets as dots
  with Reveal and Copy (a one-time code with the seconds it has left), its actions, Edit (its folder among the rest)
  and Remove.
- **Settings:** the theme, the shortcuts, and **Browser extension**: off until it is turned on, with the browsers that were
  paired and Remove for each. The extension and how to set it up are in
  [`clients/browser`](https://github.com/Boriken-Dev/guacara/tree/main/clients/browser). A browser that asks to be paired,
  or for a login of another site, opens a dialog here; with the window out of sight a system notice says so.
- **Keys:** Ctrl+K the commands, Ctrl+F the search, Ctrl+L locks the vault shown, Ctrl+N adds an item, Enter opens
  the item chosen.

## Generate and test

```
dart run tool/generate.dart                 # lib/src/core/*.g.dart from crates/guacara-app/describes
python tool/brand.py                        # every icon and image from the drawings in brand/ (--check: are they current)
flutter analyze
flutter test                                # widget tests over a library in memory
flutter test integration_test -d windows    # the real native file and a memory vault; opens a window
```

After a change to the kind or its models in `crates/guacara-app`, write its documents again
(`GUACARA_WRITE_DESCRIBES=1 cargo test -p guacara-app --test describes`) and then generate.

`tool/brand.py` needs `pip install resvg-py==0.6.0 pillow==13.0.0`, which the app does not. `--take <folder>` puts another
mark in place of this one: that folder's `mark.svg` and `small.svg`, and everything written from them.

A Linux build has `share/` beside the program: its `.desktop` file and icons, for a package to put under `/usr/share`.

## License

MPL-2.0.
