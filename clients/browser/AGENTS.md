# The browser extension

Contributor orientation for `clients/browser/`. `README.md` has the setup, the permissions and the commands;
`crates/guacara-browser/AGENTS.md` has the messages and the rule for sites, which is Rust's alone.

| Path | What it holds |
| --- | --- |
| `manifest.json` | Chrome's manifest; `tools/build.mjs` makes Firefox's from it |
| `src/background.js` | Chrome's worker and Firefox's background page: the only part that talks to the app or reads a tab's address |
| `src/sources.js` | each paired app and each vault of the browser's own as one: who is asked for logins, and whose answer is whose |
| `src/own.js` | what is stored of the browser's own vaults: name, provider, settings, the id for servers, the minutes |
| `src/files.js` | the encrypted vault files this browser keeps, in IndexedDB, each under its vault's id, and what a provider keeps (`Host::keep`) under `<id>/` |
| `src/keeper.js` | the open vaults, one worker each; ending a worker locks its vault |
| `src/keeping.js`, `src/keeper-page.js` | where the keeper is: a page nobody sees in Chrome, the background page in Firefox |
| `src/vault-worker.js`, `src/engine.js` | one vault: the library in WebAssembly, and the only `fetch` there is |
| `src/far.js` | another machine's Guácara: pairing by a PIN, the proof, and the only `WebSocket` there is |
| `engine/` | that library as built and, in `engine/link`, the modules `src/far.js` is over; never committed |
| `src/link.js` | one native host at a time, requests and answers by id |
| `src/pairing.js` | what is stored of each app it is paired with: this browser's key there, the app's id and name |
| `src/filling.js` | the tab in front, the frame, the filling and the saving |
| `src/page.js` | put into the page after a click: which fields there are, values into them, and a login out of them |
| `ui/` | the popup, the settings page, their words and look |
| `ui/form.js`, `ui/unlocking.js` | a form drawn from a provider's schema; a vault's password and whatever it asks after |
| `test/own.test.mjs` | the pages for the browser's own vaults, over a stand-in for a vault's worker |
| `test/engine.test.mjs`, `test/vault.test.mjs` | the engine as built, in Node and in a browser, against a provider's stand-in server |
| `test/far.test.mjs` | the link to another machine, in Node, against the `guacara` command |
| `test/stand-in.mjs`, `test/machine.mjs` | that server, and that machine |
| `test/click.test.mjs` | what a click on the Chromium button gives, with the manifest as it ships |
| `test/whole.test.mjs`, `test/firefox.test.mjs` | the shared scenarios in `test/whole.mjs`, from the browser to the app's library |
| `test/browser.mjs`, `test/firefox.mjs` | an installed browser with a temporary profile: over its DevTools protocol, and Firefox |
| `test/pages.mjs` | the extension in either, for the tests that open its pages |

## Rules

- `key` in the manifest fixes the extension's id, which `guacara-browser`'s `EXTENSION` names. It is a public key; its private
  half is not kept, and a store gives the extension an id of its own (`guacara native install --extension <id>`).
- The site is `tab.url` in the worker, never a word from the page. The worker does not decide whether a login fits:
  it sends the site and the app, or the vault's engine, answers.
- No provider is named here, nor a setting of one: what a form holds comes from the provider's schema.
- A master password goes from the popup through the background to the vault's worker, and is in no storage, error or answer.
- A password is in one local variable of `fillTab` between the app's answer and the page, or of `saveTab` between the page
  and the app. It is not stored, logged, put in an error, or sent to the popup. The popup gets a one-time code only when
  the person asks to see it.
- `look` says that a password is typed, never what it is. A value is read only by `save`, at the press of the button, in
  the frame `chooseFrame` picks and while the tab is on the same site.
- `src/page.js` runs in the isolated world, where the page's scripts cannot reach it, and sends no message.
- Every text of a login or a page is put in with `textContent`. The lint refuses `innerHTML`, `eval` and `console`.
- This browser's key for other machines is one the browser does not give out, in IndexedDB. A PIN is in the form until it is spent.
- A field for a new file's path is not shown: the browser names the file by the vault's id. Only the vault's worker writes a file that
  is there; the settings page puts one in for a new vault, reads one to save a copy, and the background deletes it with its vault.
- What a provider keeps is not encrypted and opens nothing by itself; it goes with its vault too.
- A new permission needs its line and its reason in `README.md`; no host is in the manifest's `host_permissions`, and one a
  vault needs is asked for by name when it is unlocked.
- Tests use a profile of their own, never the person's, and write no registry.

## Firefox verification

Firefox 162.0.2 ran headless on Linux arm64. With `GUACARA_FIREFOX`, `own.test.mjs` and `vault.test.mjs` run there too: the
browser's own vaults on a server, on another machine and in a file, and that they stay open while its background page would have been
ended. In `firefox.test.mjs`, BiDi installs the Firefox build and drives the test. Marionette opens the first extension tab because
BiDi restricts navigation to extension URLs. The popup and settings run in their own tabs and the test copy gets just the loopback
site's host permission. The test covers finding and pairing two apps, listing, filling with and without confirmation, saving and
updating a login, forgetting the browser, app shutdown, permission withdrawal and missing registration. The toolbar click, shortcut,
`activeTab` grant and graphical app dialog are outside the test, as are headed Firefox, other platforms and older versions.
