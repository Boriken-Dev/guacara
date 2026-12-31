# guacara-browser

[![Version](https://img.shields.io/badge/version-planned-lightgrey.svg)](https://github.com/Boriken-Dev/guacara/blob/main/CHANGELOG.md#unreleased)
[![Rust version](https://img.shields.io/badge/rust-1.89%2B-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/Cargo.toml)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE)

**The link between a browser's extension and the running Guácara app.** A browser the person paired may ask which
logins match the site in front, for one of them to fill, and for a login typed into a page to be saved. It cannot ask
for the vault, and the app decides every request on its own.

```text
extension ──JSON, 32-bit length──▶ guacara native-host ──cabuya over a pipe or socket──▶ the app
(browser)     (the browser's rule)      (this crate's relay)   (Noise, guatiao messages)     (this crate's service)
```

## Features

- **Paired once, in the app.** Both sides show the same six digits and the person accepts in the app. The app keeps
  the browser's public key id, its name and the date: `Pairings` holds no secret. A browser that is not paired can
  open one protocol, the one that asks to be.
- **Decided at every request.** Paired at this moment, the vault open, the login's hosts against the site: a link
  that is up is no permission, and a browser removed in the app is refused on the link it already has.
- **One rule for sites**, in Rust and tested against near misses (below).
- **A save is always asked.** The app shows the site, the user name and the vaults that can take it, or the login of
  that very site and user name whose password can be replaced. The question never holds the password.
- **Questions do not hold anything up.** Each request has a stream of its own; one that waits for the person leaves the
  others and the app's window alone.
- **The relay decides nothing** and keeps nothing on disk. It refuses a pipe or socket that is not this user's and an
  app that is not the one paired with.

## Which logins match a site

The site is the origin of the tab. A login matches by the hosts it is saved for:

| The page is | The login is saved for | What happens |
| --- | --- | --- |
| `https`, any port | that host, compared whole (lower case, punycode, one spelling of an address) | filled |
| `https` on port 8443 | `host:8443` | filled |
| `https` on port 8443 | `host:9443` | offered as another host; the app asks |
| `https` | another host of the same registered domain, by the public suffix list | offered as another host; the app asks |
| `http` | that host | the app asks, saying the page is not encrypted |
| `http` | `http://host` | filled |
| anything else | | not offered; if asked for anyway, the app asks and shows both |

`example.com.evil.test`, `notexample.com`, a look-alike letter, `bob.github.io` for `alice.github.io`, and two hosts
under a suffix the list does not know (`a.lan`, `b.lan`) have nothing in common.

## What this does not stop

- **The browser reports the tab's address.** A compromised browser, or a changed extension that holds the pairing, can
  claim any address and is given the login saved for it, one at a time.
- **A program running as you.** It can read the browser's profile, with the key the extension proves itself by, and
  the app's own files. Pairing keeps out other users of the computer and other extensions, not such a program.
- **What is saved is what the page held.** A script of the page can change a field before you save it; the question
  shows the site and the user name, never the password.
- **The page itself.** Once a field is filled, every script of that page can read it.
- **Memory of the browser.** This crate wipes what it encodes; the link's own buffers and the browser's strings are not
  wiped.

## Usage

```rust
use std::sync::Arc;
use guacara_browser::{Host, Service, Vaults, door, pairings::Pairings};

fn serve(vaults: Arc<dyn Vaults>, key: cabuya::auth::Identity) -> Result<Host, door::DoorError> {
    let peers = Arc::new(Pairings::new("paired.json"));
    // The person sees the name in the browser; None: the doors of this user.
    Host::start(Service::new("My app", vaults, peers, key), &door::doors(None)?)
}
```

## License

MPL-2.0.
