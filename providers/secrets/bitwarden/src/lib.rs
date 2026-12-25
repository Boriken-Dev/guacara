#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

extern crate alloc;

use core::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use guacara_api::error::{bad_value, internal};
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{FromValue, Provider, Secret, Value};
use guacara_api::{
    Answer, Host, Listed, Listing, Lock, Locking, Looked, Looking, Outcome, ProviderInfo, Read,
    Reading, SecretProvider, Stating, Unlocked, Unlocking,
};

mod cli;
mod item;
mod settings;

pub use settings::BitwardenSettings;

use cli::{Cli, Done, Fail};
use item::{Item, host_of, is_item_id, period_of};

/// The most items one page holds when the caller names no limit.
const PAGE: usize = 100;
/// The most items one page holds.
const MOST: usize = 1000;

/// What `bw status` says.
#[derive(FromValue, Debug, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
struct Status {
    status: String,
    #[map(rename = "serverUrl")]
    server_url: Option<String>,
}

/// How the instance gets a session key, besides being given the master password.
struct Auth {
    session: Option<Secret<String>>,
    password: Option<Secret<String>>,
    api_key: Option<(String, Secret<String>)>,
}

/// What changes while the instance runs: the session an unlock gave, in memory only.
#[derive(Default)]
struct State {
    session: Option<Secret<String>>,
    /// Set by `lock`: no configured credential opens the vault again until a caller unlocks it.
    locked_by_caller: bool,
    server_checked: bool,
}

/// A provider over a Bitwarden or Vaultwarden vault, through the `bw` command line, which decrypts on this host.
///
/// Built from [`BitwardenSettings`]. The vault is read as `bw` last synced it: run `bw sync` to see a change made
/// elsewhere. It offers no write.
#[derive(Provider)]
#[provider(
    SecretProvider,
    config = BitwardenSettings,
    id = "bitwarden",
    name = "Bitwarden",
    crate = ::guacara_api::guatiao
)]
pub struct Bitwarden {
    cli: Cli,
    server: Option<String>,
    auth: Auth,
    ttl: Option<u64>,
    state: Mutex<State>,
}

impl fmt::Debug for Bitwarden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bitwarden")
            .field("server", &self.server)
            .finish_non_exhaustive()
    }
}

impl TryFrom<BitwardenSettings> for Bitwarden {
    type Error = ProviderError;

    fn try_from(settings: BitwardenSettings) -> Result<Self, ProviderError> {
        if settings.program.trim().is_empty() {
            return Err(bad_value("program must name the Bitwarden CLI"));
        }
        if settings.timeout_secs == 0 {
            return Err(bad_value("timeout_secs must be at least 1"));
        }
        if settings.ttl_secs == Some(0) {
            return Err(bad_value("ttl_secs must be at least 1"));
        }
        if settings
            .data_dir
            .as_deref()
            .is_some_and(|dir| dir.trim().is_empty())
        {
            return Err(bad_value("data_dir must name a directory"));
        }
        let server = match settings.server.as_deref().map(str::trim) {
            None => None,
            Some(address) => {
                let secure = address.starts_with("https://");
                let plain = address.starts_with("http://");
                if !(secure || plain && settings.allow_http) {
                    return Err(bad_value(
                        "server must be an https address (allow_http accepts http)",
                    ));
                }
                if host_of(address).is_none() {
                    return Err(bad_value("server must name a host"));
                }
                Some(address.trim_end_matches('/').to_owned())
            }
        };
        let api_key = match (settings.client_id, settings.client_secret) {
            (None, None) => None,
            (Some(id), Some(secret)) if !id.trim().is_empty() => Some((id, secret)),
            _ => return Err(bad_value("client_id and client_secret are set together")),
        };
        if settings.session.is_some() && settings.password.is_some() {
            return Err(bad_value("set session or password, not both"));
        }
        if settings.session.is_some() && api_key.is_some() {
            return Err(bad_value(
                "an API key logs in to unlock with a password, not a session",
            ));
        }
        if settings
            .session
            .as_ref()
            .is_some_and(|session| session.expose().trim().is_empty())
        {
            return Err(bad_value("session is empty"));
        }
        Ok(Self {
            cli: Cli {
                program: settings.program,
                timeout_ms: settings.timeout_secs.saturating_mul(1000),
                data_dir: settings.data_dir,
            },
            server,
            auth: Auth {
                session: settings.session,
                password: settings.password,
                api_key,
            },
            ttl: settings.ttl_secs,
            state: Mutex::new(State::default()),
        })
    }
}

/// How a failure reads as an answer: its outcome and what is said. A garbled answer is the provider's fault.
fn outcome_of(fail: Fail) -> Result<(Outcome, String), ProviderError> {
    Ok(match fail {
        Fail::Locked => (Outcome::Locked, "the vault is locked".to_owned()),
        Fail::Refused => (
            Outcome::Refused,
            "the Bitwarden CLI did not unlock the vault; is the master password right?".to_owned(),
        ),
        Fail::Missing => (Outcome::Missing, "no such item".to_owned()),
        Fail::Unavailable(why) => (Outcome::Unavailable, why),
        Fail::Unreachable(why) => (Outcome::Unreachable, why),
        Fail::Garbled => {
            return Err(internal(
                "the Bitwarden CLI's answer is not what was expected",
            ));
        }
    })
}

/// Seconds from now to the end of the period of the code the seed makes.
fn seconds_left(seed: &str) -> u64 {
    let period = period_of(seed);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    period - now % period
}

impl Bitwarden {
    fn held(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `bw status`, with a session key when one is given.
    fn status(&self, host: &dyn Host, session: Option<&Secret<String>>) -> Result<Status, Fail> {
        let env: Vec<(&str, &str)> = session
            .map(|key| ("BW_SESSION", key.expose().as_str()))
            .into_iter()
            .collect();
        let done = self.cli.run(host, &["status"], &env)?;
        if !done.ok {
            return Err(Fail::Unreachable(
                "the Bitwarden CLI did not report its status".to_owned(),
            ));
        }
        done.json()
    }

    /// Points the CLI at the configured server when it is not, once.
    fn check_server(&self, host: &dyn Host, state: &mut State) -> Result<(), Fail> {
        let Some(server) = &self.server else {
            return Ok(());
        };
        if state.server_checked {
            return Ok(());
        }
        let report = self.status(host, None)?;
        let current = report
            .server_url
            .as_deref()
            .map(|url| url.trim_end_matches('/'));
        if current != Some(server.as_str()) {
            if report.status != "unauthenticated" {
                return Err(Fail::Unavailable(
                    "the Bitwarden CLI is logged in to another server: give this instance a data_dir of its own"
                        .to_owned(),
                ));
            }
            let set = self.cli.run(host, &["config", "server", server], &[])?;
            if !set.ok {
                return Err(Fail::Unavailable(
                    "the Bitwarden CLI refused the server address".to_owned(),
                ));
            }
        }
        state.server_checked = true;
        Ok(())
    }

    /// Logs in with the API key when the CLI is not logged in, and unlocks with `password`; keeps the session key.
    fn open_with(
        &self,
        host: &dyn Host,
        state: &mut State,
        password: &Secret<String>,
    ) -> Result<Secret<String>, Fail> {
        self.check_server(host, state)?;
        if self.status(host, None)?.status == "unauthenticated" {
            let Some((id, secret)) = &self.auth.api_key else {
                return Err(Fail::Unavailable(
                    "the Bitwarden CLI is not logged in and no client_id and client_secret are set"
                        .to_owned(),
                ));
            };
            let login = self.cli.run(
                host,
                &["login", "--apikey"],
                &[
                    ("BW_CLIENTID", id.as_str()),
                    ("BW_CLIENTSECRET", secret.expose().as_str()),
                ],
            )?;
            if !login.ok {
                return Err(Fail::Unavailable(
                    "the Bitwarden CLI did not log in with the API key".to_owned(),
                ));
            }
        }
        let done = self.cli.run(
            host,
            &["unlock", "--passwordenv", "BW_PASSWORD", "--raw"],
            &[("BW_PASSWORD", password.expose().as_str())],
        )?;
        let key = done.output.expose().trim();
        if !done.ok || key.is_empty() {
            return Err(Fail::Refused);
        }
        let session = Secret::new(key.to_owned());
        state.session = Some(session.clone());
        state.locked_by_caller = false;
        Ok(session)
    }

    /// A session key: the one an unlock gave, the one configured, or one the configured password makes.
    fn session(&self, host: &dyn Host, state: &mut State) -> Result<Secret<String>, Fail> {
        if state.locked_by_caller {
            return Err(Fail::Locked);
        }
        if let Some(session) = &state.session {
            return Ok(session.clone());
        }
        if let Some(session) = &self.auth.session {
            state.session = Some(session.clone());
            return Ok(session.clone());
        }
        match &self.auth.password {
            Some(password) => self.open_with(host, state, password),
            None => Err(Fail::Locked),
        }
    }

    /// Runs `call` with a session key. A key that lapsed is replaced once when the instance has the password to make
    /// another; otherwise the vault is locked and a caller unlocks it.
    fn with_session<T>(
        &self,
        host: &dyn Host,
        call: impl Fn(&Secret<String>) -> Result<T, Fail>,
    ) -> Result<T, Fail> {
        let mut state = self.held();
        let session = self.session(host, &mut state)?;
        match call(&session) {
            Err(Fail::Locked) => {
                state.session = None;
                if self.auth.password.is_some() && !state.locked_by_caller {
                    let fresh = self.session(host, &mut state)?;
                    call(&fresh)
                } else {
                    Err(Fail::Locked)
                }
            }
            other => other,
        }
    }

    /// What a failed call of `bw` was, from what it said and from the vault's own status.
    fn failure(&self, host: &dyn Host, done: &Done, session: &Secret<String>) -> Fail {
        if done.says("not found") {
            return Fail::Missing;
        }
        match self.status(host, Some(session)) {
            Ok(report) => match report.status.as_str() {
                "unlocked" => {
                    Fail::Unreachable("the Bitwarden CLI could not read the vault".to_owned())
                }
                "locked" => Fail::Locked,
                _ => Fail::Unavailable("the Bitwarden CLI is not logged in".to_owned()),
            },
            Err(fail) => fail,
        }
    }

    fn get_item(&self, host: &dyn Host, session: &Secret<String>, id: &str) -> Result<Item, Fail> {
        let done = self.cli.run(
            host,
            &["get", "item", id],
            &[("BW_SESSION", session.expose().as_str())],
        )?;
        if !done.ok {
            return Err(self.failure(host, &done, session));
        }
        done.json()
    }

    /// The current one-time code of an item, and the seconds it lasts.
    fn totp(
        &self,
        host: &dyn Host,
        session: &Secret<String>,
        item: &Item,
    ) -> Result<(Secret<String>, u64), Fail> {
        let done = self.cli.run(
            host,
            &["get", "totp", &item.id],
            &[("BW_SESSION", session.expose().as_str())],
        )?;
        if !done.ok {
            return Err(self.failure(host, &done, session));
        }
        let code = done.output.expose().trim();
        if code.is_empty() {
            return Err(Fail::Garbled);
        }
        Ok((
            Secret::new(code.to_owned()),
            seconds_left(item.seed().unwrap_or("")),
        ))
    }

    fn read_item(&self, host: &dyn Host, request: &Reading) -> Result<Read, Fail> {
        self.with_session(host, |session| {
            if !is_item_id(&request.item) {
                return Err(Fail::Missing);
            }
            let item = self.get_item(host, session, &request.item)?;
            let revision = item.revision.clone().unwrap_or_default();
            if request.unless_revision.as_deref() == Some(revision.as_str()) && !revision.is_empty()
            {
                let mut read =
                    Read::unchanged(revision.as_str()).with_revision(revision, None, None);
                read.ask_again_in = self.ttl;
                return Ok(read);
            }
            let names: Vec<String> = if request.fields.is_empty() {
                item.main().into_iter().collect()
            } else {
                request.fields.clone()
            };
            let mut fields = Vec::new();
            let mut ends_in: Option<u64> = None;
            for name in &names {
                if name == "totp" {
                    if item.has_totp() {
                        let (code, left) = self.totp(host, session, &item)?;
                        let mut field = guacara_api::Field::new("totp", code.expose().as_str());
                        field.kind = Some("totp".to_owned());
                        field.expires_in = Some(left);
                        ends_in = Some(ends_in.map_or(left, |sooner| sooner.min(left)));
                        fields.push(field);
                    }
                } else if let Some(field) = item.field(name) {
                    fields.push(field);
                }
            }
            let mut read = Read::of(fields).with_revision(revision, None, ends_in);
            read.ask_again_in = match (self.ttl, ends_in) {
                (Some(ttl), Some(left)) => Some(ttl.min(left)),
                (ttl, left) => ttl.or(left),
            };
            Ok(read)
        })
    }

    fn list_items(&self, host: &dyn Host, request: &Listing) -> Result<Listed, Fail> {
        let mut items: Vec<Item> = self.with_session(host, |session| {
            let done = self.cli.run(
                host,
                &["list", "items"],
                &[("BW_SESSION", session.expose().as_str())],
            )?;
            if !done.ok {
                return Err(self.failure(host, &done, session));
            }
            done.json()
        })?;
        items.sort_by(|a, b| a.id.cmp(&b.id));
        let limit = request
            .limit
            .map_or(PAGE, |limit| usize::try_from(limit).unwrap_or(MOST))
            .clamp(1, MOST);
        let mut listed = Vec::new();
        let mut next = None;
        for item in items
            .iter()
            .filter(|item| {
                request
                    .after
                    .as_deref()
                    .is_none_or(|after| item.id.as_str() > after)
            })
            .filter(|item| {
                request
                    .query
                    .as_deref()
                    .is_none_or(|query| item.holds(query))
            })
            .filter(|item| request.host.as_deref().is_none_or(|host| item.is_for(host)))
        {
            if listed.len() == limit {
                next = listed
                    .last()
                    .map(|last: &guacara_api::ItemInfo| last.id.clone());
                break;
            }
            listed.push(item.info());
        }
        Ok(Listed::of(listed, next))
    }
}

impl SecretProvider for Bitwarden {
    fn describe(&self) -> Result<ProviderInfo, ProviderError> {
        let mut info = ProviderInfo::new("Bitwarden");
        info.description = Some(
            "Items of a Bitwarden or Vaultwarden vault, read through the bw command line"
                .to_owned(),
        );
        info.can_list = true;
        info.can_look = true;
        info.can_lock = true;
        Ok(info)
    }

    fn read(&self, request: Reading, host: &dyn Host) -> Result<Value, ProviderError> {
        match self.read_item(host, &request) {
            Ok(read) => read.to_answer(),
            Err(fail) => {
                let (outcome, why) = outcome_of(fail)?;
                Read::not(outcome, why).to_answer()
            }
        }
    }

    fn state(&self, _request: Stating, host: &dyn Host) -> Result<Lock, ProviderError> {
        let mut state = self.held();
        let held = if state.locked_by_caller {
            None
        } else {
            state.session.clone().or_else(|| self.auth.session.clone())
        };
        let report = match self.status(host, held.as_ref()) {
            Ok(report) => report,
            Err(Fail::Unavailable(why) | Fail::Unreachable(why)) => {
                return Ok(Lock::unavailable(why));
            }
            Err(fail) => {
                let (_, why) = outcome_of(fail)?;
                return Ok(Lock::unavailable(why));
            }
        };
        let opened = |state: &mut State| -> Result<Lock, ProviderError> {
            let Some(password) = &self.auth.password else {
                return Ok(Lock::locked("the vault is locked", true));
            };
            if state.locked_by_caller {
                return Ok(Lock::locked("the vault was locked by a caller", true));
            }
            match self.open_with(host, state, password) {
                Ok(_) => Ok(Lock::unlocked()),
                Err(Fail::Unavailable(why) | Fail::Unreachable(why)) => Ok(Lock::unavailable(why)),
                Err(Fail::Refused) => Ok(Lock::unavailable(
                    "the configured master password does not unlock the vault",
                )),
                Err(Fail::Locked) => Ok(Lock::locked("the vault is locked", true)),
                Err(fail) => {
                    let (_, why) = outcome_of(fail)?;
                    Ok(Lock::unavailable(why))
                }
            }
        };
        match report.status.as_str() {
            "unlocked" => Ok(Lock::unlocked()),
            "locked" => {
                // A key that no longer opens the vault is forgotten.
                state.session = None;
                opened(&mut state)
            }
            "unauthenticated" => {
                if self.auth.password.is_some() && self.auth.api_key.is_some() {
                    opened(&mut state)
                } else {
                    Ok(Lock::unavailable(
                        "the Bitwarden CLI is not logged in: log in with `bw login`, or set client_id and client_secret",
                    ))
                }
            }
            _ => Ok(Lock::unavailable(
                "the Bitwarden CLI reports a status this provider does not know",
            )),
        }
    }

    fn unlock(&self, request: Unlocking, host: &dyn Host) -> Result<Value, ProviderError> {
        let Some(password) = request.secret.filter(|secret| !secret.expose().is_empty()) else {
            return Unlocked::not(Outcome::Locked, "the master password is needed").to_answer();
        };
        let mut state = self.held();
        match self.open_with(host, &mut state, &password) {
            Ok(_) => Unlocked::done(Lock::unlocked()).to_answer(),
            Err(fail) => {
                let (outcome, why) = outcome_of(fail)?;
                Unlocked::not(outcome, why).to_answer()
            }
        }
    }

    fn lock(&self, _request: Locking, host: &dyn Host) -> Result<Lock, ProviderError> {
        let mut state = self.held();
        state.session = None;
        state.locked_by_caller = true;
        // `bw lock` locks the CLI's own state, which is this instance's only when it has a directory of its own.
        if self.cli.data_dir.is_some() {
            let _ = self.cli.run(host, &["lock"], &[]);
        }
        Ok(Lock::locked("locked by the caller", true))
    }

    fn list(&self, request: Listing, host: &dyn Host) -> Result<Listed, ProviderError> {
        match self.list_items(host, &request) {
            Ok(listed) => Ok(listed),
            Err(fail) => {
                let (outcome, why) = outcome_of(fail)?;
                Ok(Listed::not(outcome, why))
            }
        }
    }

    fn look(&self, request: Looking, host: &dyn Host) -> Result<Looked, ProviderError> {
        let found = self.with_session(host, |session| {
            if !is_item_id(&request.item) {
                return Err(Fail::Missing);
            }
            self.get_item(host, session, &request.item)
        });
        match found {
            Ok(item) => Ok(Looked::of(item.info())),
            Err(fail) => {
                let (outcome, why) = outcome_of(fail)?;
                Ok(Looked::not(outcome, why))
            }
        }
    }
}
