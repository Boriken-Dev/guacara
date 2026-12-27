# Guácara for the browser

Fills and saves the logins of the [Guácara](https://github.com/Boriken-Dev/guacara) app that runs on the same computer. For
Chrome, Edge and Chromium 121 and later, and Firefox 128 and later.

## What it does

- Click its button, or press Ctrl+Shift+L (Command+Shift+L on a Mac): it lists the logins saved for the site in front, and
  **Fill** puts one in the page. It never fills by itself and never submits a form.
- It has no vault. The app decides each request: a login saved for another host, or an `http` page, is filled only after
  a yes in the app's own window.
- It fills only the page itself or a frame of the same origin, and only fields that can be seen. A form that asks for a
  new password is left alone.
- **Save this login**, shown when the page has a password typed into it. The app asks in its own window: the site, the
  user name, and which vault, or whether to put the new password in the login of that site and user name. Nothing is
  offered or read until you click, and the password is read only when you press the button. With no hint from the
  page, the last password typed is the one saved.
- **Copy user name**, and **One-time code** for a login that has one: shown and copied. When it runs out it leaves the
  popup; the clipboard keeps it until something else is copied.

## Set it up

1. In the app, under **Settings, General, Browser extension**, turn on **Fill and save logins in a browser** and choose **Set up**: it
   tells your browsers where the `guacara` command beside the app is. The app must stay where it was; after moving it,
   choose **Set up** again. The macOS app does not bring the command yet: build it and run it once, and leave it there:

   ```bash
   cargo build --release -p guacara-cli
   target/release/guacara native install     # --browser chrome, edge, chromium or firefox for only one
   ```

2. In the browser open `chrome://extensions` (`edge://extensions`), turn on **Developer mode**, choose **Load unpacked**
   and this folder.
3. Open the extension's settings, choose **Pair with Guácara**, and accept in the app if both show the same six digits.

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
| `storage` | its own key and the app's public id; no login, no password |

It asks for no site: it cannot read a page you did not click it on.

## What it cannot stop

- The browser tells the extension, and so the app, which site is in front. A compromised browser can lie about it and
  is given the login saved for the site it names.
- A program that runs as you can read the browser's profile, with the key this extension proves itself by.
- Once a field is filled, the page's own scripts can read it.
- What you save is what the page's fields hold then, which its scripts can change.
- A page can hide a field in ways that are not looked for, such as text of the background's colour. Fields that are
  invisible, tiny, off the screen or covered by something else are not filled.

## Work on it

Plain JavaScript modules, no dependency and no build step; Node 22 or later for the tools.

```bash
node tools/lint.mjs                 # syntax, forbidden calls, the manifest
node --test "test/*.test.mjs"       # an installed Chrome, Chromium or Edge, headless, with a profile of its own
node tools/build.mjs                # build/chrome and build/firefox
```

`icons/` is written by [`app/tool/brand.py`](https://github.com/Boriken-Dev/guacara/blob/main/app/tool/brand.py)
from the drawings in `app/brand/`.

`test/whole.test.mjs` goes the whole way, from the extension through the relay to the app's library; its first lines say
how to build what it needs. On Windows a browser finds the relay through the user's own registry only, which no test
writes: run `guacara native install` first, then the test with `GUACARA_REGISTERED=1`.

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
