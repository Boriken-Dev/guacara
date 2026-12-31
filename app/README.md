# Guácara for the desktop

The secrets of every vault in one window: the vaults and their locks on the left, the items of the one chosen in
the middle, the item chosen on the right. It runs on Windows, macOS and Linux, on
[caney](https://github.com/Boriken-Dev/caney) (windows, shell, widgets) and
[guatiao](https://github.com/Boriken-Dev/guatiao) (the library's kind and the forms). The library itself is the Rust
workspace around this folder, built into one native file, `crates/guacara-native`.

## Build and run

Flutter 3.52.0-1.0.pre-447 (commit `e54f9a8d5d2a7dacf7c004bc4f424e17a2ba21b2` of
[Boriken-Dev/flutter](https://github.com/Boriken-Dev/flutter)), and Rust ([rustup](https://rustup.rs)): a run, a build
and a test build the native file from source, so the first takes minutes. They also build the `guacara` command, into
`bin/` beside the app (`command.cmake`; `macos/command.sh`, into `Contents/MacOS/bin/`). A release build for macOS is
for both processor types and needs both Rust targets: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.

```
flutter run -d windows                      # or macos, linux
flutter build windows --release             # build\windows\<arch>\runner\Release\guacara.exe
```

The app opens the configuration the library always reads (`%APPDATA%\guacara\guacara.cfg`,
`$XDG_CONFIG_HOME/guacara/guacara.cfg`), or another named by `--config <file>` or `GUACARA_CONFIG`. A file to try it with,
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
  of item where it has none; a search over titles, public user names and hosts; and a button that adds a vault of any type
  on offer (one that keeps nothing, for demonstrations, only in a debug build or beside such a vault), its settings drawn
  from the provider's schema, what few people change folded under Advanced. A vault that more than one way leads to, one kept here that
  another machine shares too, shows what it holds once, under the first that is open; the others say which that is. A setting that would hold a secret holds where it is kept instead, `secret:<vault>/<item>#<field>`, typed
  or chosen from the open vaults.
- **Middle:** the items, those directly in the folder chosen (or everything beneath it), or the unlock form in their
  place while the vault is locked (a password, the form a provider asks for next, a button that asks the system for
  its own window, or the password that creates a file vault not made yet).
- **Right:** the item: the folders it sits in, each a link; its hosts as links, its public fields, its secrets as dots
  with Reveal and Copy (a one-time code with the seconds it has left), its actions, Edit (its folder among the rest)
  and Remove. A copy is cleared from the clipboard after 30 seconds, and as a vault locks or you quit the app.
- **Settings, Network:** the ways to the network a vault can take, such as a proxy only some need. A vault's own settings choose one,
  under Network; without a choice it goes as this computer is set up.
- **Settings, Providers:** the types of vault on offer, and the provider libraries that add more. A library is added after
  a warning, since its code runs inside the app; its type can be chosen at once, with nothing written for it here.
- **Settings, General:** the look (Guácara's own or one of caney's), its mode (the system's, light or dark), when the vaults lock by themselves (as the screen locks, the computer sleeps, or after
  15 minutes without a touch, unless you choose otherwise), the shortcuts, and **Browser extension**: off until it is turned on, with the browsers that were
  paired and Remove for each, and Set up, which has your browsers start the `guacara` command beside the app. The extension and how to set it up are in
  [`clients/browser`](https://github.com/Boriken-Dev/guacara/tree/main/clients/browser). A browser that asks to be paired,
  for a login of another site, or to save a login, opens a dialog here and brings the window; where the system keeps that behind, a notice says so.
- **Settings, SSH keys:** off until it is turned on; then the app is an SSH agent while it is open, for the keys named
  there and no other. Each use is asked about unless that is turned off for the key.
- **Settings, Other machines:** off until it is turned on, which asks where to listen and says what that opens. A machine is
  paired by a PIN that one shows and the other is given (**Find it on this network** lists the ones that say they are there, which each
  does only once that is turned on), and with it you choose what it may do here: none, read, modify or
  full. Its page changes that, and under Advanced gives it single keys, secrets and places to write besides, keeps
  whole vaults or single items from it, and allows what no level includes: sessions, saying where an item is kept, a vault's own
  options, and leases. How many may connect, how far a request may come and the certificate are under Limits and certificate. You are asked at each use unless you turn that off. A vault that is another machine's is
  left out of all of it unless its own form says that others may reach it through this computer, and its keys unless the form says that too.
- **Settings, Scripts:** off until it is turned on; then scripts and agents ask over HTTP at the address you choose, this
  computer's own at first, each with a key you make there and see once. A key has a page like a machine's, and one more switch, off:
  to let an agent run the programs you allow under Agents. On an address other computers reach it says that HTTP is not encrypted.
- **Settings, Agents:** what an agent may do through `guacara mcp`, all off at first, and the command to register.
- **The tray:** closing the window does not end the app: it goes on beside its icon in the tray (the menu bar on macOS), and
  answers browsers, programs and machines. A click opens the window; the menu has Open, Quick search, Lock all, Settings and Quit. The
  icon is a cave with a keyhole while everything is locked, a cave alone while a vault is open, and has a dot while a question
  waits. Quit is in the settings and among the commands too. Where the desktop has no tray (GNOME without its extension), closing
  minimises the window. One app runs for each configuration: starting it again opens the window of the first. **Start Guácara when
  I sign in**, off at first, is in the settings: it then starts with no window, beside its icon, and unlocks no vault.
- **Quick search:** a small window over the others, from the tray's menu, by a key that works in every program or by starting
  the app with `--search`. Type a title, a user name or a host of an open vault: Enter copies the password and closes it, Shift+Enter
  the user name, Alt+Enter the one-time code, Ctrl+Enter opens the item. Escape, or a click elsewhere, closes it. The key is
  none until you give it one in Settings, Shortcuts, since such a key is taken from every other program; there you are told when the
  system refuses it.
- **A question** (a page that is not the login's, a program that signs in, a machine that asks) is a dialog; Enter refuses.
  Requests that come together wait behind one another, and those of one machine or program can be refused together.
- **Keys:** Ctrl+K the commands, Ctrl+F the search, Ctrl+L locks the vault shown, Ctrl+N adds an item, Enter opens
  the item chosen.

## Generate and test

```
dart run tool/generate.dart                 # lib/src/core/*.g.dart from crates/guacara-app/describes
python tool/brand.py                        # every icon and image from the drawings in brand/ (--check: are they current)
flutter analyze
flutter test                                # widget tests over a library in memory
flutter test integration_test/app_test.dart -d windows       # the real native file and a memory vault; opens a window
flutter test integration_test/sharing_test.dart -d windows   # signs through the app and pairs a second library; needs ssh-keygen
```

After a change to the kind or its models in `crates/guacara-app`, write its documents again
(`GUACARA_WRITE_DESCRIBES=1 cargo test -p guacara-app --test describes`) and then generate.

`tool/brand.py` needs `pip install resvg-py==0.6.0 pillow==13.0.0`, which the app does not. `--take <folder>` puts another
mark in place of this one: that folder's `mark.svg` and `small.svg`, and everything written from them.

A Linux build has `share/` beside the program: its `.desktop` file and icons, for a package to put under `/usr/share`.

## License

MPL-2.0.
