//! A stand-in for the host running `bw`: a vault in memory that answers what `bw` prints, as a process would see its
//! environment. No real `bw` is run and no script file is written.
#![allow(
    dead_code,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use guacara_api::error::internal;
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{Secret, Value};
use guacara_api::testing::PROGRAM_SECRET;
use guacara_api::{
    Acting, Answer, Host, Listed, Listing, Lock, Locking, Looked, Looking, ProviderInfo, Ran,
    Reading, Removing, Run, SecretProvider, Stating, Unlocking, Writing, Written,
};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

pub const SESSION: &str = "planted-session-0451";
pub const MASTER: &str = "planted-master-0451";
pub const CLIENT_SECRET: &str = "planted-client-secret-0451";
pub const ITEM_PASSWORD: &str = "planted-item-password-0451";
pub const ITEM_NOTE: &str = "planted-item-note-0451";
pub const CUSTOM: &str = "planted-custom-0451";
pub const SEED: &str = "JBSWY3DPEHPK3PXP";
pub const AMBIENT: &str = "ambient-session-0451";
pub const ALL: [&str; 7] = [
    SESSION,
    MASTER,
    CLIENT_SECRET,
    ITEM_PASSWORD,
    ITEM_NOTE,
    CUSTOM,
    SEED,
];

pub const FORGE: &str = "6b1e4f2a-0000-4000-8000-000000000001";
pub const BARE: &str = "6b1e4f2a-0000-4000-8000-000000000002";
pub const NOTE: &str = "6b1e4f2a-0000-4000-8000-000000000003";
pub const TWIN_A: &str = "6b1e4f2a-0000-4000-8000-000000000004";
pub const TWIN_B: &str = "6b1e4f2a-0000-4000-8000-000000000005";
pub const ABSENT: &str = "6b1e4f2a-0000-4000-8000-0000000000ff";
pub const REVISION: &str = "2026-12-26T01:02:03.000Z";

/// How the stand-in misbehaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Works,
    /// The program does not start.
    Dead,
    /// The program is stopped for taking too long.
    TimesOut,
    /// The program succeeds and prints what is no JSON.
    Garbage,
}

struct Vault {
    server: Option<String>,
    logged_in: bool,
    valid_sessions: BTreeSet<String>,
    issued: u32,
    mode: Mode,
    /// What a process the host starts has in its environment before the call's own.
    ambient: BTreeMap<String, String>,
    /// Every call: its arguments.
    calls: Vec<Vec<String>>,
    /// Every call: the names of the variables it ran with.
    names: Vec<Vec<String>>,
    /// Every value any call carried in a variable.
    carried: Vec<String>,
    /// Every `BW_SESSION` a call ran with.
    sessions: Vec<String>,
}

pub struct FakeBw {
    vault: Mutex<Vault>,
}

fn quoted(text: &str) -> String {
    json::to_string(&Value::from(text), Presentation::new()).expect("a string is JSON")
}

fn optional(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), quoted)
}

/// One item of the vault as `bw` prints it.
fn item_json(
    id: &str,
    name: &str,
    kind: u32,
    notes: Option<&str>,
    login: Option<String>,
    custom: &[(&str, &str)],
) -> String {
    let fields: Vec<String> = custom
        .iter()
        .map(|(n, v)| {
            format!(
                "{{\"name\":{},\"value\":{},\"type\":0}}",
                quoted(n),
                quoted(v)
            )
        })
        .collect();
    format!(
        "{{\"id\":{},\"name\":{},\"type\":{kind},\"notes\":{},\"revisionDate\":{},\"login\":{},\"fields\":[{}],\"favorite\":false}}",
        quoted(id),
        quoted(name),
        optional(notes),
        quoted(REVISION),
        login.unwrap_or_else(|| "null".to_owned()),
        fields.join(",")
    )
}

fn login_json(
    username: Option<&str>,
    password: Option<&str>,
    totp: Option<&str>,
    uris: &[&str],
) -> String {
    let uris: Vec<String> = uris
        .iter()
        .map(|uri| format!("{{\"match\":null,\"uri\":{}}}", quoted(uri)))
        .collect();
    format!(
        "{{\"username\":{},\"password\":{},\"totp\":{},\"uris\":[{}]}}",
        optional(username),
        optional(password),
        optional(totp),
        uris.join(",")
    )
}

/// The items the vault holds, by id.
fn items() -> Vec<(&'static str, String)> {
    vec![
        (
            FORGE,
            item_json(
                FORGE,
                "forge",
                1,
                Some(ITEM_NOTE),
                Some(login_json(
                    Some("bot"),
                    Some(ITEM_PASSWORD),
                    Some(SEED),
                    &[
                        "https://Forge.Example/login",
                        "https://user@git.forge.example:8443/x?y#z",
                    ],
                )),
                &[("Token", CUSTOM)],
            ),
        ),
        (
            BARE,
            item_json(
                BARE,
                "bare",
                1,
                None,
                Some(login_json(None, Some("bare-password"), None, &[])),
                &[],
            ),
        ),
        (
            NOTE,
            item_json(NOTE, "a note", 2, Some("only a note"), None, &[]),
        ),
        (
            TWIN_A,
            item_json(
                TWIN_A,
                "twin",
                1,
                None,
                Some(login_json(
                    Some("a"),
                    Some("twin-a"),
                    None,
                    &["https://twin.example"],
                )),
                &[],
            ),
        ),
        (
            TWIN_B,
            item_json(
                TWIN_B,
                "twin",
                1,
                None,
                Some(login_json(
                    Some("b"),
                    Some("twin-b"),
                    None,
                    &["https://twin.example.org"],
                )),
                &[],
            ),
        ),
    ]
}

fn answer(ok: bool, stdout: &str, stderr: &str) -> Result<Value, ProviderError> {
    let mut ran = Ran::default();
    ran.status = Some(i32::from(!ok));
    ran.output = Secret::new(stdout.to_owned());
    ran.error = Secret::new(stderr.to_owned());
    ran.to_answer()
}

impl FakeBw {
    /// A vault the CLI is (or is not) logged in to, at `server`.
    pub fn new(server: Option<&str>, logged_in: bool) -> Self {
        let mut valid = BTreeSet::new();
        valid.insert(SESSION.to_owned());
        Self {
            vault: Mutex::new(Vault {
                server: server.map(str::to_owned),
                logged_in,
                valid_sessions: valid,
                issued: 0,
                mode: Mode::Works,
                ambient: BTreeMap::from([
                    ("BW_SESSION".to_owned(), AMBIENT.to_owned()),
                    ("BW_PASSWORD".to_owned(), AMBIENT.to_owned()),
                    ("BW_CLIENTID".to_owned(), AMBIENT.to_owned()),
                ]),
                calls: Vec::new(),
                names: Vec::new(),
                carried: Vec::new(),
                sessions: Vec::new(),
            }),
        }
    }

    fn vault(&self) -> std::sync::MutexGuard<'_, Vault> {
        self.vault.lock().unwrap()
    }

    pub fn set_mode(&self, mode: Mode) {
        self.vault().mode = mode;
    }

    pub fn calls(&self) -> Vec<Vec<String>> {
        self.vault().calls.clone()
    }

    pub fn count(&self, verb: &str) -> usize {
        self.calls().iter().filter(|args| args[0] == verb).count()
    }

    pub fn expire_sessions(&self) {
        self.vault().valid_sessions.clear();
    }

    pub fn server(&self) -> Option<String> {
        self.vault().server.clone()
    }

    /// Every value any call carried in its environment.
    pub fn carried(&self) -> Vec<String> {
        self.vault().carried.clone()
    }

    /// The names of the variables each call ran with.
    pub fn names(&self) -> Vec<Vec<String>> {
        self.vault().names.clone()
    }

    /// Every session key a call ran with.
    pub fn sessions(&self) -> Vec<String> {
        self.vault().sessions.clone()
    }
}

impl Host for FakeBw {
    fn run(&self, run: Run) -> Result<Value, ProviderError> {
        let mut vault = self.vault();
        match vault.mode {
            Mode::Dead => return Err(internal("the program does not start")),
            Mode::TimesOut => {
                return Ran::default().to_answer();
            }
            Mode::Works | Mode::Garbage => {}
        }
        assert_eq!(run.program, "bw", "the program is the configured one");
        assert!(
            run.input.is_none(),
            "nothing is written to the program's input"
        );
        assert!(run.timeout_ms.is_some(), "a call has a time limit");
        // The environment a process would see: the host's own, plus the call's, minus what the call removes.
        let mut env = vault.ambient.clone();
        for var in &run.env {
            env.insert(var.name.clone(), var.value.expose().clone());
        }
        for name in &run.remove_env {
            env.remove(name);
        }
        vault.carried.extend(env.values().cloned());
        let names: Vec<String> = env.keys().cloned().collect();
        vault.names.push(names);
        vault.calls.push(run.args.clone());
        if let Some(session) = env.get("BW_SESSION") {
            vault.sessions.push(session.clone());
        }
        let mut args: Vec<&str> = run.args.iter().map(String::as_str).collect();
        assert_eq!(
            args.pop(),
            Some("--nointeraction"),
            "the CLI is never left to ask"
        );
        if vault.mode == Mode::Garbage {
            return answer(true, "<html>not what bw prints</html>", "");
        }
        let valid = env
            .get("BW_SESSION")
            .is_some_and(|session| vault.valid_sessions.contains(session));
        match args.as_slice() {
            ["status"] => {
                let status = if !vault.logged_in {
                    "unauthenticated"
                } else if valid {
                    "unlocked"
                } else {
                    "locked"
                };
                let report = format!(
                    "{{\"serverUrl\":{},\"status\":\"{status}\"}}",
                    optional(vault.server.as_deref())
                );
                answer(true, &report, "")
            }
            ["config", "server", url] => {
                if vault.logged_in {
                    return answer(false, "", "Logout required before server config update.");
                }
                vault.server = Some((*url).to_owned());
                answer(true, "", "")
            }
            ["login", "--apikey"] => {
                if env.get("BW_CLIENTID").map(String::as_str) == Some("user.test")
                    && env.get("BW_CLIENTSECRET").map(String::as_str) == Some(CLIENT_SECRET)
                {
                    vault.logged_in = true;
                    answer(true, "", "")
                } else {
                    answer(false, "", "Invalid API Key")
                }
            }
            ["unlock", "--passwordenv", "BW_PASSWORD", "--raw"] => {
                if vault.logged_in && env.get("BW_PASSWORD").map(String::as_str) == Some(MASTER) {
                    vault.issued += 1;
                    let session = format!("issued-session-{}-0451", vault.issued);
                    vault.valid_sessions.insert(session.clone());
                    answer(true, &format!("{session}\n"), "")
                } else {
                    answer(false, "", "Invalid master password.")
                }
            }
            ["lock"] => {
                vault.valid_sessions.clear();
                answer(true, "{\"success\":true}", "")
            }
            _ if !valid => answer(false, "", "Vault is locked."),
            ["list", "items"] => {
                let all: Vec<String> = items().into_iter().map(|(_, json)| json).collect();
                answer(true, &format!("[{}]", all.join(",")), "")
            }
            ["get", "item", id] => match items().into_iter().find(|(known, _)| known == id) {
                Some((_, json)) => answer(true, &json, ""),
                None => answer(false, "", "Not found."),
            },
            ["get", "totp", id] => {
                if *id == FORGE {
                    answer(true, "123456\n", "")
                } else {
                    answer(false, "", "Not found.")
                }
            }
            other => panic!("an unexpected call: {other:?}"),
        }
    }
}

/// Whether `host` is the one the suite uses to see that no answer quotes a program: it fails every program with
/// [`PROGRAM_SECRET`] on its error stream.
fn is_noisy(host: &dyn Host) -> bool {
    host.run(Run::new("probe", Vec::new()))
        .ok()
        .and_then(|value| Ran::from_answer(&value).ok())
        .is_some_and(|ran| ran.error.expose().contains(PROGRAM_SECRET))
}

/// A provider that runs every program through one stand-in, whatever host a call names. The suite names no host of
/// its own but one that runs nothing and one that fails with noise; the stand-in answers in place of the first.
pub struct Hosted<'a> {
    pub inner: &'a dyn SecretProvider,
    pub bw: &'a FakeBw,
}

impl Hosted<'_> {
    fn host<'h>(&'h self, passed: &'h dyn Host) -> &'h dyn Host {
        if is_noisy(passed) { passed } else { self.bw }
    }
}

impl SecretProvider for Hosted<'_> {
    fn describe(&self) -> Result<ProviderInfo, ProviderError> {
        self.inner.describe()
    }
    fn read(&self, request: Reading, host: &dyn Host) -> Result<Value, ProviderError> {
        self.inner.read(request, self.host(host))
    }
    fn state(&self, request: Stating, host: &dyn Host) -> Result<Lock, ProviderError> {
        self.inner.state(request, self.host(host))
    }
    fn unlock(&self, request: Unlocking, host: &dyn Host) -> Result<Value, ProviderError> {
        self.inner.unlock(request, self.host(host))
    }
    fn lock(&self, request: Locking, host: &dyn Host) -> Result<Lock, ProviderError> {
        self.inner.lock(request, self.host(host))
    }
    fn list(&self, request: Listing, host: &dyn Host) -> Result<Listed, ProviderError> {
        self.inner.list(request, self.host(host))
    }
    fn look(&self, request: Looking, host: &dyn Host) -> Result<Looked, ProviderError> {
        self.inner.look(request, self.host(host))
    }
    fn write(&self, request: Writing, host: &dyn Host) -> Result<Value, ProviderError> {
        self.inner.write(request, self.host(host))
    }
    fn remove(&self, request: Removing, host: &dyn Host) -> Result<Written, ProviderError> {
        self.inner.remove(request, self.host(host))
    }
    fn act(&self, request: Acting, host: &dyn Host) -> Result<Value, ProviderError> {
        self.inner.act(request, self.host(host))
    }
}

use guacara_api::guatiao::library::ProviderError as Error;
use guacara_api::{Caller, LockState, Outcome, Read, Unlocked};
use guacara_secrets_bitwarden::{Bitwarden, BitwardenSettings};

/// Settings for a vault whose master password is [`MASTER`]; the caller adds what an instance is given.
pub fn settings() -> BitwardenSettings {
    BitwardenSettings::default()
}

pub fn build(settings: BitwardenSettings) -> Bitwarden {
    Bitwarden::try_from(settings).expect("the settings are valid")
}

pub fn refused(settings: BitwardenSettings) -> String {
    Bitwarden::try_from(settings)
        .err()
        .expect("the settings are refused")
        .message()
        .to_string()
}

pub fn caller() -> Caller {
    Caller::new("bitwarden-tests")
}

pub fn read(p: &Bitwarden, bw: &FakeBw, item: &str, fields: &[&str]) -> Read {
    let mut request = Reading::default();
    request.item = item.to_owned();
    request.fields = fields.iter().map(|name| (*name).to_owned()).collect();
    request.caller = caller();
    Read::from_answer(&p.read(request, bw).expect("read answers")).expect("a Read")
}

pub fn unlock(p: &Bitwarden, bw: &FakeBw, secret: Option<&str>) -> Unlocked {
    let mut request = Unlocking::default();
    request.secret = secret.map(|secret| Secret::new(secret.to_owned()));
    request.caller = caller();
    Unlocked::from_answer(&p.unlock(request, bw).expect("unlock answers")).expect("an Unlocked")
}

pub fn state(p: &Bitwarden, bw: &FakeBw) -> Lock {
    p.state(Stating::new(caller()), bw).expect("state answers")
}

pub fn list(p: &Bitwarden, bw: &FakeBw, query: Option<&str>, host: Option<&str>) -> Listed {
    let mut request = Listing::default();
    request.query = query.map(str::to_owned);
    request.host = host.map(str::to_owned);
    request.caller = caller();
    p.list(request, bw).expect("list answers")
}

pub fn value(read: &Read, name: &str) -> Option<String> {
    read.fields
        .iter()
        .find(|field| field.name == name)
        .map(|field| field.value.expose().clone())
}

/// A vault the CLI is logged in to and an instance given the master password.
pub fn with_password() -> (Bitwarden, FakeBw) {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    (build(s), FakeBw::new(None, true))
}

/// A vault and an instance that starts locked.
pub fn locked() -> (Bitwarden, FakeBw) {
    (build(settings()), FakeBw::new(None, true))
}

pub fn assert_outcome(outcome: &Outcome, expected: Outcome) {
    assert_eq!(*outcome, expected);
}

pub fn lock_state(lock: &Lock) -> &LockState {
    &lock.state
}

pub fn _unused(_: Error) {}
