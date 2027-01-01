# Guácara for the browser

Fills and saves logins from vaults it opens itself, on a Bitwarden server, in Guácara on another machine or in an encrypted file
the browser keeps, and from the [Guácara](https://github.com/Boriken-Dev/guacara) app when it runs on the same computer. Neither needs the other. For Chrome,
Edge and Chromium 137 and later, and Firefox 153 and later.

## What it does

- Click its button, or press Ctrl+Shift+L (Command+Shift+L on a Mac): it lists the logins saved for the site in front, and
  **Fill** puts one in the page. It never fills by itself and never submits a form.
- A vault of its own is opened by the same library and provider as the app's, built for the browser. Its settings are kept in
  the browser; its password is typed each time and kept nowhere. It locks when it is not used for 15 minutes (the settings
  change that), when you lock it, and when the browser ends.
- A login saved for another host, or an `http` page, is filled only after a yes: in the popup for a vault of its own, in the
  app's own window for the app's.
- It fills only the page itself or a frame of the same origin, and only fields that can be seen. A form that asks for a
  new password is left alone.
- **Save this login**, shown when the page has a password typed into it. The popup, or the app in its own window, asks: the site, the
  user name, and which vault, or whether to put the new password in the login of that site and user name. Nothing is
  offered or read until you click, and the password is read only when you press the button. With no hint from the
  page, the last password typed is the one saved.
- **Copy user name**, and **One-time code** for a login that has one: shown and copied. When it runs out it leaves the
  popup; the clipboard keeps it until something else is copied.

## Set it up

To load it from this folder, first build the part that opens vaults: Rust with the target `wasm32-unknown-unknown`, the
`wasm-bindgen` command 0.2.130, and `node tools/build.mjs engine`. Then open `chrome://extensions` (`edge://extensions`), turn on
**Developer mode**, choose **Load unpacked** and this folder.

A vault of its own: in the extension's settings choose **Add a vault**, then unlock it from the popup. The browser asks once
whether the extension may reach that server.

A vault that is nowhere else: choose **Add a vault**, the kind **File**, and the password that opens it. It is an encrypted file in this
browser's own storage: removing the extension, or clearing its data, deletes it, so use **Save a copy** in the settings now and then. The
copy is a vault file like the app's: Guácara on a computer opens it, and **Add a vault** takes it, or a file of the app's, back in. The two do not
follow each other's changes.

The vaults of another machine: have Guácara there listen at an address that begins with `ws://` or `wss://`
(`serve.listen = "ws://0.0.0.0:7722"`), and add a machine there, which shows a PIN. Here choose **Add a vault**, the kind **Another
Guácara**, that address, and type the PIN. What this browser may do is chosen there, as for any paired machine. A machine lets
this extension in by itself in Chrome and Edge; in Firefox, and for a copy with another id, its `serve.browser_origins` names the address
the form shows.

The app on this computer as well:

1. In the app, under **Settings, General, Browser extension**, turn on **Fill and save logins in a browser** and choose **Set up**: it
   tells your browsers where the `guacara` command beside the app is. The app must stay where it was; after moving it,
   choose **Set up** again. The macOS app does not bring the command yet: build it and run it once, and leave it there:

   ```bash
   cargo build --release -p guacara-cli
   target/release/guacara native install     # --browser chrome, edge, chromium or firefox for only one
   ```

2. Open the extension's settings: each Guácara that runs on this computer is listed there. Choose **Pair**, and accept in the app if both
   show the same six digits. The popup says so too when one runs that the browser is not paired with.

To undo it: in the app's settings remove the browser and choose **Undo**, and remove the extension. `guacara native
uninstall` does what **Undo** does.

Firefox: `node tools/build.mjs firefox`, then `about:debugging`, **This Firefox**, **Load Temporary Add-on**, and
`build/firefox/manifest.json`. A browser from a snap or a Flatpak may not be allowed to start programs of the computer.

## What it asks the browser for

| Permission | Why |
| --- | --- |
| `nativeMessaging` | to start `guacara native-host`, the way to the app |
| `activeTab` | the address and the page of the tab in front, only after your click or shortcut there |
| `scripting` | to look for the fields in that tab, fill them, and read them when you press **Save this login** |
| `storage` | the settings of its own vaults, an id it gives their servers, its own keys and each paired app's public id and name; no password, and no login but in an encrypted vault file; what a server gives to remember a two-step sign-in, which opens nothing without the master password |
| `unlimitedStorage` | so that the browser does not clear away a vault it keeps itself when the disk is short |
| `offscreen` | Chrome only: a page nobody sees, where the open vaults are while the extension's worker sleeps |
| a server's address | asked for when a vault is first unlocked, for that server alone |

It asks for no site: it cannot read a page you did not click it on.

## What it cannot stop

- The browser tells the extension, and so the app, which site is in front. A compromised browser can lie about it and
  is given the login saved for the site it names.
- A program that runs as you can read the browser's profile, with the key this extension proves itself by, and the browser's
  memory, with a vault that is open.
- A web page cannot see where a server sends a request on to, so a vault's server that redirects is not followed: type the
  address it redirects to.
- `wss://` works with a certificate the browser trusts; it cannot be told the hash of another one. Over `ws://` what the two say is sealed
  with the keys of the pairing, and somebody on the way sees only that they talk.
- Once a field is filled, the page's own scripts can read it.
- What you save is what the page's fields hold then, which its scripts can change.
- A page can hide a field in ways that are not looked for, such as text of the background's colour. Fields that are
  invisible, tiny, off the screen or covered by something else are not filled.

## Work on it

Plain JavaScript modules with no dependency; the vaults' engine is `crates/guacara-web`. Node 22 or later for the tools, 26 for
`test/engine.test.mjs` and `test/far.test.mjs`. The link to another machine is `cabuya`'s and `coqui-peer-noise`'s own JavaScript, copied
from the revisions the workspace is built with.

```bash
node tools/lint.mjs                 # syntax, forbidden calls, the manifest
node --test "test/*.test.mjs"       # an installed Chrome, Chromium or Edge, headless, with a profile of its own
node tools/build.mjs engine         # the vaults' engine, into engine/
node tools/build.mjs                # that, build/chrome and build/firefox
```

`icons/` is written by [`app/tool/brand.py`](https://github.com/Boriken-Dev/guacara/blob/main/app/tool/brand.py)
from the drawings in `app/brand/`.

`test/whole.test.mjs` goes the whole way, from the extension through the relay to the app's library; its first lines say
how to build what it needs. On Windows a browser finds the relay through the user's own registry only, which no test
writes: run `guacara native install` first, then the test with `GUACARA_REGISTERED=1`.

`test/far.test.mjs` and a part of `test/vault.test.mjs` use the `guacara` command as the other machine, built with its feature `memory`:
`GUACARA_BUILT=../../target/debug`.

`test/firefox.test.mjs` uses the same Rust binaries on Linux or macOS. It needs a Firefox with WebDriver BiDi
extension installation and starts it with a temporary home and profile. To run it from this directory:

```bash
GUACARA_FIREFOX=/path/to/firefox GUACARA_BUILT=../../target/debug node --test test/firefox.test.mjs
```

Verified with Firefox 162.0.2 headless on Linux arm64. The test covers six-digit pairing, listing, filling with and
without confirmation, saving and updating with **Save this login**, forgetting the browser from the app, app shutdown,
withdrawn site access and missing native registration. The settings and popup pages are opened as tabs. Only the test
copy is granted access to the loopback site. The toolbar click, keyboard shortcut, `activeTab` grant and graphical app
dialog are outside this run. Older Firefox versions, other operating systems and headed Firefox were outside this run.

## License

MPL-2.0.
