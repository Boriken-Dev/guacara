# `guacara-app` — API header

Header-file-style reference for the `guacara-app` crate: the kind the desktop app calls, its models and the provider
that serves it. It ships inside the package and is self-contained. Development documentation lives with the source at
<https://github.com/Boriken-Dev/guacara>.

MSRV 1.89, edition 2024. Depends on `guacara` (features `config-file`, `memory`, `system`, `bitwarden`, `file`),
`guacara-api`, `guatiao`, `getrandom` and `zeroize`. No features. The crate forbids `unsafe`.

Imports: the root re-exports `App`, `KINDS`, `AppProvider`, `CALLER`, `PLACEHOLDER` and every model; `generate`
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
    fn browsers(&self) -> Result<Browsers, ProviderError>;                            // waits for nothing: poll it
    fn serve_browsers(&self, on: bool) -> Result<Browsers, ProviderError>;            // off when the library starts
    fn answer_browser(&self, question: u32, yes: bool) -> Result<Browsers, ProviderError>;
    fn forget_browser(&self, peer: &str) -> Result<Browsers, ProviderError>;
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
    pub link: Option<String> /* where browsers reach the app, pipe:NAME or unix:PATH; none: GUACARA_LINK or this user's own */ }
pub struct Browsers { pub on: bool, pub why: Option<String>, pub paired: Vec<PairedBrowser>, pub question: Option<BrowserQuestion>, pub shows: u32 }
pub struct PairedBrowser { pub peer, pub name: String, pub paired_at: Option<u64> }
pub enum Asked { Pair, Fill, Unknown }
pub struct BrowserQuestion { pub id: u32, pub kind: Asked, pub browser: String, pub code, pub title, pub vault, pub site: Option<String>,
    pub saved_for: Vec<String> /* the first five */, pub more_hosts: u32 /* how many beside those */, pub related: bool, pub exposed: bool }
pub enum Outcome { Done, Missing, Locked, Unavailable, Unreachable, Waiting, Refused, Conflict, NeedsInput, Ambiguous, Unknown }
pub enum State { Unlocked, Locked, Unavailable, Unknown, Broken }
pub struct Config { pub path: String, pub problem: Option<String>, pub failed: Vec<String> }
pub struct Providers { pub providers: Vec<ProviderRow> }
pub struct ProviderRow { pub id, pub name: String, pub available: bool, pub why: Option<String>, pub settings: Option<Value> /* schema, $refs inlined */ }
pub struct Action { pub name: String, pub title: Option<String>, pub form: Option<Value>, pub needs_approval: bool }
pub struct Instances { pub instances: Vec<InstanceRow> }
pub struct InstanceRow { pub name, pub provider, pub provider_name: String, pub title: Option<String>, pub state: State,
    pub why: Option<String>, pub takes_secret, pub can_list, pub can_write, pub can_lock, pub can_act, pub can_place,
    pub can_write_places: bool,
    pub locks_in: Option<u32>, pub actions: Vec<Action>, pub pending: bool /* a second unlock step is held */ }
pub struct Unlocking { pub secret: Option<Secret<String>>, pub input: Option<Value> }
pub struct Unlocked { pub outcome: Outcome, pub why: Option<String>, pub form: Option<Value>, pub instance: Option<InstanceRow> }
pub struct Listing { pub query: Option<String>, pub under: Option<String> /* a place's text; "/" the top */, pub deep: bool }
pub struct Spot { pub text: String /* Work/Servers, \/ inside a name */, pub segments: Vec<String> }
pub struct PlaceRow { pub text: String, pub segments: Vec<String>, pub title, pub kind: Option<String>, pub writable: bool, pub items: Option<u32> }
pub struct Places { pub outcome: Outcome, pub why: Option<String>, pub needs_person: bool, pub places: Vec<PlaceRow> }
pub struct FieldRow { pub name, pub kind: String, pub public, pub main: bool }
pub struct Item { pub reference, pub id: String, pub title: Option<String>, pub kind: String, pub hosts: Vec<String>,
    pub places: Vec<Spot>, pub fields: Vec<FieldRow>, pub revision, pub status: Option<String>, pub status_ends_in: Option<u32>,
    pub actions: Vec<Action>, pub leased: bool }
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
pub struct InstanceForm { pub name, pub provider: String, pub settings: Value, pub placeholder: String, pub unlock_with: Option<String> }
pub struct SavingInstance { pub name: String, pub previous: Option<String>, pub provider: String, pub settings: Option<Value>, pub unlock_with: Option<String> }
pub struct Saved { pub outcome: Outcome, pub why: Option<String> }
```

## The browser link

`serve_browsers(true)` serves `guacara-browser` on threads of the library's own until `serve_browsers(false)` or the
provider is dropped; the four slots answer at once and never wait for a person. A question stays in `question` until
`answer_browser` or until it is withdrawn (it ran out of time, or the browser went). `browser` and `site` are what the
browser says. A browser gets logins of vaults that are unlocked at that moment: its request never unlocks one, not
even one that `unlock_with` would open. Its reads are made as the caller `guacara-browser`. `<configuration without
its extension>.browsers/` holds `app.key` (the app's own key) and `paired.json` (public ids, names, dates).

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
  placeholder keeps its reference; then `Guacara::check_instance`, the file written whole (`Settings::write_file`),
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
kind over the memory provider and a configuration file in the test's own folder.
