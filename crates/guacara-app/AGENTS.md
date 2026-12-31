# `guacara-app` — API header

Header-file-style reference for the `guacara-app` crate: the kind the desktop app calls, its models and the provider
that serves it. It ships inside the package and is self-contained. Development documentation lives with the source at
<https://github.com/Boriken-Dev/guacara>.

MSRV 1.89, edition 2024. Depends on `guacara` (features `config-file`, `http`, `cache-file`, `installation`, `serve`, `near`, `rest`, `routes`),
`guacara-providers` (every provider the app has built in; one the configuration's `libraries` hold works the same), `guacara-api`, `guacara-browser`, `guacara-link`, `cabuya`, `coqui-peer`, `guatiao`, `getrandom`, `zeroize`, `tracing` and, on Unix, `rustix`. No features. The crate forbids `unsafe`.

Imports: the root re-exports `App`, `KINDS`, `AppProvider`, `CALLER`, `KEYS_CALLER`, `MACHINES_CALLER`, `BROWSER_CALLER`, `PLACEHOLDER` and every model; `generate`
(the password generator) is public.

## The kind `guacara_app` (`trait App`, not pinned)

```rust
#[guatiao::kind(name = "guacara_app")]
pub trait App: Send + Sync {
    fn config(&self) -> Result<Config, ProviderError>;
    fn providers(&self) -> Result<Providers, ProviderError>;
    fn instances(&self) -> Result<Instances, ProviderError>;
    fn state(&self, instance: &str) -> Result<InstanceRow, ProviderError>;            // not_found for an unknown name
    #[sensitive] fn unlock(&self, instance: &str, request: Unlocking) -> Result<Value, ProviderError>;   // an Unlocked
    fn lock(&self, instance: &str) -> Result<InstanceRow, ProviderError>;
    fn list(&self, instance: &str, request: Listing) -> Result<Items, ProviderError>;
    fn places(&self, instance: &str) -> Result<Places, ProviderError>;              // every place, parents first
    fn look(&self, reference: &str) -> Result<Looked, ProviderError>;
    #[sensitive] fn read_field(&self, reference: &str) -> Result<Value, ProviderError>;                 // a Revealed
    #[sensitive] fn write(&self, instance: &str, request: Writing) -> Result<Value, ProviderError>;     // a Written
    fn remove(&self, reference: &str, request: Removing) -> Result<Written, ProviderError>;
    #[sensitive] fn act(&self, instance: &str, request: Acting) -> Result<Value, ProviderError>;        // an Acted
    #[sensitive] fn generate(&self, request: Generating) -> Result<Value, ProviderError>;               // a Generated
    fn instance_settings(&self, name: &str) -> Result<InstanceForm, ProviderError>;   // not_found for an unknown name
    #[sensitive] fn save_instance(&self, request: SavingInstance) -> Result<Value, ProviderError>;      // a Saved
    fn remove_instance(&self, name: &str) -> Result<Saved, ProviderError>;
    fn add_library(&self, path: &str) -> Result<Saved, ProviderError>;                // its code runs here; offered at once
    fn remove_library(&self, path: &str) -> Result<Saved, ProviderError>;             // what it loaded stays until the app ends
    fn browsers(&self) -> Result<Browsers, ProviderError>;                            // waits for nothing: poll it
    fn serve_browsers(&self, on: bool) -> Result<Browsers, ProviderError>;            // off when the library starts
    fn answer_browser(&self, question: u32, yes: bool) -> Result<Browsers, ProviderError>;
    fn forget_browser(&self, peer: &str) -> Result<Browsers, ProviderError>;
    fn browser_setup(&self) -> Result<BrowserSetup, ProviderError>;                  // which program each browser starts
    fn set_up_browsers(&self, on: bool) -> Result<BrowserSetup, ProviderError>;       // the command the app came with, or none
    fn sharing(&self) -> Result<Sharing, ProviderError>;                              // waits for nothing: poll it
    fn answer_request(&self, request: u32, yes: bool) -> Result<Sharing, ProviderError>;   // only the one shown
    fn refuse_requests(&self, request: u32) -> Result<Sharing, ProviderError>;        // it and all of its machine or program
    fn serve_keys(&self, on: bool) -> Result<Saved, ProviderError>;                   // the SSH agent; kept in the file
    fn ssh_keys(&self) -> Result<SshKeys, ProviderError>;
    fn save_ssh_keys(&self, request: SshKeys) -> Result<Saved, ProviderError>;
    fn serve_machines(&self, on: bool, listen: &str) -> Result<Saved, ProviderError>; // "" keeps the address held
    fn announce_machines(&self, on: bool) -> Result<Saved, ProviderError>;            // name and port, on the local network (mDNS)
    fn save_serving(&self, request: Serving) -> Result<Saved, ProviderError>;         // the whole of it; it listens again
    fn ways(&self) -> Result<Ways, ProviderError>;                                    // the vaults more than one way leads to; asks other machines
    fn routes(&self) -> Result<Routes, ProviderError>;                                // the ways to the network
    fn save_route(&self, request: SavingRoute) -> Result<Saved, ProviderError>;       // a rename takes the vaults that name it along, and locks them
    fn remove_route(&self, name: &str) -> Result<Saved, ProviderError>;               // refused while a vault takes it
    fn near(&self, listen: bool) -> Result<Nearby, ProviderError>;                    // who announces so; true: listens on, and those heard so far; false: stops
    fn machines(&self) -> Result<Machines, ProviderError>;
    fn save_machine(&self, request: Machine) -> Result<Saved, ProviderError>;         // by name; missing when not paired
    fn remove_machine(&self, name: &str) -> Result<Saved, ProviderError>;
    #[sensitive] fn pair_machine(&self, request: PairingRequest) -> Result<Value, ProviderError>;       // a Pairing, at once
    #[sensitive] fn pairing(&self) -> Result<Value, ProviderError>;                                     // a Pairing: poll it
    #[sensitive] fn stop_pairing(&self) -> Result<Value, ProviderError>;                                // a Pairing
    fn web(&self) -> Result<Web, ProviderError>;                                      // scripts and agents over HTTP
    fn serve_web(&self, request: Web) -> Result<Saved, ProviderError>;                // an empty address keeps the one held
    #[sensitive] fn add_key(&self, name: &str, access: Access, ask: bool) -> Result<Value, ProviderError>;   // a KeyMade; then one of programs()
    fn agents(&self) -> Result<Agents, ProviderError>;
    fn save_agents(&self, request: Agents) -> Result<Saved, ProviderError>;           // `arguments` is not looked at
    fn answer_browser_save(&self, question: u32, choice: u32) -> Result<Browsers, ProviderError>;   // has a default
    fn serve_programs(&self, on: bool) -> Result<Saved, ProviderError>;               // other programs of this user, at the door
    fn allow_program(&self, request: u32, access: Access, ask: bool) -> Result<Sharing, ProviderError>;   // yes to a `Wants::Allow` request
    fn programs(&self) -> Result<Programs, ProviderError>;
    fn save_program(&self, request: Program) -> Result<Saved, ProviderError>;
    fn remove_program(&self, name: &str) -> Result<Saved, ProviderError>;
}
pub const KINDS: &[Describe];   // the kind's description, for the committed document
```

- A sensitive slot answers its model as a `Value` in the wiping allocator, and its own refusal reaches the caller
  without words (`[sensitive]`): those slots say what went wrong in the answer's `outcome` and `why`.
- Every call is made for `Caller` `CALLER` (`"guacara-app"`) with `attended = true`. The library has no `Asker`: with
  `takes_secret` a locked answer is `Locked` with `needs_person`; without, the library asks the system to show its
  window and answers `Waiting` (ask `state` until it is unlocked).
- A library `Error` is an answer with `outcome: unavailable` and the error's words (`missing` for an unknown instance
  in `unlock`); `instances` and `state` mark a row they could not read `broken` or `unknown` with `why`.
- References are `secret:<instance>/<item>[#<field>]`; one that does not parse is `bad_value`.

## Models (`ToValue`, `FromValue`, `Schema`, `Debug`, `Clone`)

```rust
pub struct AppSettings { pub config: Option<String> /* the file; none: Settings::default_path() */,
    pub link: Option<String> /* where browsers reach the app, pipe:NAME or unix:PATH; none: GUACARA_LINK or this user's own */,
    pub command: Option<String> /* the guacara command; none: bin/guacara beside the running program */,
    pub browser_profile: Option<String> /* a Chromium --user-data-dir told in place of this user's browsers */ }
pub struct BrowserSetup { pub command: Option<String> /* when it is there */, pub browsers: Vec<RegisteredBrowser>, pub why: Option<String> }
pub struct RegisteredBrowser { pub browser: String, pub program: Option<String>, pub works, pub own: bool }
pub struct Browsers { pub on: bool, pub why: Option<String>, pub paired: Vec<PairedBrowser>, pub question: Option<BrowserQuestion>, pub shows: u32,
    pub changes: u32 /* the items something other than the app wrote or removed; only grows */ }
pub struct PairedBrowser { pub peer, pub name: String, pub paired_at: Option<u64> }
pub enum Asked { Pair, Fill, Save, Unknown }
pub struct BrowserQuestion { pub id: u32, pub kind: Asked, pub browser: String, pub code, pub title, pub vault, pub site: Option<String>,
    pub saved_for: Vec<String> /* the first five */, pub more_hosts: u32 /* how many beside those */, pub related: bool, pub exposed: bool,
    pub username: Option<String>, pub vaults: Vec<String>, pub updates: Vec<BrowserUpdate>, pub default_choice: Option<u32> }   // of a save
pub struct BrowserUpdate { pub vault, pub item, pub title: String }
pub enum Outcome { Done, Missing, Locked, Unavailable, Unreachable, Waiting, Refused, Conflict, NeedsInput, Ambiguous, Unsupported, Sealed, Unknown }
pub enum State { Unlocked, Locked, Unavailable, Unknown, Broken }
pub struct Config { pub path: String, pub problem: Option<String>, pub libraries: Vec<String>, pub failed: Vec<String> }
pub struct Providers { pub providers: Vec<ProviderRow> }
pub struct ProviderRow { pub id, pub name: String, pub available: bool, pub why: Option<String>, pub settings: Option<Value> /* schema, $refs inlined */,
    pub machine: Option<MachineSettings>, pub makes_store: Option<String>, pub demonstration: bool }   // as its settings say (SettingUse)
pub struct MachineSettings { pub id: String, pub certificate: Option<String>, pub address: String }                     // the names of those settings
pub struct Action { pub name: String, pub title: Option<String>, pub form: Option<Value>, pub needs_approval: bool }
pub struct Instances { pub instances: Vec<InstanceRow> }
pub struct InstanceRow { pub name, pub provider, pub provider_name: String, pub title: Option<String>, pub state: State,
    pub why: Option<String>, pub takes_secret, pub can_list, pub can_write, pub can_lock, pub can_act, pub can_place,
    pub can_write_places: bool,
    pub locks_in: Option<u32>, pub actions: Vec<Action>, pub pending: bool /* a second unlock step is held */,
    pub relays: bool /* its items are another machine's */, pub passes_on, pub passes_on_keys: bool /* and others reach them through this one, and sign with its keys */ }
pub struct Unlocking { pub secret: Option<Secret<String>>, pub input: Option<Value> }
pub struct Unlocked { pub outcome: Outcome, pub why: Option<String>, pub form: Option<Value>, pub instance: Option<InstanceRow> }
pub struct Listing { pub query: Option<String>, pub under: Option<String> /* a place's text; "/" the top */, pub deep: bool }
pub struct Spot { pub text: String /* Work/Servers, \/ inside a name */, pub segments: Vec<String> }
pub struct PlaceRow { pub text: String, pub segments: Vec<String>, pub title, pub kind: Option<String>, pub writable: bool, pub items: Option<u32> }
pub struct Places { pub outcome: Outcome, pub why: Option<String>, pub needs_person: bool, pub places: Vec<PlaceRow> }
pub struct FieldRow { pub name, pub kind: String, pub public, pub main: bool }
pub struct Item { pub reference, pub id: String, pub title, pub username: Option<String>, pub kind: String, pub hosts: Vec<String>,
    pub places: Vec<Spot>, pub fields: Vec<FieldRow>, pub revision, pub status: Option<String>, pub status_ends_in: Option<u32>,
    pub actions: Vec<Action>, pub leased: bool, pub foreign: bool,   // foreign: another program made it, and changes it
    pub sealed_for: Vec<String> }                                    // who can open it, when its vault cannot
pub struct Items { pub outcome: Outcome, pub why: Option<String>, pub needs_person: bool, pub items: Vec<Item>, pub more: bool }
pub struct PublicField { pub name, pub value: String }
pub struct Looked { pub outcome, pub why, pub needs_person, pub item: Option<Item>, pub public: Vec<PublicField> }
pub struct Revealed { pub outcome, pub why, pub needs_person, pub value: Option<Secret<String>>, pub kind, pub encoding: Option<String>, pub expires_in: Option<u32> }
pub struct NewField { pub name: String, pub value: Secret<String>, pub public: bool, pub kind: Option<String> }
pub struct Writing { pub item, pub title, pub kind: Option<String>, pub hosts: Option<Vec<String>>,
    pub places: Option<Vec<String>> /* texts; absent leaves them, [] the top */, pub fields: Vec<NewField>,
    pub drop: Vec<String>, pub expect: Option<String>, pub create_only: bool }
pub struct Removing { pub expect: Option<String> }
pub struct Written { pub outcome, pub why, pub needs_person, pub item, pub revision: Option<String> }
pub struct Acting { pub item: Option<String>, pub action: String, pub input: Option<Value> }
pub struct Acted { pub outcome, pub why, pub needs_person, pub item: Option<Item>, pub form: Option<Value>, pub leased: bool, pub lease_ends_in: Option<u32> }
pub struct Generating { pub length: u32 /* 20 */, pub lower, pub upper, pub digits, pub symbols: bool /* true */ }
pub struct Generated { pub value: Secret<String> }
pub struct InstanceForm { pub name, pub provider: String, pub settings: Value, pub placeholder: String, pub unlock_with: Option<String>,
    pub route: Option<String>, pub passes_on, pub passes_on_keys, pub signs_sha1: bool }
pub struct SavingInstance { pub name: String, pub previous: Option<String>, pub provider: String, pub settings: Option<Value>, pub unlock_with: Option<String>,
    pub route: Option<String> /* None: as it was; empty: the system's */, pub passes_on, pub passes_on_keys, pub signs_sha1: Option<bool> /* None: as it was */ }
pub struct Routes { pub kinds: Vec<RouteKindRow>, pub routes: Vec<RouteRow>, pub placeholder: String }
pub struct RouteKindRow { pub id, pub name: String, pub description: Option<String>, pub settings: Option<Value>, pub references: Vec<String>,
    pub ready: bool /* a vault may name it as it is; false for `system`, which is what none means */ }
pub struct RouteRow { pub name, pub kind: String, pub settings: Value, pub used_by: Vec<String>, pub why: Option<String> /* it cannot be taken */ }
pub struct SavingRoute { pub name: String, pub previous: Option<String>, pub kind: String, pub settings: Option<Value> }
pub struct Saved { pub outcome: Outcome, pub why: Option<String> }
pub struct Sharing { pub keys, pub machines, pub programs, pub web: Served, pub question: Option<Request>, pub behind, pub same: u32,
    pub changes: u32 /* as in Browsers */ }
pub struct Served { pub on: bool, pub at: Option<String> /* while it answers */, pub why: Option<String> /* on, and it does not */,
    pub certificate: Option<String> /* the hash another machine knows it by, over wss and webtransport */ }
pub enum Wants { Sign, Read, Add, Change, Remove, Allow }
pub struct Request { pub id: u32, pub wants: Wants, pub machine, pub machine_id, pub program, pub program_id,
    pub program_path: Option<String> /* where it runs from now */,
    pub asked_first: Option<String> /* the id whose request is passed on, as the one that asks tells it */, pub vault, pub item: String,
    pub title, pub renamed: Option<String>, pub sites: Option<Vec<String>>, pub kind: Option<String>,
    pub fields: Vec<String> /* read or set; [] of a read: the main one */, pub dropped: Vec<String>,
    pub becomes: Option<String> /* another kind */, pub private_key: bool }
pub struct Grant { pub vault: String, pub item: Option<String> /* none: every item */ }
pub struct OfferedKey { pub vault: String, pub item: Option<String>, pub ask: bool }
pub struct SshKeys { pub keys: Vec<OfferedKey> }
pub struct Machines { pub name, pub id, pub listen: Option<String>, pub announces: bool, pub not_announced: Option<String> /* why, although it is on */, pub machines: Vec<Machine>,
    pub serving: Serving }
pub struct Serving { pub certificate, pub certificate_key: Option<String> /* whole paths */, pub most_through, pub most_links, pub most_links_of_one: Option<u32> }   // None: the library's
pub struct Ways { pub same: Vec<SameVault> }   pub struct SameVault { pub ways: Vec<WayTo> /* own first */ }   pub struct WayTo { pub vault, pub within: String }
pub struct Beyond { pub vault: String, pub item: Option<String>, pub sessions, pub places, pub options, pub leases: bool }   // session.use, item.place, .options, .lease
pub struct FolderGrant { pub vault: String, pub folder: Vec<String> /* names from the top */, pub access: Access }   // None: kept from it
pub enum Access { None, Read, Modify, Full }                                            // guacara's: over every vault
pub struct Nearby { pub machines: Vec<NearMachine>, pub why: Option<String> };  pub struct NearMachine { pub name, pub address: String }   // what each says of itself: no proof
pub struct Machine { pub name, pub id: String, pub address: Option<String>,
    pub certificate: Option<String> /* None: as it was; "": none */, pub access: Access, pub keys, pub secrets, pub write: Vec<Grant>,
    pub kept_from: Option<Vec<Grant>>,      // denied whatever else is granted; absent in a save: as it was
    pub folders: Option<Vec<FolderGrant>>,  // this level and no more, there and beneath; absent in a save: as it was
    pub beyond: Option<Vec<Beyond>>,        // what no level includes; absent in a save: as it was
    pub other_rules: Vec<String>,           // the finer rules of the file, to show; a save leaves them
    pub ask: bool }
pub struct Program { pub name, pub id: String, pub path: Option<String>, pub access: Access, pub secrets, pub write: Vec<Grant>,
    pub kept_from: Option<Vec<Grant>>, pub folders: Option<Vec<FolderGrant>>, pub beyond: Option<Vec<Beyond>>, pub other_rules: Vec<String>, pub ask: bool,
    pub by_key: bool /* over HTTP; a save leaves it */, pub runs_programs: Option<bool> /* absent in a save: as it was */ }
pub struct Programs { pub programs: Vec<Program> }
pub struct Web { pub on: bool, pub address: String, pub hosts, pub origins: Vec<String> }
pub struct KeyMade { pub outcome: Outcome, pub why: Option<String>, pub key: Option<Secret<String>> }
pub struct PairingRequest { pub name: String, pub to: Option<String>, pub certificate: Option<String> /* the one it shows */, pub pin: Option<Secret<String>>, pub access: Access /* None */, pub ask: Option<bool> /* none: asked */ }
pub enum PairingStep { None, Working, Shown, Done, Failed }
pub struct Pairing { pub step: PairingStep, pub pin: Option<Secret<String>>, pub ends_in: Option<u32>, pub name, pub why: Option<String>,
    pub wrong: u32 /* PINs a wrong guess has spent */ }
pub enum Running { Never, Allowlist, Any }
pub struct Agents { pub reveal: Vec<Grant>, pub run: Running, pub programs: Vec<String>, pub accept_values: bool,
    pub variables: Vec<String>, pub write: Vec<Grant>, pub hosts: bool, pub arguments: Vec<String>,
    pub command: Option<String> /* the whole path of the one the app came with */ }
```

## The browser link

`serve_browsers(true)` serves `guacara-browser` on threads of the library's own until `serve_browsers(false)` or the
provider is dropped; the four slots answer at once and never wait for a person. A question stays in `question` until
`answer_browser` or until it is withdrawn (it ran out of time, or the browser went). `browser` and `site` are what the
browser says. A browser gets logins of vaults that are unlocked at that moment: its request never unlocks one, not
even one that `unlock_with` would open. Its reads and writes are made as the caller `guacara-browser`, unattended.
A save question is answered with `answer_browser_save`, the index of one of `vaults` or, counted after them, of
`updates`; `answer_browser` with `false` cancels it, and with `true` does nothing. `<configuration without
its extension>.browsers/` holds `app.key` (the app's own key) and `paired.json` (public ids, names, dates).

## Keys, machines and programs

What is on, and what is granted, is in the configuration file (`ssh_agent`, `serve`, `peers`, `agents`), and what is on is
served from the moment the provider is made until it is dropped, on threads of its own. Dropping waits for them.

- `serve_keys` runs `guacara::ssh_agent` at `ssh_agent.endpoint` or the library's default; `Served::at` says where. Calls are
  made as `KEYS_CALLER`. `serve_machines` listens for paired machines at `serve.listen` and answers through
  `guacara::peers`, as `MACHINES_CALLER`.
- `serve_programs` answers other programs of this user at `serve.door` or this user's own door
  (`guacara_link::door`), as `guacara-app-programs`, by what `programs` in the file says. A program that proves a key the file
  does not name is a `Request` that wants `allow`: `allow_program` keeps it with what it may use, a no keeps it with
  `Access::None`, and either way it is not asked about again until `remove_program`. A program can come with another key at any
  time, so one question waits for each place programs run from, four in all, and after a no or no answer that place waits a minute,
  five times longer after each that follows, at most a day; `remove_program` ends the wait. Eight refused ones of a place are kept.
  `program` is where the process that knocked ran from, as the system says it; it is shown and kept, and proves nothing: a
  program is known by its key, and software that runs as this user can read that key.
- `serve_web` answers scripts and agents over HTTP (`guacara::rest`) at `serve.http`, or `127.0.0.1:7723` where the file names none.
  Any address is taken; HTTP is not encrypted, so say so to the person for one that others reach. `add_key` makes a key, tells it
  this once and keeps its id in `programs`, only if the file could be written. Such a program is one of `programs` with `by_key`, is
  never asked about as unknown, and runs programs through `/mcp` only with `runs_programs` and what `agents` allows.
- What is turned off, forgotten or granted holds at once, also when the file cannot be written: the answer is then
  `unavailable` and says that it holds until the app is closed. Nothing is turned on that could not be written.
- Nothing served opens a vault: a locked one offers no key, and a read of it answers `locked`.
- A use that needs the person's yes waits on the thread that serves it, at most 120 s, holding no lock of the library.
  `Sharing::question` is the one to show and stays the same until it ends; the next is of another machine or program when
  one waits. At most 16 of one machine or program wait. A request is withdrawn when what it was allowed by changes: the
  grant, the vault's settings, the machine, the switch.
- `Request`'s texts are written by whoever filled the vault or by the program that asks: draw them as such. `private_key`
  says a read hands over a private key.
- `pair_machine` with `to` asks the machine there with its `pin` and keeps `to` as its address; without, this machine shows
  a PIN on the listener, which must be on, and answers no paired machine meanwhile. Pairing grants what `access` says, and the person is asked at each use unless `ask` is `false`. `Machines::id`
  is absent until this machine's key was made; looking makes none.
- A vault that is renamed keeps what is granted of it; one removed, or given another provider, loses it.
- `save_machine` with another address changes the vaults that name the machine too (by the settings their provider marks,
  `SettingUse`), and `save_instance` gives such a vault `serve.identity` when the settings name one.
- `SshKeys::ask` false on a whole vault does not stop asking for an item of it that the file names in `confirm`.
- `add_library` takes a whole path, to a file or a folder. Nothing is kept when it offers no provider: `refused` with why
  (not a library, another version of guatiao, no such file), `conflict` when it is there already.
- `Agents::arguments` starts `guacara` with these settings: `mcp`, after `--config <file>` when the file is not the default.

## `AppProvider`

`#[derive(Provider)]`, id `guacara_app`, name `Guácara`, config `AppSettings`, kinds `App`. `TryFrom<AppSettings>`
reads the file: a file that is not there is no instances (the first save makes it); one that does not read opens no
instance, is told by `config().problem`, and is never written (`save_instance` and `remove_instance` answer
`unavailable`). It holds the library, the settings as read, and per instance an unlock token, act tokens and leases;
`lock` and a change of the instance forget them.

- `list` takes the provider's pages one after the other, 1000 at a time, at most 50 (`more` when there were more).
- `list` passes `under` (parsed with `Place::parse`) and `deep` on; `places` asks the library for every place
  (`deep`, from the top) and answers a library `Error`, a provider that keeps none included, as `unavailable`.
  A place travels as its text (what `under` and a write's `places` take back) beside its segments (what a tree
  draws), so the app never splits one.
- `look` reads the item's public fields too, keeping only those both the listing and the read call public, and only
  text (no `encoding`).
- `read_field` reads one field (none named: the item's main field) under the lease held for the item.
- `act` keeps a lease it answers and reads under it; a done action given the lease (a check-in) forgets it.
- `instance_settings` answers the settings redacted against the provider's schema, `placeholder` = `PLACEHOLDER`,
  except a sensitive setting that is a reference (`secret:...`, as every one saved here is): it names where a secret
  is kept, is no secret itself, and is answered as it is.
- `save_instance`: `previous` names the instance changed (absent: a new one; another name: a rename). The settings
  sent are unredacted against what the file holds for `previous` with the same provider, so a secret left as the
  placeholder keeps its reference; then `Guacara::check_instance`, what changed written in the file (`Settings::write_file`),
  and the running library changed. A name taken is `conflict`; a refused setting is `refused` with the library's
  words, which name the setting and never its value.
- `generate`: `generate::password`, 4 to 128 characters (`generate::LENGTHS`) with one of each class chosen; symbols
  are `!@#$%^&*`. A length out of range or no class is `bad_value` (worded by the slot alone, as it is sensitive).

## Tests and documents

`describes/forms/` holds the schemas the app draws as forms as `AppProvider` serves them (each provider's settings,
the memory provider's action forms, the file provider's `set_up`), compared with the build by `tests/describes.rs`
too; the app's tests walk them for secrets drawn as plain text.
`describes/` holds `guacara_app.kinds.json` and one `<model>.schema.json` per model, compared with the build by
`tests/describes.rs`; `GUACARA_WRITE_DESCRIBES=1 cargo test -p guacara-app --test describes` writes them again, and
then the app's Dart classes are written from them (`dart run tool/generate.dart` in `app/`). `tests/app.rs` walks the
kind over the memory provider and a configuration file in the test's own folder; `tests/serving.rs` signs over an endpoint
of its own and pairs two providers over localhost.
