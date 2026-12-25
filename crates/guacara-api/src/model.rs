//! What crosses the kinds: plain data, the same in every language, so a provider can be written in any of them.
//!
//! A value is always a [`Secret`]: it prints as nothing and its schema is marked sensitive. Every model grows by
//! fields that default.

use alloc::string::String;
use alloc::vec::Vec;

use guatiao::{FromValue, Schema, Secret, ToValue, Value};

/// How a call ended, when it did not fail.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[map(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Outcome {
    /// It was done: the fields were read, the item was kept, the action took effect.
    #[default]
    Done,
    /// No such item, or the item has no such field.
    Missing,
    /// The provider holds it and will answer once it is unlocked.
    Locked,
    /// The provider cannot answer on this host now, and unlocking would not change that.
    Unavailable,
    /// It was asked and somebody else must act first (an approval, a check out by another): ask again later.
    Waiting,
    /// The provider's own rules say no to this caller.
    Refused,
    /// The item changed since the revision the caller named.
    Conflict,
    /// The action needs more from the caller first: its answer holds a form and a token to go on with.
    NeedsInput,
}

/// Who asks, for what, and for how long: what a provider's own rules and a record of use are given.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Caller {
    /// Who asks: a program, a service, a person's session. Empty when the host does not say.
    pub who: String,
    /// What it is for, in the host's words.
    pub purpose: Option<String>,
    /// How many seconds the caller means to use what it gets.
    pub seconds: Option<u64>,
    /// Whether a person is there to be asked. A provider never asks; it uses this to answer `needs_person` early.
    pub attended: bool,
}

impl Caller {
    /// A caller called `who`, with nobody at the screen.
    #[must_use]
    pub fn new(who: impl Into<String>) -> Self {
        Self {
            who: who.into(),
            ..Self::default()
        }
    }
}

/// What a provider is and can do, from [`SecretProvider::describe`](crate::SecretProvider::describe).
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct ProviderInfo {
    /// Its name for people.
    pub title: String,
    /// One line on what it is.
    pub description: Option<String>,
    /// Whether `list` answers.
    pub can_list: bool,
    /// Whether `write` and `remove` work.
    pub can_write: bool,
    /// Whether it can be locked, so a host shows its state and an unlock.
    pub can_lock: bool,
    /// Whether its items may offer actions.
    pub can_act: bool,
}

impl ProviderInfo {
    /// A provider called `title` that only reads.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }
}

/// Whether a provider can be read now.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[map(rename_all = "snake_case")]
#[non_exhaustive]
pub enum LockState {
    /// It answers.
    #[default]
    Unlocked,
    /// It holds secrets and will answer once it is unlocked.
    Locked,
    /// It cannot answer on this host, and unlocking would not change that: no store is there, a program it needs
    /// is missing, nobody is logged in to it.
    Unavailable,
}

/// A provider's lock state.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Lock {
    /// Whether it answers.
    pub state: LockState,
    /// Why it does not, in words that hold no value.
    pub why: Option<String>,
    /// Whether `unlock` takes a secret (a password) from the host. A locked provider that takes none is opened
    /// outside the host (a daemon's own window), which the host can only wait for.
    pub takes_secret: bool,
    /// How many seconds from now it locks itself again, when it does.
    pub locks_in: Option<u64>,
}

impl Lock {
    /// It answers.
    #[must_use]
    pub fn unlocked() -> Self {
        Self::default()
    }

    /// It is locked, for `why`; `takes_secret` says whether the host can give it what unlocks it.
    #[must_use]
    pub fn locked(why: impl Into<String>, takes_secret: bool) -> Self {
        Self {
            state: LockState::Locked,
            why: Some(why.into()),
            takes_secret,
            locks_in: None,
        }
    }

    /// It cannot answer on this host, for `why`.
    #[must_use]
    pub fn unavailable(why: impl Into<String>) -> Self {
        Self {
            state: LockState::Unavailable,
            why: Some(why.into()),
            takes_secret: false,
            locks_in: None,
        }
    }
}

/// What `unlock` is given.
#[derive(ToValue, FromValue, Schema, Debug, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Unlocking {
    /// What unlocks it (a password); absent for a provider that takes none.
    pub secret: Option<Secret<String>>,
    /// Who asks.
    pub caller: Caller,
}

/// One field of an item, with its value.
#[derive(ToValue, FromValue, Schema, Debug)]
#[non_exhaustive]
pub struct Field {
    /// Its name within the item (`password`, `username`, `totp`, a custom name).
    pub name: String,
    /// Its value, as text.
    pub value: Secret<String>,
}

impl Field {
    /// The field `name` holding `value`.
    #[must_use]
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: Secret::new(value.into()),
        }
    }
}

/// What a field is, without its value.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct FieldInfo {
    /// Its name within the item.
    pub name: String,
    /// What it holds, as an open word: `text`, `password`, `url`, `totp` (a code that changes), `key` (a private
    /// key), `file`.
    pub kind: String,
    /// Whether its value is a secret. A user name or an address is not; a host may show those.
    pub secret: bool,
}

impl FieldInfo {
    /// A field called `name` of `kind`; `secret` says whether its value is one.
    #[must_use]
    pub fn new(name: impl Into<String>, kind: impl Into<String>, secret: bool) -> Self {
        Self {
            name: name.into(),
            kind: kind.into(),
            secret,
        }
    }
}

/// Something that can be done to an item now, as data a host builds a button and a form from.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct ActionInfo {
    /// Its name, what `act` takes: `check_out`, `check_in`, `request`, or a word of the provider's.
    pub name: String,
    /// Its name for people.
    pub title: Option<String>,
    /// The schema of what it takes (a reason, a ticket, how long); absent when it takes nothing.
    pub form: Option<Value>,
    /// Whether somebody else must act before it takes effect, so its answer is waiting.
    pub needs_approval: bool,
}

/// What an item is and how it stands, without any value.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct ItemInfo {
    /// What the provider calls it: what a reference and every request name. Stable for as long as the item is.
    pub id: String,
    /// Its name for people.
    pub title: Option<String>,
    /// What it is, as an open word: `login`, `token`, `key`, `note`, `file`.
    pub kind: String,
    /// Its fields.
    pub fields: Vec<FieldInfo>,
    /// The hosts or addresses it is for, as the provider holds them.
    pub hosts: Vec<String>,
    /// The provider's revision of it, when it keeps one: what a write's `expect` names.
    pub revision: Option<String>,
    /// How it stands, in the provider's own word (`checked_out`, `requested`, `expired`); absent when it only is.
    pub status: Option<String>,
    /// How many seconds from now that standing ends (a check out that runs out).
    pub status_ends_in: Option<u64>,
    /// What can be done to it now.
    pub actions: Vec<ActionInfo>,
    /// Whether another program made it: an entry of a store this provider shares.
    pub foreign: bool,
}

impl ItemInfo {
    /// An item called `id` of `kind`.
    #[must_use]
    pub fn new(id: impl Into<String>, kind: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            ..Self::default()
        }
    }
}

/// What `list` is asked.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Listing {
    /// Text an item's id, title or host should hold; absent for every item.
    pub query: Option<String>,
    /// Where the page before ended, from [`Listed::next`].
    pub after: Option<String>,
    /// The most items wanted; absent leaves it to the provider.
    pub limit: Option<u32>,
    /// Who asks.
    pub caller: Caller,
}

/// A page of items.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Listed {
    /// How the call ended: done, locked, unavailable or refused.
    pub outcome: Outcome,
    /// Why it was not done, in words that hold no value.
    pub why: Option<String>,
    /// The items.
    pub items: Vec<ItemInfo>,
    /// What to pass as `after` for the next page; absent at the end.
    pub next: Option<String>,
}

/// What `read` is asked.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Reading {
    /// The item, by its id.
    pub item: String,
    /// The fields wanted; none asks for the ones the provider gives by default.
    pub fields: Vec<String>,
    /// Who asks.
    pub caller: Caller,
}

/// What a read answered.
#[derive(ToValue, FromValue, Schema, Debug, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Read {
    /// How the call ended. Fields are present only when it is done.
    pub outcome: Outcome,
    /// Why it was not done, in words that hold no value.
    pub why: Option<String>,
    /// The fields, in the order asked.
    pub fields: Vec<Field>,
    /// The provider's revision of the item, when it keeps one.
    pub revision: Option<String>,
    /// How many seconds from now the values stop being good (a token's end, a check out's): a host keeps them no
    /// longer.
    pub expires_in: Option<u64>,
    /// How many seconds from now it is worth asking again, as a hint: the values may have changed by then.
    pub ask_again_in: Option<u64>,
    /// Whether a person must act before this can be done (an unlock, an approval).
    pub needs_person: bool,
}

impl Read {
    /// These fields, read.
    #[must_use]
    pub fn of(fields: Vec<Field>) -> Self {
        Self {
            fields,
            ..Self::default()
        }
    }

    /// Not done, for `why`.
    #[must_use]
    pub fn not(outcome: Outcome, why: impl Into<String>) -> Self {
        Self {
            outcome,
            why: Some(why.into()),
            ..Self::default()
        }
    }
}

/// What `write` is asked.
#[derive(ToValue, FromValue, Schema, Debug, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Writing {
    /// The item, by its id; made when it is not there.
    pub item: String,
    /// The fields to keep. A field of the item that is not named stays as it is.
    pub fields: Vec<Field>,
    /// The revision this replaces, as a read answered it: a provider holding another answers conflict, so an older
    /// value never replaces a newer one. Absent writes without a check.
    pub expect: Option<String>,
    /// Who asks.
    pub caller: Caller,
}

/// What `remove` is asked.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Removing {
    /// The item, by its id.
    pub item: String,
    /// The revision to remove, checked as a write's is.
    pub expect: Option<String>,
    /// Who asks.
    pub caller: Caller,
}

/// What a write or a removal left.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Written {
    /// How the call ended.
    pub outcome: Outcome,
    /// Why it was not done, in words that hold no value.
    pub why: Option<String>,
    /// The revision the provider now holds, when it keeps one.
    pub revision: Option<String>,
}

/// What `act` is asked.
#[derive(ToValue, FromValue, Schema, Debug, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Acting {
    /// The item, by its id.
    pub item: String,
    /// The action, by the name its listing gave.
    pub action: String,
    /// What the action's form asked for.
    #[schema(sensitive)]
    pub input: Option<Value>,
    /// The token of an answer that needed input, to go on from there.
    pub token: Option<String>,
    /// Who asks.
    pub caller: Caller,
}

/// What an action left.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Acted {
    /// How the call ended: waiting when somebody else must act first.
    pub outcome: Outcome,
    /// Why it was not done, in words that hold no value.
    pub why: Option<String>,
    /// The item as it stands after, with the actions open on it now.
    pub item: Option<ItemInfo>,
    /// When it needs input: the schema of what to give.
    pub form: Option<Value>,
    /// When it needs input: what to pass back with it.
    pub token: Option<String>,
}

/// A variable of a program's environment.
#[derive(ToValue, FromValue, Schema, Debug)]
#[non_exhaustive]
pub struct EnvVar {
    /// Its name.
    pub name: String,
    /// Its value, which may be a secret (a session's key).
    pub value: Secret<String>,
}

impl EnvVar {
    /// The variable `name` set to `value`.
    #[must_use]
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: Secret::new(value.into()),
        }
    }
}

/// A program for [`Host::run`](crate::Host::run).
#[derive(ToValue, FromValue, Schema, Debug, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Run {
    /// The program: a name the host looks for, or a path.
    pub program: String,
    /// Its arguments, as words. Never a secret: every local user can read a command line.
    pub args: Vec<String>,
    /// Its whole environment beyond what the host must add to start it.
    pub env: Vec<EnvVar>,
    /// What it reads on its standard input.
    pub input: Option<Secret<String>>,
    /// The longest it may run, in milliseconds; absent leaves it to the host.
    pub timeout_ms: Option<u64>,
}

impl Run {
    /// `program` with `args`, an empty environment and no input.
    #[must_use]
    pub fn new(program: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            program: program.into(),
            args,
            ..Self::default()
        }
    }
}

/// What a program left.
#[derive(ToValue, FromValue, Schema, Debug, Default)]
#[map(default)]
#[non_exhaustive]
pub struct Ran {
    /// Its exit status; absent when it was stopped (a signal, the time limit).
    pub status: Option<i32>,
    /// What it wrote on its standard output, which may hold secrets.
    pub output: Secret<String>,
    /// What it wrote on its standard error.
    pub error: Secret<String>,
}
