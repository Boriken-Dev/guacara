//! What a browser is answered: which logins fit a page, what a login gives it and where one is saved. The desktop app
//! decides with it for the browsers paired with it, and the extension for the vaults it keeps itself.

use alloc::borrow::ToOwned;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use std::sync::{Mutex, PoisonError};

use guacara_api::question::{MAX_LISTED, MAX_TEXT, first_few, plain};
use guacara_api::{ItemInfo, Looked, Read, Reference, Writing};
use guatiao::{FromValue, Schema, ToValue};

use crate::login;
use crate::message::{Answer, Filled, Login, MAX_LOGINS, Match, Outcome, Refusal, Request, Want};
use crate::site::{Fit, Site, judge};

/// The most characters of a browser's name.
pub(crate) const MAX_NAME: usize = 60;
/// The most characters of a page's origin: a scheme, the longest host name and a port.
const MAX_SITE: usize = 270;

/// How many vaults answer now, and how many are locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Standing {
    /// Vaults that are open.
    pub open: u32,
    /// Vaults that are locked.
    pub locked: u32,
}

/// The vaults a browser is answered from, as the program holds them. No call here may ask a person or unlock anything: a vault
/// that is locked answers locked.
pub trait Vaults: Send + Sync {
    /// How many vaults are open, and how many locked.
    fn standing(&self) -> Standing;

    /// Every item of every open vault, each with the vault's name. Never a value.
    fn items(&self) -> Vec<(String, ItemInfo)>;

    /// One item.
    fn look(&self, vault: &str, item: &str) -> Looked;

    /// Some of one item's fields.
    fn read(&self, vault: &str, item: &str, fields: Vec<String>) -> Read;

    /// The names of open, writable vaults.
    fn writable(&self) -> Vec<String> {
        Vec::new()
    }

    /// Writes to an open, writable vault, checking both again before writing.
    fn write(&self, _vault: &str, _writing: Writing) -> guacara_api::Outcome {
        guacara_api::Outcome::Refused
    }
}

/// What the person is asked. What comes from an item or the browser is made fit for one line of a question
/// ([`guacara_api::question`]).
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
#[map(tag = "ask", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Subject {
    /// Whether to pair a browser. The code is the one the browser shows.
    Pair {
        /// What the browser calls itself.
        browser: String,
        /// Six digits, both sides'.
        code: String,
    },
    /// Whether to give a login to a page it does not plainly belong to.
    Fill {
        /// The paired browser.
        browser: String,
        /// The login's title.
        title: String,
        /// The vault it is in.
        vault: String,
        /// The page, as the browser reports it.
        site: String,
        /// The first hosts the login is saved for, at most [`MAX_LISTED`](guacara_api::question::MAX_LISTED).
        saved_for: Vec<String>,
        /// How many more there are.
        more_hosts: u32,
        /// Whether one of those is of the page's registered domain.
        related: bool,
        /// Whether the page is plain `http`, which anyone on the way can read.
        exposed: bool,
    },
    /// Where to save a login brought from a page.
    Save {
        /// What the paired browser calls itself.
        browser: String,
        /// The page, as the browser reports it.
        site: String,
        /// The user name, when there is one.
        username: Option<String>,
        /// Open, writable vaults, in choice order.
        vaults: Vec<String>,
        /// Logins offered after the vault choices.
        updates: Vec<UpdateLogin>,
        /// The preferred new-login choice: none beside a login to update.
        default_choice: Option<u32>,
    },
}

/// A login that can be updated, as shown to the person.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct UpdateLogin {
    /// The vault's name.
    pub vault: String,
    /// The item's id.
    pub item: String,
    /// The item's title.
    pub title: String,
}

/// How a question ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Verdict {
    /// The person said yes.
    Yes,
    /// The zero-based save choice.
    Save(u32),
    /// The person said no.
    No,
    /// Nobody answered in time.
    TimedOut,
    /// Another question is waiting.
    Busy,
    /// Whoever asked has gone, or the link was turned off.
    Gone,
}

/// The person at the screen, for one request.
pub trait Person {
    /// Asks and waits for the answer: only [`Verdict::Yes`] and [`Verdict::Save`] are one to go on with.
    ///
    /// # Errors
    ///
    /// What the browser is answered when the person did not say yes.
    fn ask(&self, subject: Subject) -> Result<Verdict, Refusal>;

    /// Whether the browser may still be answered: asked again after a question, which may have taken a while.
    ///
    /// # Errors
    ///
    /// What the browser is answered when it may not.
    fn allows(&self) -> Result<(), Refusal> {
        Ok(())
    }
}

/// Answers browsers' requests from some vaults.
pub struct Desk {
    vaults: Arc<dyn Vaults>,
    last_vault: Mutex<Option<String>>,
}

impl fmt::Debug for Desk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Desk").finish_non_exhaustive()
    }
}

impl Desk {
    /// One over `vaults`.
    #[must_use]
    pub fn new(vaults: Arc<dyn Vaults>) -> Self {
        Self {
            vaults,
            last_vault: Mutex::default(),
        }
    }

    /// Answers one request of the browser that calls itself `browser`. [`Request::Show`] is the program's own: here it
    /// is done and nothing more.
    pub fn answer(&self, browser: &str, request: &Request, person: &dyn Person) -> Answer {
        match request {
            Request::Status {} => {
                let standing = self.vaults.standing();
                let mut answer = if standing.open == 0 {
                    locked()
                } else {
                    Answer::done()
                };
                answer.locked_vaults = standing.locked;
                answer
            }
            Request::Show {} => Answer::done(),
            Request::Logins { url } => self.logins(url),
            Request::Fill { url, item, want } => self.fill(browser, url, item, want, person),
            Request::Save {
                url,
                username,
                password,
            } => self
                .save(browser, url, username.as_deref(), password, person)
                .map_or_else(Answer::from, |()| Answer::done()),
        }
    }

    fn logins(&self, url: &str) -> Answer {
        let Some(site) = Site::parse(url) else {
            return not_a_page();
        };
        let standing = self.vaults.standing();
        if standing.open == 0 {
            let mut answer = locked();
            answer.locked_vaults = standing.locked;
            return answer;
        }
        let mut found: Vec<(Login, ItemInfo)> = self
            .vaults
            .items()
            .into_iter()
            .filter(|(_, item)| item.kind == login::KIND)
            .filter_map(|(vault, item)| Some((describe(&site, vault, &item)?, item)))
            .collect();
        found.sort_by(|(a, _), (b, _)| {
            (a.matched == Match::OtherHost, a.title.to_lowercase())
                .cmp(&(b.matched == Match::OtherHost, b.title.to_lowercase()))
        });
        found.truncate(MAX_LOGINS);
        let mut answer = Answer::done();
        answer.locked_vaults = standing.locked;
        answer.logins = found
            .into_iter()
            .map(|(mut login, item)| {
                login.username = self
                    .public_username(&login.vault, &item)
                    .map(|username| plain(&username, MAX_TEXT));
                login
            })
            .collect();
        answer
    }

    /// The user name, when the item keeps it as public.
    fn public_username(&self, vault: &str, item: &ItemInfo) -> Option<String> {
        if let Some(username) = &item.username {
            return Some(username.clone());
        }
        let field = login::username(item).filter(|field| field.public)?;
        let read = self.vaults.read(vault, &item.id, vec![field.name.clone()]);
        let value = read.fields.into_iter().find(|f| f.name == field.name)?;
        // The read says public too, or it is not shown.
        (read.outcome.is_done() && value.public && value.encoding.is_none())
            .then(|| value.value.expose().to_owned())
    }

    fn fill(
        &self,
        browser: &str,
        url: &str,
        item: &str,
        want: &[Want],
        person: &dyn Person,
    ) -> Answer {
        let Some(site) = Site::parse(url) else {
            return not_a_page();
        };
        let Some((vault, id)) = item
            .parse::<Reference>()
            .ok()
            .filter(|reference| reference.field().is_none())
            .map(|r| (r.instance().to_owned(), r.item().to_owned()))
        else {
            return Answer::not(Outcome::Missing, "no such login");
        };
        let looked = self.vaults.look(&vault, &id);
        let Some(info) = looked.item.filter(|_| looked.outcome.is_done()) else {
            return ended(&looked.outcome);
        };
        if !info.has_id(&id) {
            tracing::warn!(
                vault,
                asked = id,
                stored = info.id,
                "not given: the id asked for does not match the stored one"
            );
            return Answer::not(Outcome::Missing, "no such login");
        }
        if info.kind != login::KIND {
            return Answer::not(Outcome::Refused, "that is not a login");
        }
        let judged = judge(&site, info.hosts.iter().map(String::as_str));
        if judged.asks() {
            let (saved_for, more_hosts) = first_few(&info.hosts, MAX_LISTED, MAX_TEXT);
            let subject = Subject::Fill {
                browser: plain(browser, MAX_NAME),
                title: title(&info),
                vault: plain(&vault, MAX_TEXT),
                site: plain(&site.to_string(), MAX_SITE),
                saved_for,
                more_hosts,
                related: judged.fit.is_some(),
                exposed: judged.exposed,
            };
            if let Err(refusal) = person.ask(subject) {
                return refusal.into();
            }
            // The person may have taken a while, and may have removed this browser meanwhile.
            if let Err(refusal) = person.allows() {
                return refusal.into();
            }
        }
        self.values(&vault, &info, want)
    }

    fn values(&self, vault: &str, info: &ItemInfo, want: &[Want]) -> Answer {
        let pick = |wanted: Want| {
            let field = match wanted {
                Want::Username => login::username(info),
                Want::Password => login::password(info),
                Want::Code => login::code(info),
            };
            field
                .filter(|_| want.contains(&wanted))
                .map(|field| field.name.clone())
        };
        let username = pick(Want::Username);
        let password = pick(Want::Password);
        let code = pick(Want::Code);
        let fields: Vec<String> = [&username, &password, &code]
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        if fields.is_empty() {
            return Answer::not(Outcome::Missing, "the login has nothing this page asks for");
        }
        let read = self.vaults.read(vault, &info.id, fields);
        if !read.outcome.is_done() {
            return ended(&read.outcome);
        }
        let mut filled = Filled::default();
        for field in read.fields {
            let name = Some(&field.name);
            if name == username.as_ref() {
                filled.username = Some(field.value);
            } else if name == password.as_ref() {
                filled.password = Some(field.value);
            } else if name == code.as_ref() {
                filled.code_ends_in = field
                    .expires_in
                    .map(|left| u32::try_from(left).unwrap_or(u32::MAX));
                filled.code = Some(field.value);
            }
        }
        let mut answer = Answer::done();
        answer.filled = Some(filled);
        answer
    }
}

fn title(item: &ItemInfo) -> String {
    plain(item.title.as_deref().unwrap_or(&item.id), MAX_TEXT)
}

/// The login as the browser is told of it, when it has anything to do with the page.
fn describe(site: &Site, vault: String, item: &ItemInfo) -> Option<Login> {
    let judged = judge(site, item.hosts.iter().map(String::as_str));
    let asks = judged.asks();
    let (matched, saved_for) = match judged.fit? {
        Fit::Here => (Match::Exact, None),
        Fit::Elsewhere(host) => (Match::OtherHost, Some(plain(&host, MAX_TEXT))),
    };
    Some(Login {
        item: Reference::new(&vault, &item.id).ok()?.to_string(),
        vault,
        title: title(item),
        username: None,
        matched,
        saved_for,
        asks,
        has_code: login::code(item).is_some(),
    })
}

fn locked() -> Answer {
    Answer::not(Outcome::Locked, "no vault is open in Guácara")
}

fn not_a_page() -> Answer {
    Answer::not(Outcome::Refused, "only web pages can be filled")
}

/// What a vault's refusal is to a browser. The provider's own words stay in the app.
fn ended(outcome: &guacara_api::Outcome) -> Answer {
    use guacara_api::Outcome as O;
    match outcome {
        O::Locked | O::Waiting => Answer::not(Outcome::Locked, "that vault is locked"),
        O::Missing | O::Ambiguous => Answer::not(Outcome::Missing, "no such login"),
        O::Refused => Answer::not(Outcome::Refused, "the vault refused"),
        _ => Answer::not(Outcome::Failed, "the vault could not answer"),
    }
}

#[path = "save.rs"]
mod save;
