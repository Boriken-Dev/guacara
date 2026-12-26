//! The provider against a real Bitwarden or Vaultwarden server, through the `guacara` library's default host
//! (`ProcessHost::fetch` over HTTP). Ignored unless asked for:
//!
//! ```text
//! GUACARA_TEST_BW_SERVER=http://127.0.0.1:8080 GUACARA_TEST_BW_REGISTER=1 \
//! cargo test -p guacara-secrets-bitwarden --test live -- --ignored --nocapture
//! ```
//!
//! - `GUACARA_TEST_BW_SERVER` (required): the server's address; `http` turns on `allow_http`.
//! - `GUACARA_TEST_BW_REGISTER=1`: the test registers two throwaway accounts (`guacara-test-<random>@example.invalid`,
//!   random passwords; PBKDF2 and Argon2id), makes their items, folders, an organisation with a second collection and
//!   two-step login itself, and deletes them at the end, also when an assertion fails. The server must accept sign-ups
//!   without an e-mailed token.
//!   `GUACARA_TEST_BW_PBKDF2_ITERATIONS` sets the first account's iterations (default 600000);
//!   `GUACARA_TEST_BW_LEFTOVERS` names a file the address and password of an account that could not be deleted are
//!   written to.
//! - Otherwise an existing account: `GUACARA_TEST_BW_EMAIL`, `GUACARA_TEST_BW_PASSWORD`, `GUACARA_TEST_BW_CLIENT_ID`,
//!   `GUACARA_TEST_BW_CLIENT_SECRET` and `GUACARA_TEST_BW_ITEM` (an item's id). The API key logs in, so two-step login
//!   does not stop the test; the master password unlocks.
//!
//! A server limits logins from one address (Vaultwarden: ten at once, then one a minute); a registered run makes
//! eleven, and waits out the limit once if it meets it. No password, key, token or value is printed.
#![allow(
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

mod account;
mod support;

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use account::{Account, NewItem, get, uuid};
use guacara::ProcessHost;
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{Alloc, Map, Secret, TryAsRef, Value};
use guacara_api::{
    Answer, Fetch, Fetched, Header, Host, Listing, LockState, Locking, Outcome, Place, Placing,
    Reading, Run, SecretProvider,
};
use guacara_secrets_bitwarden::{Bitwarden, BitwardenSettings};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;
use support::*;

const LIVE_PASSWORD: &str = "live-item-password";
const LIVE_NOTE: &str = "live-item-note";
const LIVE_CUSTOM: &str = "live-hidden-field";
const LIVE_PLAIN: &str = "live-text-field";
const LIVE_OTP_PASSWORD: &str = "live-otp-password";
const LIVE_OWN: &str = "live-own-key-password";
const LIVE_ORG: &str = "live-organisation-password";
const LIVE_TRASHED: &str = "live-trashed-password";
const LIVE_ARGON: &str = "live-argon2id-password";

fn unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("after 1970")
        .as_secs()
}

/// The default host with two seams for the test: it can shorten the life of the access tokens the server grants (so
/// the provider renews one with its refresh token), and spoil the next sync's access token (so the server answers
/// 401). It counts the grants sent to the token endpoint.
#[derive(Default)]
struct Seam {
    shorten: AtomicBool,
    spoil: AtomicBool,
    grants: Mutex<Vec<String>>,
}

impl Seam {
    fn grants(&self, grant: &str) -> usize {
        self.grants
            .lock()
            .expect("grants")
            .iter()
            .filter(|seen| *seen == grant)
            .count()
    }
}

impl Host for Seam {
    fn run(&self, run: Run) -> Result<Value, ProviderError> {
        ProcessHost.run(run)
    }

    fn fetch(&self, mut fetch: Fetch) -> Result<Value, ProviderError> {
        let token = fetch.url.ends_with("/connect/token");
        if token {
            let body = fetch
                .body
                .as_ref()
                .map(|body| String::from_utf8_lossy(body.expose()).into_owned())
                .unwrap_or_default();
            let grant = body
                .split('&')
                .find_map(|pair| pair.strip_prefix("grant_type="))
                .unwrap_or("")
                .to_owned();
            self.grants.lock().expect("grants").push(grant);
        }
        if fetch.url.contains("/sync") && self.spoil.swap(false, Ordering::SeqCst) {
            for header in &mut fetch.headers {
                if header.name.eq_ignore_ascii_case("authorization") {
                    *header = Header::new("Authorization", "Bearer spoiled");
                }
            }
        }
        let answer = ProcessHost.fetch(fetch)?;
        if !(token && self.shorten.load(Ordering::SeqCst)) {
            return Ok(answer);
        }
        let mut fetched = Fetched::from_answer(&answer).expect("an HTTP answer");
        if fetched.status != 200 {
            return Ok(answer);
        }
        let text = String::from_utf8_lossy(fetched.body.expose()).into_owned();
        let value = json::from_str(&text, Alloc::rust(), Presentation::new()).expect("JSON");
        let mut out = Map::new();
        for entry in TryAsRef::<Map>::try_as_ref(&value).expect("a map").iter() {
            if entry.key() == "expires_in" {
                // The provider renews 30 seconds early: this token is renewed a second from now.
                out.set("expires_in", Value::from(31_u32));
            } else {
                out.set(entry.key(), entry.value().clone());
            }
        }
        fetched.body = Secret::new(guacara_api::guatiao::Buffer::new(
            to_json(&out.into()).as_bytes(),
        ));
        fetched.to_answer()
    }
}

fn settings_for(server: &str, email: &str, device: &str) -> BitwardenSettings {
    let mut settings = BitwardenSettings::default();
    settings.server = Some(server.to_owned());
    settings.allow_http = server.starts_with("http://");
    settings.email = Some(email.to_owned());
    settings.device_id = Some(device.to_owned());
    settings
}

fn ids(listed: &guacara_api::Listed) -> BTreeSet<String> {
    listed.items.iter().map(|item| item.id.clone()).collect()
}

fn lock(p: &Bitwarden, host: &dyn Host) {
    let locked = p.lock(Locking::new(caller()), host).expect("lock answers");
    assert_eq!(locked.state, LockState::Locked);
}

/// Reads `totp` and checks the code against one made here from the seed, at the time before and after the read.
fn check_totp(
    p: &Bitwarden,
    host: &dyn Host,
    item: &str,
    secret: &[u8],
    digits: u32,
    sha256: bool,
) {
    let before = unix();
    let read = read(p, host, item, &["totp"]);
    let after = unix();
    assert_eq!(read.outcome, Outcome::Done, "{:?}", read.why);
    let code = value(&read, "totp").expect("a code");
    assert!(
        code == code_of(secret, before, digits, sha256)
            || code == code_of(secret, after, digits, sha256),
        "the code is the one the seed gives now"
    );
    let field = read
        .fields
        .iter()
        .find(|field| field.name == "totp")
        .expect("totp");
    assert!(
        field
            .expires_in
            .is_some_and(|left| (1..=30).contains(&left))
    );
}

/// The places a registered account was given: its folders (one nested by name under a folder that is not there),
/// its organisation and the organisation's collections, and where each item sits.
fn check_places(
    p: &Bitwarden,
    host: &dyn Host,
    forge: &str,
    otp: &str,
    note: &str,
    shared: Option<&str>,
    filed: Option<&str>,
) {
    let place_of = |id: &str| -> Vec<String> {
        let looked = look(p, host, id);
        assert_eq!(looked.outcome, Outcome::Done, "{:?}", looked.why);
        looked
            .item
            .expect("an item")
            .places
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    assert_eq!(place_of(forge), ["Work/Servers"]);
    assert_eq!(place_of(otp), ["Work"]);
    assert!(
        place_of(note).is_empty(),
        "an item in no folder sits at the top"
    );
    let mut request = Placing::new(caller());
    request.deep = true;
    let placed = SecretProvider::places(p, request, host).expect("answers");
    assert_eq!(placed.outcome, Outcome::Done, "{:?}", placed.why);
    let kinds: BTreeSet<(String, String)> = placed
        .places
        .iter()
        .map(|info| {
            (
                info.place.to_string(),
                info.kind.clone().unwrap_or_default(),
            )
        })
        .collect();
    for (place, kind) in [
        ("Work", "folder"),
        ("Work/Servers", "folder"),
        ("Personal", "folder"),
        ("Personal/Banking", "folder"),
    ] {
        assert!(
            kinds.contains(&(place.to_owned(), kind.to_owned())),
            "{place} is a {kind}"
        );
    }
    if let Some(shared) = shared {
        assert_eq!(place_of(shared), ["guacara test/Default"]);
        assert!(kinds.contains(&("guacara test".to_owned(), "organisation".to_owned())));
        assert!(kinds.contains(&("guacara test/Default".to_owned(), "collection".to_owned())));
    }
    if let Some(filed) = filed {
        assert_eq!(place_of(filed), ["guacara test/Team/Servers"]);
        assert!(kinds.contains(&("guacara test/Team".to_owned(), "collection".to_owned())));
    }
    let mut listing = Listing::default();
    listing.under = Some(Place::parse("Work"));
    listing.deep = true;
    listing.caller = caller();
    let beneath = SecretProvider::list(p, listing, host).expect("lists");
    let found = ids(&beneath);
    assert_eq!(
        found,
        [forge.to_owned(), otp.to_owned()]
            .into_iter()
            .collect::<BTreeSet<_>>()
    );
}

#[test]
#[ignore = "needs a real Bitwarden or Vaultwarden server; see the module documentation"]
fn a_real_server_serves_the_vault() {
    let server = std::env::var("GUACARA_TEST_BW_SERVER")
        .expect("set GUACARA_TEST_BW_SERVER")
        .trim_end_matches('/')
        .to_owned();
    if server.starts_with("http://") {
        http_is_used_only_when_allowed(&server);
    }
    if std::env::var("GUACARA_TEST_BW_REGISTER").as_deref() == Ok("1") {
        registered(&server);
    } else {
        existing(&server);
    }
}

/// The settings refuse an `http` server without `allow_http`, and the default host refuses an `http` exchange the
/// provider did not allow, before anything is sent.
fn http_is_used_only_when_allowed(server: &str) {
    let mut settings = settings_for(server, "a@example.invalid", &uuid());
    settings.allow_http = false;
    assert!(Bitwarden::try_from(settings).is_err());
    let refused = ProcessHost
        .fetch(Fetch::new("GET", format!("{server}/alive")))
        .expect_err("refused");
    assert!(refused.is_bad_value());
}

fn registered(server: &str) {
    let iterations = std::env::var("GUACARA_TEST_BW_PBKDF2_ITERATIONS")
        .ok()
        .map_or(600_000, |text| text.parse().expect("a number"));
    let host = Seam::default();

    // --- the first account: PBKDF2, an API key, an organisation, every kind of item -----------------------------
    let mut a = Account::register(&ProcessHost, server, Kdf::Pbkdf2(iterations))
        .unwrap_or_else(|why| panic!("the account could not be registered: {why:?}"));
    a.login();
    let (client_id, client_secret) = a.api_key();
    let organization = a.add_organization();
    if let Err(why) = &organization {
        eprintln!("no organisation could be made, so no shared item is read: {why}");
    }
    let work = a.add_folder("Work");
    let servers = a.add_folder("Work/Servers");
    a.add_folder("Personal/Banking");
    let team = organization
        .is_ok()
        .then(|| a.add_collection("Team/Servers"));
    if let Some(Err(why)) = &team {
        eprintln!("no second collection could be made, so none is read: {why}");
    }
    let team = team.and_then(Result::ok);
    let bare: [u8; 20] = random();
    let bare_seed = data_encoding::BASE32_NOPAD.encode(&bare);
    let long: [u8; 32] = random();
    let uri_seed = format!(
        "otpauth://totp/guacara:{}?secret={}&issuer=guacara&algorithm=SHA256&digits=8&period=30",
        a.email,
        data_encoding::BASE32_NOPAD.encode(&long)
    );
    let forge = a.add(&NewItem {
        kind: 1,
        name: "forge",
        notes: Some(LIVE_NOTE),
        username: Some("bot"),
        password: Some(LIVE_PASSWORD),
        totp: Some(&bare_seed),
        uris: &[
            "https://Forge.Example/login",
            "https://user@git.forge.example:8443/x?y#z",
        ],
        fields: &[("Token", LIVE_CUSTOM, 1), ("Plain", LIVE_PLAIN, 0)],
        folder: Some(&servers),
        ..NewItem::default()
    });
    let otp = a.add(&NewItem {
        kind: 1,
        name: "otp by address",
        password: Some(LIVE_OTP_PASSWORD),
        totp: Some(&uri_seed),
        folder: Some(&work),
        ..NewItem::default()
    });
    let note = a.add(&NewItem {
        kind: 2,
        name: "a note",
        notes: Some("only a note"),
        ..NewItem::default()
    });
    let own = a.add(&NewItem {
        kind: 1,
        name: "own key",
        password: Some(LIVE_OWN),
        own_key: true,
        ..NewItem::default()
    });
    let shared = organization.is_ok().then(|| {
        a.add(&NewItem {
            kind: 1,
            name: "shared",
            password: Some(LIVE_ORG),
            uris: &["https://org.example"],
            organization: true,
            ..NewItem::default()
        })
    });
    let filed = team.as_ref().map(|team| {
        a.add(&NewItem {
            kind: 1,
            name: "in a nested collection",
            password: Some(LIVE_ORG),
            organization: true,
            collection: Some(team),
            ..NewItem::default()
        })
    });
    let trashed = a.add(&NewItem {
        kind: 1,
        name: "trashed",
        password: Some(LIVE_TRASHED),
        ..NewItem::default()
    });
    a.trash(&trashed);

    // --- a password login, then everything a read gives -----------------------------------------------------------
    let p = build(settings_for(server, &a.email, &uuid()));
    let locked = state(&p, &host);
    assert_eq!(locked.state, LockState::Locked);
    assert!(locked.takes_secret);
    let refused = unlock(&p, &host, Some("not-the-master-password"));
    assert_eq!(refused.outcome, Outcome::Refused, "{:?}", refused.why);
    host.shorten.store(true, Ordering::SeqCst);
    let done = unlock(&p, &host, Some(&a.password));
    host.shorten.store(false, Ordering::SeqCst);
    assert_eq!(done.outcome, Outcome::Done, "{:?}", done.why);
    assert_eq!(state(&p, &host).state, LockState::Unlocked);

    let listed = list(&p, &host, None, None);
    assert_eq!(listed.outcome, Outcome::Done, "{:?}", listed.why);
    let mut expected: BTreeSet<String> = [&forge, &otp, &note, &own].into_iter().cloned().collect();
    expected.extend(shared.clone());
    expected.extend(filed.clone());
    assert_eq!(
        ids(&listed),
        expected,
        "every item but the one in the trash"
    );

    let looked = look(&p, &host, &forge);
    assert_eq!(looked.outcome, Outcome::Done, "{:?}", looked.why);
    let info = looked.item.expect("an item");
    assert_eq!(info.title.as_deref(), Some("forge"));
    assert_eq!(info.kind, "login");
    let names: Vec<&str> = info
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    for name in [
        "username",
        "password",
        "totp",
        "totp_seed",
        "uri",
        "notes",
        "Token",
        "Plain",
    ] {
        assert!(names.contains(&name), "{name} is listed");
    }
    assert_eq!(info.hosts, vec!["forge.example", "git.forge.example"]);

    let all = read(
        &p,
        &host,
        &forge,
        &[
            "username",
            "password",
            "uri",
            "notes",
            "Token",
            "Plain",
            "totp_seed",
        ],
    );
    assert_eq!(all.outcome, Outcome::Done, "{:?}", all.why);
    assert_eq!(value(&all, "username").as_deref(), Some("bot"));
    assert_eq!(value(&all, "password").as_deref(), Some(LIVE_PASSWORD));
    assert_eq!(
        value(&all, "uri").as_deref(),
        Some("https://Forge.Example/login")
    );
    assert_eq!(value(&all, "notes").as_deref(), Some(LIVE_NOTE));
    assert_eq!(value(&all, "Token").as_deref(), Some(LIVE_CUSTOM));
    assert_eq!(value(&all, "Plain").as_deref(), Some(LIVE_PLAIN));
    assert_eq!(
        value(&all, "totp_seed").as_deref(),
        Some(bare_seed.as_str())
    );
    assert!(all.revision.is_some());
    assert_eq!(
        value(&read(&p, &host, &forge, &[]), "password").as_deref(),
        Some(LIVE_PASSWORD)
    );
    assert_eq!(
        value(&read(&p, &host, &note, &[]), "notes").as_deref(),
        Some("only a note")
    );
    assert_eq!(
        value(&read(&p, &host, &own, &[]), "password").as_deref(),
        Some(LIVE_OWN),
        "an item with a key of its own"
    );
    if let Some(shared) = &shared {
        assert_eq!(
            value(&read(&p, &host, shared, &[]), "password").as_deref(),
            Some(LIVE_ORG),
            "an organisation's item, through the account's RSA key"
        );
    }
    for missing in [
        trashed.as_str(),
        "6b1e4f2a-0000-4000-8000-0000000000ff",
        "forge",
    ] {
        assert_eq!(
            read(&p, &host, missing, &[]).outcome,
            Outcome::Missing,
            "{missing}"
        );
    }
    check_places(
        &p,
        &host,
        &forge,
        &otp,
        &note,
        shared.as_deref(),
        filed.as_deref(),
    );
    check_totp(&p, &host, &forge, &bare, 6, false);
    check_totp(&p, &host, &otp, &long, 8, true);

    for (on, found) in [
        ("forge.example", true),
        ("FORGE.EXAMPLE", true),
        ("git.forge.example", true),
        ("example", false),
        ("orge.example", false),
    ] {
        let listed = list(&p, &host, None, Some(on));
        assert_eq!(listed.outcome, Outcome::Done);
        assert_eq!(ids(&listed).contains(&forge), found, "host {on}");
        assert_eq!(listed.items.len(), usize::from(found), "host {on}");
    }
    assert!(ids(&list(&p, &host, Some("forge"), None)).contains(&forge));

    let revision = all.revision.clone().expect("a revision");
    let mut request = Reading::default();
    request.item = forge.clone();
    request.unless_revision = Some(revision);
    request.caller = caller();
    let unchanged =
        guacara_api::Read::from_answer(&p.read(request, &host).expect("answers")).expect("a Read");
    assert!(
        unchanged.unchanged,
        "the item at the revision the caller holds"
    );

    // --- renewal: the access token's life was shortened, so it is renewed with the refresh token -----------------
    assert_eq!(host.grants("refresh_token"), 0);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(read(&p, &host, &forge, &[]).outcome, Outcome::Done);
    assert_eq!(
        host.grants("refresh_token"),
        1,
        "renewed by the refresh token"
    );
    // A token the server refuses (401) is renewed the same way.
    host.spoil.store(true, Ordering::SeqCst);
    assert_eq!(read(&p, &host, &forge, &[]).outcome, Outcome::Done);
    assert_eq!(host.grants("refresh_token"), 2, "renewed after a 401");
    assert_eq!(
        host.grants("password"),
        2,
        "no login beyond the two unlocks"
    );

    // --- lock, and the master password checked on this host --------------------------------------------------------
    lock(&p, &host);
    assert_eq!(read(&p, &host, &forge, &[]).outcome, Outcome::Locked);
    let wrong = unlock(&p, &host, Some("not-the-master-password"));
    assert_eq!(wrong.outcome, Outcome::Refused);
    assert_eq!(unlock(&p, &host, Some(&a.password)).outcome, Outcome::Done);
    assert_eq!(read(&p, &host, &forge, &[]).outcome, Outcome::Done);
    assert_eq!(host.grants("password"), 2, "the login was kept");

    // --- an API key logs in; the master password unlocks -----------------------------------------------------------
    let mut s = settings_for(server, &a.email, &uuid());
    s.client_id = Some(client_id);
    s.client_secret = Some(Secret::new(client_secret));
    let keyed = build(s);
    let wrong = unlock(&keyed, &ProcessHost, Some("not-the-master-password"));
    assert_eq!(wrong.outcome, Outcome::Refused, "{:?}", wrong.why);
    let done = unlock(&keyed, &ProcessHost, Some(&a.password));
    assert_eq!(done.outcome, Outcome::Done, "{:?}", done.why);
    assert_eq!(
        value(&read(&keyed, &ProcessHost, &forge, &[]), "password").as_deref(),
        Some(LIVE_PASSWORD)
    );

    // --- a second device: whether the server asks to confirm it ----------------------------------------------------
    let other = build(settings_for(server, &a.email, &uuid()));
    let answered = unlock(&other, &ProcessHost, Some(&a.password));
    eprintln!("a password login from a new device: {:?}", answered.outcome);
    match answered.outcome {
        Outcome::Done => {}
        Outcome::NeedsInput => assert!(answered.form.is_some() && answered.token.is_some()),
        other => panic!("a new device answered {other:?}: {:?}", answered.why),
    }

    // --- the second account: Argon2id, then two-step login by an authenticator app ---------------------------------
    let mut b = Account::register(
        &ProcessHost,
        server,
        Kdf::Argon2id {
            iterations: 3,
            memory_mib: 64,
            parallelism: 4,
        },
    )
    .unwrap_or_else(|why| panic!("the second account could not be registered: {why:?}"));
    b.login();
    let argon_item = b.add(&NewItem {
        kind: 1,
        name: "argon",
        password: Some(LIVE_ARGON),
        ..NewItem::default()
    });
    let pb = build(settings_for(server, &b.email, &uuid()));
    let done = unlock(&pb, &host, Some(&b.password));
    assert_eq!(done.outcome, Outcome::Done, "{:?}", done.why);
    assert_eq!(
        value(&read(&pb, &host, &argon_item, &[]), "password").as_deref(),
        Some(LIVE_ARGON)
    );

    // The step before now, which servers accept for clock drift, so the login can use the current one: a server
    // takes each step's code once.
    let mut used = unix() / 30 - 1;
    let mut seed = Vec::new();
    let enabled = b
        .authenticator_seed()
        .and_then(|(seed_text, verification)| {
            seed = data_encoding::BASE32_NOPAD
                .decode(seed_text.trim_end_matches('=').to_uppercase().as_bytes())
                .map_err(|_| "the server's seed is not base32".to_owned())?;
            let code = |step: u64| code_of(&seed, step * 30, 6, false);
            b.enable_authenticator(&seed_text, &code(used), verification.as_deref())
                .or_else(|_| {
                    used = unix() / 30;
                    b.enable_authenticator(&seed_text, &code(used), verification.as_deref())
                })
        });
    match enabled {
        Err(why) => {
            eprintln!("two-step login could not be turned on, so it is not exercised: {why}")
        }
        Ok(()) => {
            let p2 = build(settings_for(server, &b.email, &uuid()));
            let asked = unlock(&p2, &host, Some(&b.password));
            assert_eq!(asked.outcome, Outcome::NeedsInput, "{:?}", asked.why);
            let form = asked.form.as_ref().expect("a form");
            let properties = get(form, "properties").expect("the form's properties");
            assert!(
                get(properties, "code").is_some(),
                "the form asks for the code"
            );
            let token = asked.token.clone().expect("a token");
            while unix() / 30 <= used {
                std::thread::sleep(Duration::from_secs(1));
            }
            let done = second_step(&p2, &host, &token, &code_of(&seed, unix(), 6, false));
            assert_eq!(done.outcome, Outcome::Done, "{:?}", done.why);
            assert_eq!(
                value(&read(&p2, &host, &argon_item, &[]), "password").as_deref(),
                Some(LIVE_ARGON)
            );
        }
    }

    // --- both accounts deleted, and a login refused after ----------------------------------------------------------
    a.delete().expect("the first account is deleted");
    b.delete().expect("the second account is deleted");
    assert!(a.login_is_refused(), "the first account is gone");
    assert!(b.login_is_refused(), "the second account is gone");
}

fn existing(server: &str) {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let mut settings = settings_for(server, &var("GUACARA_TEST_BW_EMAIL"), &uuid());
    settings.client_id = Some(var("GUACARA_TEST_BW_CLIENT_ID"));
    settings.client_secret = Some(Secret::new(var("GUACARA_TEST_BW_CLIENT_SECRET")));
    let p = Bitwarden::try_from(settings).expect("settings");
    let done = unlock(&p, &ProcessHost, Some(&var("GUACARA_TEST_BW_PASSWORD")));
    assert_eq!(done.outcome, Outcome::Done, "{:?}", done.why);
    assert_eq!(state(&p, &ProcessHost).state, LockState::Unlocked);
    let item = var("GUACARA_TEST_BW_ITEM");
    let looked = look(&p, &ProcessHost, &item);
    assert_eq!(looked.outcome, Outcome::Done, "{:?}", looked.why);
    let read = read(&p, &ProcessHost, &item, &[]);
    assert_eq!(read.outcome, Outcome::Done, "{:?}", read.why);
    assert!(!read.fields.is_empty());
    assert_eq!(list(&p, &ProcessHost, None, None).outcome, Outcome::Done);
}
