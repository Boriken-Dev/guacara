//! What crosses the app's kind: plain data a screen draws, never a value except where a model says so.
//!
//! An answer that is not a fault says how it ended in an [`Outcome`], with words that hold no value. A token or a
//! lease a provider hands back stays in the library: the app is told only that one is held.

use alloc::string::String;
use alloc::vec::Vec;

use guacara::Access;
use guacara::serve;
use guatiao::{FromValue, Schema, Secret, ToValue, Value};

/// How the app's instance is opened.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default, deny_unknown_fields)]
pub struct AppSettings {
    /// The configuration file to read and to write. Absent: the person's own (`%APPDATA%\guacara\guacara.cfg`,
    /// `$XDG_CONFIG_HOME/guacara/guacara.cfg`).
    pub config: Option<String>,
    /// The pipe or socket browsers reach the app at (`pipe:NAME`, `unix:PATH`). Absent: this user's own, or the one
    /// `GUACARA_LINK` names.
    pub link: Option<String>,
    /// The `guacara` command browsers and agents start. Absent: the one in `bin/` beside the app.
    pub command: Option<String>,
    /// A Chromium `--user-data-dir` whose browser alone is told of the command. Absent: every browser of this user.
    pub browser_profile: Option<String>,
}

/// Which program each browser starts for the extension.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct BrowserSetup {
    /// The `guacara` command this app came with, when it did.
    pub command: Option<String>,
    /// The browsers that were told of one.
    pub browsers: Vec<RegisteredBrowser>,
    /// What went wrong, in words.
    pub why: Option<String>,
}

/// A browser that was told what to start.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct RegisteredBrowser {
    /// Its name.
    pub browser: String,
    /// The program it starts; absent when what it was told cannot be read.
    pub program: Option<String>,
    /// Whether that program is there.
    pub works: bool,
    /// Whether it is the command this app came with.
    pub own: bool,
}

/// The browser link.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct Browsers {
    /// Whether it serves.
    pub on: bool,
    /// Why it does not, when it was asked to, or what is wrong with it.
    pub why: Option<String>,
    /// The browsers the person paired, whether or not the link is on.
    pub paired: Vec<PairedBrowser>,
    /// What waits for the person.
    pub question: Option<BrowserQuestion>,
    /// How many times a browser has asked for the app's window; it only grows while the link is on.
    pub shows: u32,
    /// How many items something other than the app wrote or removed since it started, as a browser or a machine does.
    #[map(default)]
    pub changes: u32,
}

/// A browser the person paired.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct PairedBrowser {
    /// Its key's id, which [`App::forget_browser`](crate::App::forget_browser) names it by.
    pub peer: String,
    /// What it calls itself.
    pub name: String,
    /// When, in seconds since the Unix epoch.
    pub paired_at: Option<u64>,
}

/// What a browser's question is about.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq)]
#[map(rename_all = "snake_case")]
pub enum Asked {
    /// Whether to pair it, by the code both sides show.
    Pair,
    /// Whether to give a login to a page it does not plainly belong to.
    Fill,
    /// Where to save a login brought from a page.
    Save,
    /// Something this build has no words for: refuse it.
    Unknown,
}

/// A question that waits for the person.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct BrowserQuestion {
    /// What [`App::answer_browser`](crate::App::answer_browser) names it by.
    pub id: u32,
    /// What it is about.
    pub kind: Asked,
    /// What the browser calls itself.
    pub browser: String,
    /// Of a pairing: the six digits the browser shows too.
    pub code: Option<String>,
    /// Of a login: its title.
    pub title: Option<String>,
    /// Of a login: its vault.
    pub vault: Option<String>,
    /// Of a login: the page's origin, as the browser reports it.
    pub site: Option<String>,
    /// Of a login: the first hosts it is saved for.
    #[map(default)]
    pub saved_for: Vec<String>,
    /// Of a login: how many hosts it is saved for beside those.
    #[map(default)]
    pub more_hosts: u32,
    /// Of a login: whether one of those shares the page's registered domain.
    #[map(default)]
    pub related: bool,
    /// Of a login: whether the page is plain `http`, which anyone on the way can read.
    #[map(default)]
    pub exposed: bool,
    /// The user name supplied for a save.
    pub username: Option<String>,
    /// Vaults in which a new login can be saved.
    #[map(default)]
    pub vaults: Vec<String>,
    /// Logins which can be updated, numbered after the vaults.
    #[map(default)]
    pub updates: Vec<BrowserUpdate>,
    /// The preferred new-login choice: none beside a login to update.
    pub default_choice: Option<u32>,
}

/// The displayed identity of a login the browser can update.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct BrowserUpdate {
    /// The vault's name.
    pub vault: String,
    /// The login's id.
    pub item: String,
    /// The login's title.
    pub title: String,
}

/// How a call ended, when it did not fail. The words of the library's own outcome, and `unknown` for one this build
/// does not know.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq)]
#[map(rename_all = "snake_case")]
pub enum Outcome {
    /// It was done.
    Done,
    /// No such item.
    Missing,
    /// The instance is locked.
    Locked,
    /// The instance cannot answer here, or could not be built.
    Unavailable,
    /// Not just now: try again later.
    Unreachable,
    /// Somebody else must act first; the system's window may be open.
    Waiting,
    /// Said no: a wrong secret, or the provider's rules.
    Refused,
    /// The item changed since it was read, or is there already.
    Conflict,
    /// More is needed: the answer holds a form.
    NeedsInput,
    /// Several items answer the name.
    Ambiguous,
    /// The vault at the other end of a link cannot do this at all.
    Unsupported,
    /// The vault keeps the item under a key it does not hold.
    Sealed,
    /// A word this build does not know. Not done.
    Unknown,
}

/// Whether an instance can be read now.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq)]
#[map(rename_all = "snake_case")]
pub enum State {
    /// It answers.
    Unlocked,
    /// It holds secrets and answers once unlocked.
    Locked,
    /// It cannot answer on this computer.
    Unavailable,
    /// The provider said a word this build does not know.
    Unknown,
    /// It could not be built: its settings, its provider or a secret it needs; `why` says which.
    Broken,
}

/// Where the configuration is, and what went wrong reading it.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct Config {
    /// The file read and written.
    pub path: String,
    /// Why it could not be read; while it is set nothing is written to it.
    pub problem: Option<String>,
    /// The files and folders provider libraries are loaded from, beside the providers built in.
    pub libraries: Vec<String>,
    /// Provider libraries that failed to load, each with the reason.
    pub failed: Vec<String>,
}

/// What the library can make instances of.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
pub struct Providers {
    /// Each provider the library offers, available here or not.
    pub providers: Vec<ProviderRow>,
}

/// One provider.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
pub struct ProviderRow {
    /// Its id, what an instance names.
    pub id: String,
    /// Its name for people.
    pub name: String,
    /// Whether it can run here.
    #[map(default)]
    pub available: bool,
    /// Why not.
    pub why: Option<String>,
    /// The JSON Schema of its settings, what the form of a new instance is drawn from.
    pub settings: Option<Value>,
    /// Which of its settings name a paired machine, when its vaults are another machine's.
    pub machine: Option<MachineSettings>,
    /// The name of the setting that has it make its store where there is none: on for a new instance.
    pub makes_store: Option<String>,
    /// Whether it keeps nothing and is for demonstrations.
    #[map(default)]
    pub demonstration: bool,
}

/// The settings a paired machine fills in.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
pub struct MachineSettings {
    /// The name of the setting that takes its id.
    pub id: String,
    /// The name of the one that takes the hash of its certificate, when there is one.
    pub certificate: Option<String>,
    /// The name of the setting that takes its address.
    pub address: String,
}

/// An action a provider or an item offers.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
pub struct Action {
    /// What `act` takes.
    pub name: String,
    /// Its name for people.
    pub title: Option<String>,
    /// The schema of what it takes; absent when it takes nothing.
    pub form: Option<Value>,
    /// Whether somebody else must approve it first.
    #[map(default)]
    pub needs_approval: bool,
}

/// The configured instances.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
pub struct Instances {
    /// In the order of their names.
    pub instances: Vec<InstanceRow>,
}

/// One instance as the list of instances shows it. Never a setting.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct InstanceRow {
    /// Its name, the first part of a reference.
    pub name: String,
    /// Its provider's id.
    pub provider: String,
    /// Its provider's name for people.
    pub provider_name: String,
    /// What the provider calls itself, once built.
    pub title: Option<String>,
    /// Whether it can be read now.
    pub state: State,
    /// Why it cannot, in words that hold no value.
    pub why: Option<String>,
    /// Whether unlocking takes a secret; when not, the system shows its own window.
    #[map(default)]
    pub takes_secret: bool,
    /// Whether it lists its items.
    #[map(default)]
    pub can_list: bool,
    /// Whether it keeps what it is given (writing and removing items).
    #[map(default)]
    pub can_write: bool,
    /// Whether it can be locked from here.
    #[map(default)]
    pub can_lock: bool,
    /// Whether it offers actions.
    #[map(default)]
    pub can_act: bool,
    /// Whether it keeps items in places (folders, collections): `places` answers them.
    #[map(default)]
    pub can_place: bool,
    /// Whether a write may say where an item sits.
    #[map(default)]
    pub can_write_places: bool,
    /// Seconds until it locks itself, when it does.
    pub locks_in: Option<u32>,
    /// What can be done to the instance itself now.
    #[map(default)]
    pub actions: Vec<Action>,
    /// Whether a second step of an unlock is waiting for input.
    #[map(default)]
    pub pending: bool,
    /// Whether its items are another machine's.
    #[map(default)]
    pub relays: bool,
    /// Of one whose items are another machine's: whether paired machines and programs reach them through this one.
    #[map(default)]
    pub passes_on: bool,
    /// With `passes_on`, whether they may be let sign in with its keys too.
    #[map(default)]
    pub passes_on_keys: bool,
}

/// What unlocking is given. A token for a second step is the library's to carry.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default)]
pub struct Unlocking {
    /// The secret that opens it (a master password).
    pub secret: Option<Secret<String>>,
    /// The values of the form a previous answer gave.
    pub input: Option<Value>,
}

/// How an unlock ended.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Unlocked {
    /// Done, refused, waiting, needs input, ...
    pub outcome: Outcome,
    /// Why not, in words that hold no value.
    pub why: Option<String>,
    /// With `needs_input`: the schema of what to give next.
    pub form: Option<Value>,
    /// The instance as it stands after.
    pub instance: Option<InstanceRow>,
}

/// What to list.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default)]
pub struct Listing {
    /// Loose text the provider matches against an item's id, title, public user name and hosts.
    pub query: Option<String>,
    /// Only the items in this place, as a [`PlaceRow`] or an item's [`Spot`] writes it; `/` is the top.
    pub under: Option<String>,
    /// With `under`, also the items in every place beneath it.
    pub deep: bool,
}

/// Where an item sits: as people write it and as its segments.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default, PartialEq, Eq)]
#[map(default)]
pub struct Spot {
    /// `Work/Servers`, `\/` for a slash inside a name: what a listing's `under` and a write's `places` take.
    pub text: String,
    /// The names from the top, each whole.
    pub segments: Vec<String>,
}

/// One place of an instance, for its tree.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default)]
pub struct PlaceRow {
    /// `Work/Servers`, `\/` for a slash inside a name: what a listing's `under` and a write's `places` take.
    pub text: String,
    /// The names from the top, each whole.
    pub segments: Vec<String>,
    /// Its name for people, when it is not the last segment.
    pub title: Option<String>,
    /// `folder`, `organisation`, `collection`, or a word of the provider's.
    pub kind: Option<String>,
    /// Whether an item may be put in it.
    pub writable: bool,
    /// How many items sit directly in it, when the provider says.
    pub items: Option<u32>,
}

/// The places of an instance, every one, parents before what they hold.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Places {
    /// Done, locked, unavailable, ...
    pub outcome: Outcome,
    /// Why not.
    pub why: Option<String>,
    /// Whether only a person can open it now.
    #[map(default)]
    pub needs_person: bool,
    /// The places.
    #[map(default)]
    pub places: Vec<PlaceRow>,
}

/// One field of an item: its name and what it holds, never its value.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
pub struct FieldRow {
    /// Its name within the item.
    pub name: String,
    /// `text`, `password`, `url`, `totp`, `totp_seed`, `key`, `file`, or a word of the provider's.
    pub kind: String,
    /// Whether its value is not a secret, so the app may show it.
    #[map(default)]
    pub public: bool,
    /// Whether a read that names no field reads it.
    #[map(default)]
    pub main: bool,
}

/// One item, never a value.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
pub struct Item {
    /// `secret:<instance>/<item>`: what `look`, `read_field` and `remove` take, with `#<field>` for one field.
    pub reference: String,
    /// Its id within the instance.
    pub id: String,
    /// Its name for people.
    pub title: Option<String>,
    /// The user name it signs in as, when a public field holds it.
    pub username: Option<String>,
    /// `login`, `token`, `key`, `note`, `file`, `session`, or a word of the provider's.
    pub kind: String,
    /// The hosts it is for.
    #[map(default)]
    pub hosts: Vec<String>,
    /// Where it sits; none is the top.
    #[map(default)]
    pub places: Vec<Spot>,
    /// Its fields.
    #[map(default)]
    pub fields: Vec<FieldRow>,
    /// Its revision, which a change names to replace it.
    pub revision: Option<String>,
    /// `checked_out`, or a word of the provider's.
    pub status: Option<String>,
    /// Seconds until the status ends.
    pub status_ends_in: Option<u32>,
    /// What can be done to it now.
    #[map(default)]
    pub actions: Vec<Action>,
    /// Whether this app holds a lease of it, which reads go under.
    #[map(default)]
    pub leased: bool,
    /// Whether another program made it: it is read and removed here, and changed there.
    #[map(default)]
    pub foreign: bool,
    /// Who can open it, when its vault cannot; empty when it can.
    #[map(default)]
    pub sealed_for: Vec<String>,
}

/// The items of an instance.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Items {
    /// Done, locked, unavailable, ...
    pub outcome: Outcome,
    /// Why not.
    pub why: Option<String>,
    /// Whether only a person can open it now.
    #[map(default)]
    pub needs_person: bool,
    /// Every item, ordered as the provider gave them.
    #[map(default)]
    pub items: Vec<Item>,
    /// Whether the provider had more than were taken.
    #[map(default)]
    pub more: bool,
}

/// A field that is not a secret, with its value.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
pub struct PublicField {
    /// Its name.
    pub name: String,
    /// Its value.
    pub value: String,
}

/// One item as it stands, with the values of its public fields.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Looked {
    /// Done, missing, locked, ...
    pub outcome: Outcome,
    /// Why not.
    pub why: Option<String>,
    /// Whether only a person can open it now.
    #[map(default)]
    pub needs_person: bool,
    /// The item.
    pub item: Option<Item>,
    /// The values of the fields the provider calls public, in the item's order.
    #[map(default)]
    pub public: Vec<PublicField>,
}

/// One field's value, read for the moment it is shown or copied.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Revealed {
    /// Done, missing, locked, ...
    pub outcome: Outcome,
    /// Why not.
    pub why: Option<String>,
    /// Whether only a person can open it now.
    #[map(default)]
    pub needs_person: bool,
    /// The value.
    pub value: Option<Secret<String>>,
    /// What it holds.
    pub kind: Option<String>,
    /// `base64` for bytes; absent is text.
    pub encoding: Option<String>,
    /// Seconds until it stops being good (a one-time code's).
    pub expires_in: Option<u32>,
}

/// One field to keep.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct NewField {
    /// Its name.
    pub name: String,
    /// Its value.
    pub value: Secret<String>,
    /// Whether it is not a secret.
    #[map(default)]
    pub public: bool,
    /// What it holds; absent leaves it to the provider.
    pub kind: Option<String>,
}

/// A new item, or a change to one. Fields not named stay.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default)]
pub struct Writing {
    /// The item's id; absent makes a new one.
    pub item: Option<String>,
    /// Its name for people.
    pub title: Option<String>,
    /// What it is.
    pub kind: Option<String>,
    /// Its hosts; absent leaves them, an empty list clears them.
    pub hosts: Option<Vec<String>>,
    /// Where it sits, as people write a place (`Work/Servers`); absent leaves them, an empty list is the top.
    pub places: Option<Vec<String>>,
    /// Fields to keep.
    pub fields: Vec<NewField>,
    /// Fields to take away.
    pub drop: Vec<String>,
    /// The revision being replaced; another is a conflict.
    pub expect: Option<String>,
    /// A conflict when the item is there.
    pub create_only: bool,
}

/// What removing an item checks.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default)]
pub struct Removing {
    /// The revision being removed; another is a conflict.
    pub expect: Option<String>,
}

/// How a write or a remove ended.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Written {
    /// Done, conflict, locked, ...
    pub outcome: Outcome,
    /// Why not.
    pub why: Option<String>,
    /// Whether only a person can open it now.
    #[map(default)]
    pub needs_person: bool,
    /// The item's id.
    pub item: Option<String>,
    /// Its revision after.
    pub revision: Option<String>,
}

/// An action to run. A token or a lease from an earlier answer is the library's to carry.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default)]
pub struct Acting {
    /// The item's id; absent: an action of the instance itself.
    pub item: Option<String>,
    /// The action's name.
    pub action: String,
    /// The values of its form.
    pub input: Option<Value>,
}

/// How an action ended.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Acted {
    /// Done, waiting, needs input, refused, ...
    pub outcome: Outcome,
    /// Why not.
    pub why: Option<String>,
    /// Whether only a person can open it now.
    #[map(default)]
    pub needs_person: bool,
    /// The item as it is after.
    pub item: Option<Item>,
    /// With `needs_input`: the schema of what to give next.
    pub form: Option<Value>,
    /// Whether the app now holds a lease of the item.
    #[map(default)]
    pub leased: bool,
    /// Seconds until that lease ends.
    pub lease_ends_in: Option<u32>,
}

/// What a password is made of.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
#[map(default)]
pub struct Generating {
    /// How many characters, 4 to 128.
    pub length: u32,
    /// `a` to `z`.
    pub lower: bool,
    /// `A` to `Z`.
    pub upper: bool,
    /// `0` to `9`.
    pub digits: bool,
    /// `!@#$%^&*`.
    pub symbols: bool,
}

impl Default for Generating {
    fn default() -> Self {
        Self {
            length: 20,
            lower: true,
            upper: true,
            digits: true,
            symbols: true,
        }
    }
}

/// A password made from the system's randomness.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Generated {
    /// The password.
    pub value: Secret<String>,
}

/// An instance's settings as a form shows them: every place the provider's schema marks secret holds
/// `placeholder`, and what was there stays in the file.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct InstanceForm {
    /// Its name.
    pub name: String,
    /// Its provider's id.
    pub provider: String,
    /// The provider's settings, redacted.
    pub settings: Value,
    /// What stands where a secret is kept; given back where the person left it alone.
    pub placeholder: String,
    /// The reference of the secret that unlocks it, when another instance holds it.
    pub unlock_with: Option<String>,
    /// The route its requests take, when it has one of its own.
    pub route: Option<String>,
    /// Whether paired machines and programs reach another machine's items through this one.
    #[map(default)]
    pub passes_on: bool,
    /// With `passes_on`, whether they may be let sign in with its keys too.
    #[map(default)]
    pub passes_on_keys: bool,
    /// Whether its RSA keys sign with SHA-1 for a program that asks for that.
    #[map(default)]
    pub signs_sha1: bool,
}

/// An instance to keep in the configuration file.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default)]
pub struct SavingInstance {
    /// Its name.
    pub name: String,
    /// The name it had, when it is renamed or edited; absent for a new one.
    pub previous: Option<String>,
    /// Its provider's id.
    pub provider: String,
    /// The provider's settings. A secret is a reference (`secret:<instance>/<item>#<field>`); the placeholder of
    /// [`InstanceForm`] keeps what the file holds there.
    pub settings: Option<Value>,
    /// The reference of the secret that unlocks it.
    pub unlock_with: Option<String>,
    /// The route its requests take: empty for the system's own way. Absent leaves it as it was.
    pub route: Option<String>,
    /// Whether paired machines and programs reach another machine's items through this one. Absent leaves it as it was.
    pub passes_on: Option<bool>,
    /// Whether they may be let sign in with its keys too. Absent leaves it as it was.
    pub passes_on_keys: Option<bool>,
    /// Whether its RSA keys sign with SHA-1 for a program that asks for that. Absent leaves it as it was.
    pub signs_sha1: Option<bool>,
}

/// The ways to the network a vault's requests can take.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Routes {
    /// What a route can be.
    pub kinds: Vec<RouteKindRow>,
    /// Those configured, by name.
    pub routes: Vec<RouteRow>,
    /// What stands where a secret is kept; given back where the person left it alone.
    pub placeholder: String,
}

/// One kind of route.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
pub struct RouteKindRow {
    /// Its id, what a route names.
    pub id: String,
    /// Its name for people.
    pub name: String,
    /// What it does, in a line.
    pub description: Option<String>,
    /// The JSON Schema of its settings.
    pub settings: Option<Value>,
    /// The settings that take a reference to where a secret is kept.
    #[map(default)]
    pub references: Vec<String>,
    /// Whether a vault may name it as it is, with no settings, and goes another way with it than without.
    #[map(default)]
    pub ready: bool,
}

/// One route.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct RouteRow {
    /// Its name, what a vault names.
    pub name: String,
    /// Its kind's id.
    pub kind: String,
    /// Its settings, with every secret replaced by the placeholder.
    pub settings: Value,
    /// The vaults that take it.
    #[map(default)]
    pub used_by: Vec<String>,
    /// Why it cannot be taken, when that is known with nothing sent.
    pub why: Option<String>,
}

/// A route to keep in the configuration file.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default)]
pub struct SavingRoute {
    /// Its name.
    pub name: String,
    /// The name it had, when it is renamed or edited; absent for a new one.
    pub previous: Option<String>,
    /// Its kind's id.
    pub kind: String,
    /// Its settings. The placeholder of [`Routes`] keeps what the file holds there.
    pub settings: Option<Value>,
}

/// How a change to the configuration ended.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Saved {
    /// Done, refused (the settings), conflict (the name is taken), unavailable (the file).
    pub outcome: Outcome,
    /// Why not, naming a setting and never its value.
    pub why: Option<String>,
}

/// What the app lets others use while it runs: the keys, for this computer's programs, and the machines paired with it.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct Sharing {
    /// The SSH agent.
    pub keys: Served,
    /// The listener for paired machines.
    pub machines: Served,
    /// The door other programs of this user ask at.
    pub programs: Served,
    /// Where scripts and agents with a key ask over HTTP.
    #[map(default)]
    pub web: Served,
    /// The request to put to the person now. It stays the same one until it is answered or withdrawn.
    pub question: Option<Request>,
    /// How many more wait behind it.
    pub behind: u32,
    /// How many of those are of the same program or machine.
    pub same: u32,
    /// As [`Browsers::changes`].
    #[map(default)]
    pub changes: u32,
}

/// One thing the app serves while it runs.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct Served {
    /// Whether the person turned it on.
    pub on: bool,
    /// Where it answers now: the agent's endpoint, or the address listened on. Absent while it does not.
    pub at: Option<String>,
    /// Why it does not, when it was turned on.
    pub why: Option<String>,
    /// The hash of the certificate it shows, where the address has one: what another machine is given to know it by.
    pub certificate: Option<String>,
}

/// What a request asks for.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq)]
#[map(rename_all = "snake_case")]
pub enum Wants {
    /// One signature by an SSH key.
    Sign,
    /// The value of a secret.
    Read,
    /// To add an item.
    Add,
    /// To change an item.
    Change,
    /// To remove an item.
    Remove,
    /// To be allowed at all: a program that is not known yet. [`App::allow_program`](crate::App::allow_program) says yes.
    Allow,
}

/// A request that waits for the person. Its texts are what a vault or another machine wrote: show them as such.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// What [`App::answer_request`](crate::App::answer_request) names it by.
    pub id: u32,
    /// What it asks for.
    pub wants: Wants,
    /// The paired machine that asks, by its name here.
    pub machine: Option<String>,
    /// That machine's id.
    pub machine_id: Option<String>,
    /// The program of this computer that asks, as far as it is known: by its name here, or, of one that asks to be
    /// allowed, where it runs from.
    pub program: Option<String>,
    /// The id of a program that proved one.
    pub program_id: Option<String>,
    /// Where that program runs from now, as the system says.
    pub program_path: Option<String>,
    /// Of what the one that asks passes on: the id of who asked first, as that one tells it.
    pub asked_first: Option<String>,
    /// The vault.
    pub vault: String,
    /// The item's id; empty for one that has none yet.
    pub item: String,
    /// The item's title.
    pub title: Option<String>,
    /// Of a change: the title it would have.
    pub renamed: Option<String>,
    /// Of an addition or a change: the sites it would be filled in on, when it says them, those the item does not have
    /// first: at most ten of those.
    pub sites: Option<Vec<String>>,
    /// Of an addition or a change: the kind it gives the item, when that is another than it has.
    pub becomes: Option<String>,
    /// What the item is (`key`, `login`, ...), when it could be looked up.
    pub kind: Option<String>,
    /// The fields it reads or sets; none of a read is the main one.
    #[map(default)]
    pub fields: Vec<String>,
    /// Of a change: the fields it removes.
    #[map(default)]
    pub dropped: Vec<String>,
    /// Of a read: whether it hands over a private key.
    #[map(default)]
    pub private_key: bool,
}

impl From<serve::Wants> for Wants {
    fn from(wants: serve::Wants) -> Self {
        match wants {
            serve::Wants::Sign => Self::Sign,
            serve::Wants::Read => Self::Read,
            serve::Wants::Add => Self::Add,
            serve::Wants::Change => Self::Change,
            serve::Wants::Remove => Self::Remove,
            serve::Wants::Allow => Self::Allow,
        }
    }
}

impl From<serve::Question> for Request {
    fn from(question: serve::Question) -> Self {
        Self {
            id: question.id,
            wants: question.wants.into(),
            machine: question.machine,
            machine_id: question.machine_id.map(|id| id.to_string()),
            program: question.program,
            program_id: question.program_id.map(|id| id.to_string()),
            program_path: question.program_path,
            asked_first: question.asked_first.map(|id| id.to_string()),
            vault: question.instance,
            item: question.item,
            title: question.title,
            renamed: question.renamed,
            sites: question.sites,
            becomes: question.becomes,
            kind: question.kind,
            fields: question.fields,
            dropped: question.dropped,
            private_key: question.private_key,
        }
    }
}

/// What is granted: a vault, or one item of it.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct Grant {
    /// The vault.
    pub vault: String,
    /// The item, by its id; absent is every item, now and later. One that ends with `/` is every item whose id begins so: a vault
    /// of the other machine, where `vault` is another machine's.
    pub item: Option<String>,
}

/// A key the SSH agent offers.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct OfferedKey {
    /// The vault.
    pub vault: String,
    /// The item, by its id; absent is every key of the vault.
    pub item: Option<String>,
    /// Whether the person is asked at every use.
    pub ask: bool,
}

/// What the SSH agent offers.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct SshKeys {
    /// The keys, in the order of the settings.
    pub keys: Vec<OfferedKey>,
}

/// This machine as others know it, and the machines paired with it.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct Machines {
    /// What this computer calls itself, when the system says.
    pub name: Option<String>,
    /// This machine's id. Absent until pairing or listening first makes its key.
    pub id: Option<String>,
    /// The address the settings listen on.
    pub listen: Option<String>,
    /// Whether the local network is told of this machine while it lets machines in.
    #[map(default)]
    pub announces: bool,
    /// Why it is not told, although it should be.
    pub not_announced: Option<String>,
    /// The paired machines, by name.
    pub machines: Vec<Machine>,
    /// What else the settings say about letting machines in.
    #[map(default)]
    pub serving: Serving,
}

/// The vaults that more than one way leads to.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct Ways {
    /// Each with all its ways, this computer's own first.
    pub same: Vec<SameVault>,
}

/// One vault, reached in more than one way.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct SameVault {
    /// Its ways.
    pub ways: Vec<WayTo>,
}

/// A way to a vault.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct WayTo {
    /// The instance.
    pub vault: String,
    /// The first part of the ids and places of what the vault holds there; empty for the whole instance.
    pub within: String,
}

/// How machines are let in, beside the address. Each is the library's own choice where it is absent.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default)]
pub struct Serving {
    /// The PEM file with the certificate for `wss://` and `webtransport://`.
    pub certificate: Option<String>,
    /// The PEM file with its key, when that is another file.
    pub certificate_key: Option<String>,
    /// The most machines and programs a request may have come through before the one that asks.
    pub most_through: Option<u32>,
    /// The most links at once.
    pub most_links: Option<u32>,
    /// The most of those of one machine.
    pub most_links_of_one: Option<u32>,
}

/// What a machine or a program may do with one vault or one item that no [`Access`] and no list gives.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct Beyond {
    /// The vault.
    pub vault: String,
    /// The item's id; absent for the whole vault.
    pub item: Option<String>,
    /// Use sessions, such as a browser's, and items whose vault does not say their kind, as far as it may use the others.
    pub sessions: bool,
    /// Say where an item is kept, which may share it with whoever sees that place.
    pub places: bool,
    /// Set what the vault takes beside the fields.
    pub options: bool,
    /// Read under a lease, and be told it.
    pub leases: bool,
}

/// What a machine or a program may do with all that sits in one folder or collection of a vault, whatever it may do with the rest.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct FolderGrant {
    /// The vault.
    pub vault: String,
    /// The folder, as its names from the top. What sits in one beneath it counts too, unless that one is granted by itself.
    pub folder: Vec<String>,
    /// This and no more; with [`Access::None`] the folder is kept from it.
    pub access: Access,
}

/// The machines on the local network that say they share vaults. Anybody can say so.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct Nearby {
    /// Those heard so far.
    pub machines: Vec<NearMachine>,
    /// Why nothing can be heard.
    pub why: Option<String>,
}

/// One of them, as it says of itself.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct NearMachine {
    /// What it calls itself.
    pub name: String,
    /// Where it listens, `HOST:PORT`.
    pub address: String,
}

/// A paired machine, and what it may use here.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    /// Its name here.
    pub name: String,
    /// Its id, proved by its key.
    pub id: String,
    /// Where it listens, `HOST:PORT`, when this machine asks it for something.
    pub address: Option<String>,
    /// The hash of the certificate it has there, for `wss://` and `webtransport://`. Absent in a save: as it was; empty: none.
    pub certificate: Option<String>,
    /// What it may do with every vault.
    pub access: Access,
    /// The SSH keys it may sign with besides.
    pub keys: Vec<Grant>,
    /// The secrets it may read besides.
    pub secrets: Vec<Grant>,
    /// Where it may add and change besides.
    pub write: Vec<Grant>,
    /// What is kept from it whatever else is granted: whole vaults, and single items. Absent in a save: as it was.
    pub kept_from: Option<Vec<Grant>>,
    /// What it may do with single folders. Absent in a save: as it was.
    pub folders: Option<Vec<FolderGrant>>,
    /// What it may do besides that no level includes. Absent in a save: as it was.
    pub beyond: Option<Vec<Beyond>>,
    /// Finer exceptions written in the file by hand, each as a person reads it. A save leaves them as they are.
    #[map(default)]
    pub other_rules: Vec<String>,
    /// Whether the person is asked at every use.
    pub ask: bool,
}

/// The programs of this computer that asked for the vaults open in the app.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct Programs {
    /// By name.
    pub programs: Vec<Program>,
}

/// A program of this computer, and what it may use of the vaults open in the app.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// Its name here.
    pub name: String,
    /// Its id, proved by its key.
    pub id: String,
    /// Where it ran from when the person was asked about it.
    pub path: Option<String>,
    /// What it may do with every vault. One that may do nothing, here and by the lists, was refused and is not asked
    /// about again.
    pub access: Access,
    /// The secrets it may read besides.
    pub secrets: Vec<Grant>,
    /// Where it may add and change besides.
    pub write: Vec<Grant>,
    /// What is kept from it whatever else is granted: whole vaults, and single items. Absent in a save: as it was.
    pub kept_from: Option<Vec<Grant>>,
    /// What it may do with single folders. Absent in a save: as it was.
    pub folders: Option<Vec<FolderGrant>>,
    /// What it may do besides that no level includes. Absent in a save: as it was.
    pub beyond: Option<Vec<Beyond>>,
    /// Finer exceptions written in the file by hand, each as a person reads it. A save leaves them as they are.
    #[map(default)]
    pub other_rules: Vec<String>,
    /// Whether the person is asked at every use.
    pub ask: bool,
    /// Whether it asks over HTTP with a key. A save leaves it.
    #[map(default)]
    pub by_key: bool,
    /// Whether one with a key may run the programs an agent may run here. Absent in a save: as it was.
    pub runs_programs: Option<bool>,
}

/// How scripts and agents ask over HTTP.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default)]
pub struct Web {
    /// Whether it is answered while the app runs.
    pub on: bool,
    /// Where, `HOST:PORT`.
    pub address: String,
    /// The names of this machine it answers to besides `localhost` and any address. `*` for every one.
    pub hosts: Vec<String>,
    /// The web pages that may ask, such as `https://tools.example.org`. `*` for every one.
    pub origins: Vec<String>,
}

/// A key that was made, shown this once.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct KeyMade {
    /// Done, conflict (the name is taken), refused (the name), unavailable (the file).
    pub outcome: Outcome,
    /// Why there is none.
    pub why: Option<String>,
    /// The key, kept nowhere.
    pub key: Option<Secret<String>>,
}

/// A machine to pair with.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default)]
pub struct PairingRequest {
    /// What to call it here: letters, digits, `-` and `_`, at most 64.
    pub name: String,
    /// The machine that shows a PIN, `HOST:PORT` or `CARRIER://...`. Absent: this one shows it.
    pub to: Option<String>,
    /// With `to`: the hash of the certificate it shows, for `wss://` and `webtransport://`.
    pub certificate: Option<String>,
    /// With `to`: the PIN it shows.
    pub pin: Option<Secret<String>>,
    /// What the other machine may do with every vault here.
    pub access: Access,
    /// Whether the person is asked at every use; absent, they are.
    pub ask: Option<bool>,
}

/// How far a pairing is.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq)]
#[map(rename_all = "snake_case")]
pub enum PairingStep {
    /// None was begun, or it was given up.
    None,
    /// It is being set up, or the other machine is being asked.
    Working,
    /// The PIN is to be typed at the other machine.
    Shown,
    /// The machines are paired.
    Done,
    /// It ended without a pairing.
    Failed,
}

/// The pairing that runs.
#[derive(ToValue, FromValue, Schema, Debug, Clone)]
pub struct Pairing {
    /// How far it is.
    pub step: PairingStep,
    /// The PIN to type at the other machine.
    pub pin: Option<Secret<String>>,
    /// How many seconds it still stands.
    pub ends_in: Option<u32>,
    /// Once paired: the machine's name here.
    pub name: Option<String>,
    /// Why it failed.
    pub why: Option<String>,
    /// How many PINs of this pairing a wrong guess has spent, each followed by a new one.
    #[map(default)]
    pub wrong: u32,
}

/// Which programs an agent may run with a secret.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[map(rename_all = "snake_case")]
pub enum Running {
    /// None.
    #[default]
    Never,
    /// The ones the settings name.
    Allowlist,
    /// Any.
    Any,
}

/// What agents may do through `guacara mcp`.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
pub struct Agents {
    /// What they may read.
    pub reveal: Vec<Grant>,
    /// Which programs they may run with a secret.
    pub run: Running,
    /// With `allowlist`: the programs, each as the agent names it.
    pub programs: Vec<String>,
    /// Whether they may hand over a plain value to keep.
    pub accept_values: bool,
    /// With `allowlist`: the environment variables they may set for the programs.
    #[map(default)]
    pub variables: Vec<String>,
    /// Where they may write: a whole vault, new items included, or one item.
    #[map(default)]
    pub write: Vec<Grant>,
    /// Whether they may say which sites an item is filled in on.
    #[map(default)]
    pub hosts: bool,
    /// The arguments an agent host starts `guacara` with to be served by these settings.
    #[map(default)]
    pub arguments: Vec<String>,
    /// The whole path of the `guacara` command this app came with, when it did.
    pub command: Option<String>,
}
