//! What crosses the link, as Guatiao models: one [`Request`] on a stream of its own, and one [`Answer`] back.

use alloc::string::String;
use alloc::vec::Vec;

use guatiao::{FromValue, Schema, Secret, ToValue};

/// The protocol of a stream that carries one [`Request`] and one [`Answer`]. Granted to a paired browser only.
pub const LOGINS: &str = "guacara-logins/1";

/// The protocol of a stream that carries one [`Pairing`] and, once the person has decided, one [`Answer`]. The only
/// one a browser that is not paired may open.
pub const PAIR: &str = "guacara-pair/1";

/// The protocol of a stream that carries one [`Who`] and one [`Answer`] with the app's id and name. Any program of this
/// user may open it: it is how a browser finds the apps it can be paired with.
pub const WHO: &str = "guacara-who/1";

/// The longest message either side takes.
pub const MAX_MESSAGE: usize = 256 * 1024;

/// The most logins one answer names.
pub const MAX_LOGINS: usize = 50;

/// What a paired browser may ask. There is no request for the vault, for a list without a site or for an item's other
/// fields.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
#[map(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Whether any vault is open.
    Status {},
    /// The logins that match a site: what they are called, never a secret.
    Logins {
        /// The origin of the tab, as the browser reports it.
        url: String,
    },
    /// One login's values, after the person's click.
    Fill {
        /// The origin of the tab, as the browser reports it.
        url: String,
        /// The login, as [`Login::item`] named it.
        item: String,
        /// The values the page has fields for; nothing else is answered.
        want: Vec<Want>,
    },
    /// Bring the app's window forward, for a person who has something to unlock there.
    Show {},
    /// Save a login from the tab, with the person's approval in the app.
    Save {
        /// The origin of the tab, as the browser reports it.
        url: String,
        /// The user name typed in the page, if any.
        username: Option<String>,
        /// The password typed in the page.
        password: Secret<String>,
    },
}

/// A value of a login.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq)]
#[map(rename_all = "snake_case")]
pub enum Want {
    /// The user name.
    Username,
    /// The password.
    Password,
    /// The one-time code of this moment.
    Code,
}

/// A browser that asks to be paired.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct Pairing {
    /// What it calls itself. A claim, shown to the person as one.
    pub name: String,
}

/// Asks an app what it is called.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct Who {}

/// How a request ended.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
#[map(rename_all = "snake_case")]
pub enum Outcome {
    /// It was done.
    Done,
    /// This browser is not paired, or no longer.
    Unpaired,
    /// No vault is open, or the login's is not.
    Locked,
    /// The login is not there.
    Missing,
    /// The person, or a rule, said no.
    Refused,
    /// Nobody answered in the app in time.
    TimedOut,
    /// The app is asking the person something else.
    Busy,
    /// It could not be done; `why` says what went wrong.
    Failed,
    /// The app does not run, or its browser link is off. Said by the relay.
    NotRunning,
    /// What answered is not the app this browser was paired with. Said by the relay.
    OtherApp,
    /// A word this build does not know. Not done.
    #[map(other)]
    Unknown(String),
}

/// The answer to a [`Request`] or a [`Pairing`].
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq)]
pub struct Answer {
    /// How it ended.
    pub outcome: Outcome,
    /// Why, for a person. Never a value.
    pub why: Option<String>,
    /// Vaults that are locked beside the open ones: a login may be missing for that reason.
    #[map(default)]
    pub locked_vaults: u32,
    /// The logins that match.
    #[map(default)]
    pub logins: Vec<Login>,
    /// The values to fill.
    pub filled: Option<Filled>,
    /// The app's own id, to a [`Who`] and once paired: what the browser holds the next link to.
    pub app: Option<String>,
    /// What the app is called, beside `app`.
    pub name: Option<String>,
}

impl Answer {
    /// An answer that is done and says nothing more.
    #[must_use]
    pub fn done() -> Self {
        Self::of(Outcome::Done, None)
    }

    /// An answer that is not done, and why.
    #[must_use]
    pub fn not(outcome: Outcome, why: impl Into<String>) -> Self {
        Self::of(outcome, Some(why.into()))
    }

    fn of(outcome: Outcome, why: Option<String>) -> Self {
        Self {
            outcome,
            why,
            locked_vaults: 0,
            logins: Vec::new(),
            filled: None,
            app: None,
            name: None,
        }
    }
}

/// An answer that is not done, small enough to be an error on the way to one.
#[derive(Debug)]
pub struct Refusal(pub(crate) Outcome, pub(crate) String);

impl Refusal {
    /// One that ended so, and why: never with a value.
    pub fn new(outcome: Outcome, why: impl Into<String>) -> Self {
        Self(outcome, why.into())
    }
}

impl From<Refusal> for Answer {
    fn from(Refusal(outcome, why): Refusal) -> Self {
        Self::not(outcome, why)
    }
}

/// A login that matches a site: what a person tells it by.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct Login {
    /// What [`Request::Fill`] names it by.
    pub item: String,
    /// The vault it is in.
    pub vault: String,
    /// Its title, or its id where it has none.
    pub title: String,
    /// Its user name, where the item keeps it as public.
    pub username: Option<String>,
    /// How well it matches.
    pub matched: Match,
    /// The host it is saved for, where that is not the page's.
    pub saved_for: Option<String>,
    /// Whether the app will ask the person before it gives this one to this page.
    pub asks: bool,
    /// Whether it has a one-time code.
    pub has_code: bool,
}

/// How a login matches a site.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq)]
#[map(rename_all = "snake_case")]
pub enum Match {
    /// It is saved for this very host.
    Exact,
    /// It is saved for another host of the same registered domain, or another port of this one.
    OtherHost,
}

/// The values of one login that were asked for and are there.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Default)]
#[map(default)]
pub struct Filled {
    /// The user name.
    pub username: Option<Secret<String>>,
    /// The password.
    pub password: Option<Secret<String>>,
    /// The one-time code.
    pub code: Option<Secret<String>>,
    /// Seconds the code still has.
    pub code_ends_in: Option<u32>,
}
