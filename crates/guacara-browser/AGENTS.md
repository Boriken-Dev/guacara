# `guacara-browser` — API header

Header-file-style reference: every public item with its contract and gotchas. It ships inside the package and is
self-contained. One Cargo feature, off by default: `library` (`library::OpenVaults`, depends on `guacara`). MSRV 1.89, edition 2024, no `unsafe`. Every call blocks.

On a `wasm` target there are `desk`, `login`, `message` and `site` alone: the rest needs a system.

```rust
pub const NATIVE_HOST: &str        // "dev.boriken.guacara"
pub const EXTENSION: &str          // the id in Chrome and Edge: SHA-256 of the manifest's `key`, 16 bytes as a..p
pub const FIREFOX_EXTENSION: &str  // "guacara@boriken.dev"
```

## The app's side

```rust
pub trait Vaults: Send + Sync {
    fn standing(&self) -> Standing;                       // { open: u32, locked: u32 }
    fn items(&self) -> Vec<(String, ItemInfo)>;           // open vaults only, each with its vault's name
    fn look(&self, vault: &str, item: &str) -> Looked;
    fn read(&self, vault: &str, item: &str, fields: Vec<String>) -> Read;
    fn writable(&self) -> Vec<String> { vec![] }          // open vaults that take writes, by name
    fn write(&self, vault: &str, writing: Writing) -> guacara_api::Outcome { Refused }
}
Service::new(name: impl Into<String>, vaults: Arc<dyn Vaults>, peers: Arc<dyn PeerStore>, identity: Identity) -> Service   // Clone
Service::serve<C: Channel>(&self, channel: &C) -> Result<(), cabuya::Error>   // one connection, until it ends
Service::asking(&self) -> &Asking
Service::stop(&self)
Service::is_stopped(&self) -> bool
Host::start(service: Service, doors: &[PipeName]) -> Result<Host, DoorError>  // at the first free one, on threads of its own; drop ends it
Host::service(&self) -> &Service

library::OpenVaults::new(who: impl Into<String>, library: impl Fn() -> Guacara + Send + Sync + 'static) -> OpenVaults   // Vaults
Desk::new(vaults: Arc<dyn Vaults>) -> Desk            // what a browser is answered, with no link: `Service` decides with it
Desk::answer(&self, browser: &str, request: &Request, person: &dyn Person) -> Answer   // Show: done, and nothing more
pub trait Person {
    fn ask(&self, subject: Subject) -> Result<Verdict, Refusal>;   // Yes or Save(choice); anything else is a Refusal
    fn allows(&self) -> Result<(), Refusal> { Ok(()) }             // asked again after a question
}
Refusal::new(outcome: Outcome, why: impl Into<String>) -> Refusal
```

- **No method of `Vaults` may ask a person or unlock a vault.** Answer `Locked` for one that is not open, before the
  library is asked: it may otherwise unlock a vault through another one. `write` looks again that the vault is open
  and takes writes: it may have closed while the person decided. Its `Writing` names no caller: the app sets one.
- `identity` is a Noise key (`Method::Noise`), kept by the app in a file of its own.
- Dropping a `Host` waits for its threads: at most two seconds, for a connection that proved nothing.
- `DoorError::Taken`: an app serves at each of the doors. `name` is what a person tells this one by where several run.

```rust
Asking::question(&self) -> Option<Question>      // { id: u32, subject: Subject }
Asking::answer(&self, id: u32, yes: bool) -> bool   // false when that question no longer waits, or yes to a save
Asking::answer_save(&self, id: u32, choice: Option<u32>) -> bool   // None cancels; false for another kind's yes
Asking::shows(&self) -> u32                      // grows each time a browser asks for the window
enum Subject { Pair { browser, code }, Fill { browser, title, vault, site, saved_for, more_hosts, related, exposed },
    Save { browser, site, username: Option<String>, vaults: Vec<String>, updates: Vec<UpdateLogin>, default_choice: Option<u32> } }
struct UpdateLogin { pub vault: String, pub item: String, pub title: String }
```

What comes from an item or the browser is one short line without control or format characters
(`guacara_api::question::plain`); `saved_for` holds at most five hosts and `more_hosts` counts the rest: say "and N
more".

One question at a time: another is answered `busy`. A pairing waits 180 seconds, a filling or a save 90; each is
withdrawn when the browser's side goes. `browser` is what the browser calls itself: show it as a claim.

## Saving a login

`Request::Save` is always asked about, and never unlocks a vault. With no open writable vault the answer is `locked`
when some vault is locked, else `refused`. A password that is empty or over 1,024 characters, and a user name over 1,024
or with a control character, are `refused` before anybody is asked; an empty user name is none.

- A choice indexes `vaults` (at most `MAX_LOGINS`) and then `updates`; the service holds it to the question it asked.
  `default_choice` is the vault last saved to, kept in memory, or the only one; none while `updates` has any.
- `updates` (at most `MAX_LISTED`) are logins of a writable vault saved for this very site (`Fit::Here`) with exactly this
  user name, public, a secret password field and a revision. With no user name there is none.
- A new login is written `create_only` with no item id: kind `login`, the site's host as title, `host` or `host:port`
  (a port that is not the scheme's own) as its one host, `username` (public, when there is one) and `password`.
- An update writes the password field alone, with `expect` the revision seen. A conflict is `refused` with why.
- The question and the answer hold no password. Each save is logged under `guacara::served`, without a value.

```rust
Pairings::new(path) -> Pairings                  // a cabuya PeerStore over one JSON file, read at each question
Pairings::all(&self) -> io::Result<Vec<Paired>>  // { peer: String, name: String, paired_at: Option<u64> }
```

`paired.json` holds public ids, names and dates. A file that cannot be read pairs nobody.

## The messages (`message`)

One stream carries one `Request` and one `Answer`, in guatiao's wire format, at most `MAX_MESSAGE` bytes each.

| Protocol | Carries | Open to |
| --- | --- | --- |
| `guacara-who/1` (`WHO`) | `Who {}`, answered with `app` and `name` | any key that was proved |
| `guacara-pair/1` (`PAIR`) | `Pairing { name }` | any key that was proved |
| `guacara-logins/1` (`LOGINS`) | `Request` | paired browsers |

`Request` (tagged by `op`): `Status {}`, `Logins { url }`, `Fill { url, item, want: Vec<Want> }`, `Show {}`,
`Save { url, username: Option<String>, password: Secret<String> }`. An app that does not know an `op` answers `failed`
and the link goes on; a relay that does not know one answers under id 0. `Want`:
`Username`, `Password`, `Code`. `Answer { outcome, why, locked_vaults, logins, filled, app, name }`; `Outcome`: `done`,
`unpaired`, `locked`, `missing`, `refused`, `timed_out`, `busy`, `failed`, and from the relay `not_running` and
`other_app`; a word this build does not know is `Unknown`, which is not done. `why` never holds a value. `Filled` holds
`Secret`s and only what was asked for.

## The rule (`site`, `login`)

```rust
Site::parse(address: &str) -> Option<Site>       // http and https only
judge(site: &Site, hosts: impl IntoIterator<Item = &str>) -> Judged   // { fit: Option<Fit>, exposed: bool }
Judged::asks(&self) -> bool                      // the person must say yes in the app first
enum Fit { Here, Elsewhere(String) }
login::{username, password, code}(&ItemInfo) -> Option<&FieldInfo>    // items of the kind `login`
```

A saved host with no port matches any port: most vaults keep the name alone. One that names a port, `:80` and `:443`
included, is of that port. A seed or a key is never taken for a code
or a password. The README has the table of the rule.

## The relay and its registration

```rust
relay::native_host() -> io::Result<()>           // over standard input and output, until the browser closes them
relay::started_by_browser(arguments: &[String]) -> bool
relay::run(browser: &impl Channel, dial: impl Fn(usize) -> Option<Result<StreamChannel, DoorError>> + Send + Sync)   // the nth door; None past the last
relay::browser(stream) -> io::Result<StreamChannel>
door::doors(first: Option<&str>) -> Result<Vec<PipeName>, DoorError>   // `first`, else `GUACARA_LINK` (door::VARIABLE), else this user's; then it with -2 to -8
door::{named, listen, knock}, DoorError
registration::Places::{of_this_user() -> io::Result<Places>, install, uninstall, status}
registration::{Browser, Registry, Registered, is_extension_id}
```

- To the relay the browser sends `{id, find: {}}`, `{id, open: {key, app}}`, `{id, pair: {key, name, app}}` or `{id, ask: Request}`, and is
  sent `{id, code}` while a pairing waits and `{id, answer}`, with `found: [{app, name}]` to a `find`. It looks for `app` at every door:
  which app is behind one is what it proves. `key` is 32 bytes in base64. A message it cannot read is
  answered with id 0; a length over 64 KiB ends the relay.
- **While `native_host` runs nothing else may write to standard output**, and the caller may hold no lock on it.
- `Places` writes a manifest for each browser: on Windows in `%LOCALAPPDATA%\guacara\native\<browser>\`, named by
  `HKCU\Software\<vendor>\NativeMessagingHosts\dev.boriken.guacara`; elsewhere in the browser's own folder under the
  home, for the browsers that have run unless one is named. **A test never calls `of_this_user`**: it gives
  `Places::Registry` a `Registry` of its own, or `Folders` and `Profile` a folder of its own.
