//! The provider against a stand-in Bitwarden server: login and unlock by each way an account has, what a read gives,
//! how items are found, and how a failing server is told apart.
#![allow(
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

mod support;

use guacara_api::guatiao::Secret;
use guacara_api::testing::NoHost;
use guacara_api::{Lock, LockState, Outcome, SecretProvider};
use guacara_secrets_bitwarden::Bitwarden;
use support::*;

// --- unlocking ------------------------------------------------------------------------------------------------------

#[test]
fn a_vault_that_is_locked_says_so_and_takes_the_master_password() {
    let (p, server) = locked();
    let lock = state(&p, &server);
    assert_eq!(*lock_state(&lock), LockState::Locked);
    assert!(lock.takes_secret);
    assert!(
        server.seen().is_empty(),
        "a locked state asks nothing of the server"
    );
    assert_outcome(&read(&p, &server, FORGE, &[]).outcome, Outcome::Locked);
}

#[test]
fn unlocking_with_the_master_password_logs_in_opens_the_vault_and_reads() {
    let (p, server) = locked();
    let done = unlock(&p, &server, Some(MASTER));
    assert_outcome(&done.outcome, Outcome::Done);
    assert_eq!(*lock_state(&state(&p, &server)), LockState::Unlocked);
    assert_eq!(
        value(&read(&p, &server, FORGE, &[]), "password").as_deref(),
        Some(ITEM_PASSWORD)
    );
    assert_eq!(server.count("accounts/prelogin"), 1);
    assert_eq!(server.count("token:password"), 1);
}

#[test]
fn an_argon2id_account_unlocks_and_reads() {
    let p = build(settings());
    let server = Server::argon2();
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    assert_eq!(
        value(&read(&p, &server, FORGE, &[]), "password").as_deref(),
        Some(ITEM_PASSWORD)
    );
}

#[test]
fn a_server_that_writes_its_keys_in_pascal_case_reads_the_same() {
    let p = build(settings());
    let server = Server::argon2();
    server.speak_pascal();
    server.keys_only_in_sync();
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    assert_eq!(
        value(&read(&p, &server, ORG_ITEM, &[]), "password").as_deref(),
        Some(ORG_PASSWORD)
    );
}

#[test]
fn a_wrong_master_password_is_refused_and_nothing_quotes_it() {
    let (p, server) = locked();
    let refused = unlock(&p, &server, Some("not-the-password"));
    assert_outcome(&refused.outcome, Outcome::Refused);
    assert!(quotes_nothing(&format!("{refused:?}")));
    assert!(!format!("{refused:?}").contains("not-the-password"));
    assert_eq!(*lock_state(&state(&p, &server)), LockState::Locked);
}

#[test]
fn once_logged_in_a_wrong_password_fails_the_key_check_without_asking_the_server() {
    let (p, server) = locked();
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    p.lock(guacara_api::Locking::default(), &server)
        .expect("locks");
    let before = server.seen().len();
    assert_outcome(
        &unlock(&p, &server, Some("not-the-password")).outcome,
        Outcome::Refused,
    );
    assert_eq!(server.seen().len(), before, "the key's MAC refuses it here");
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    assert_eq!(
        server.count("token:password"),
        1,
        "the login was kept across the lock"
    );
}

#[test]
fn an_unlock_without_a_secret_asks_for_one() {
    let (p, server) = locked();
    assert_outcome(&unlock(&p, &server, None).outcome, Outcome::Locked);
    assert!(server.seen().is_empty());
}

#[test]
fn two_step_login_asks_for_its_code_with_a_form_and_a_token_then_finishes() {
    let (p, server) = locked();
    server.ask_two_step();
    let asked = unlock(&p, &server, Some(MASTER));
    assert_outcome(&asked.outcome, Outcome::NeedsInput);
    assert!(asked.form.is_some(), "a form names the code");
    assert!(
        code_is_marked_secret(asked.form.as_ref().expect("a form")),
        "the code is marked secret on its own field, not only on the form"
    );
    let token = asked.token.clone().expect("a token for the next step");
    assert!(
        asked
            .why
            .as_deref()
            .is_some_and(|why| why.contains("authenticator"))
    );
    assert!(quotes_nothing(&format!("{asked:?}")));

    let wrong = second_step(&p, &server, &token, "000000");
    assert_outcome(&wrong.outcome, Outcome::Refused);
    let again = unlock(&p, &server, Some(MASTER));
    let token = again.token.clone().expect("a token");
    let done = second_step(&p, &server, &token, TWO_STEP_CODE);
    assert_outcome(&done.outcome, Outcome::Done);
    let last = server
        .seen()
        .into_iter()
        .rev()
        .find(|seen| seen.path.ends_with("connect/token"))
        .expect("a login");
    assert_eq!(
        last.form.get("twoFactorProvider").map(String::as_str),
        Some("0")
    );
    assert_eq!(
        last.form.get("twoFactorRemember").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        value(&read(&p, &server, FORGE, &[]), "password").as_deref(),
        Some(ITEM_PASSWORD)
    );
}

/// Logs in with the master password and the code it must ask for.
fn with_a_code(p: &Bitwarden, server: &Server) {
    let asked = unlock(p, server, Some(MASTER));
    assert_outcome(&asked.outcome, Outcome::NeedsInput);
    let token = asked.token.expect("a token");
    assert_outcome(
        &second_step(p, server, &token, TWO_STEP_CODE).outcome,
        Outcome::Done,
    );
}

#[test]
fn a_second_step_answered_once_is_not_asked_for_after_a_restart() {
    let server = Server::new();
    server.ask_two_step();
    with_a_code(&build(settings()), &server);
    assert_eq!(server.pieces().len(), 1);
    assert!(
        server.pieces().keys().all(|name| !name.contains('@')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')),
        "the piece's name does not say whose account it is"
    );

    let restarted = build(settings());
    let done = unlock(&restarted, &server, Some(MASTER));
    assert_outcome(&done.outcome, Outcome::Done);
    assert!(quotes_nothing(&format!("{done:?} {restarted:?}")));
    let last = server.seen();
    let last = last
        .iter()
        .rev()
        .find(|seen| seen.path.ends_with("connect/token"))
        .expect("a login");
    assert_eq!(
        last.form.get("twoFactorProvider").map(String::as_str),
        Some("5")
    );
    assert_eq!(
        value(&read(&restarted, &server, FORGE, &[]), "password").as_deref(),
        Some(ITEM_PASSWORD)
    );
}

#[test]
fn a_configured_password_goes_through_with_the_remembered_second_step() {
    let server = Server::new();
    server.ask_two_step();
    with_a_code(&build(settings()), &server);
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    assert_eq!(
        value(&read(&build(s), &server, FORGE, &[]), "password").as_deref(),
        Some(ITEM_PASSWORD)
    );
}

#[test]
fn a_device_the_server_remembers_no_longer_is_asked_for_a_code_and_remembered_again() {
    let server = Server::new();
    server.ask_two_step();
    with_a_code(&build(settings()), &server);
    let first = server.pieces();
    server.forget_devices();

    let p = build(settings());
    let asked = unlock(&p, &server, Some(MASTER));
    assert_outcome(&asked.outcome, Outcome::NeedsInput);
    assert!(server.pieces().is_empty(), "what no longer counts is gone");
    let token = asked.token.expect("a token");
    assert_outcome(
        &second_step(&p, &server, &token, TWO_STEP_CODE).outcome,
        Outcome::Done,
    );
    assert_eq!(server.pieces().len(), 1);
    assert_ne!(server.pieces(), first);
}

#[test]
fn a_wrong_password_neither_passes_nor_loses_the_remembered_second_step() {
    let server = Server::new();
    server.ask_two_step();
    with_a_code(&build(settings()), &server);
    let p = build(settings());
    assert_outcome(
        &unlock(&p, &server, Some("not-the-password")).outcome,
        Outcome::Refused,
    );
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
}

#[test]
fn turned_off_every_login_asks_and_what_was_kept_is_forgotten() {
    let server = Server::new();
    server.ask_two_step();
    with_a_code(&build(settings()), &server);
    let mut off = settings();
    off.remember_two_step = false;
    with_a_code(&build(off.clone()), &server);
    assert!(server.pieces().is_empty());
    let last = server.seen();
    let last = last
        .iter()
        .rev()
        .find(|seen| seen.path.ends_with("connect/token"))
        .expect("a login");
    assert_eq!(
        last.form.get("twoFactorRemember").map(String::as_str),
        Some("0")
    );
    with_a_code(&build(off), &server);
}

#[test]
fn a_host_that_keeps_nothing_has_the_code_asked_every_time() {
    let server = Server::new();
    server.ask_two_step();
    server.keep_nothing();
    with_a_code(&build(settings()), &server);
    with_a_code(&build(settings()), &server);
}

/// Whether the form's `code` property carries `x-sensitive` itself: a form drawn from it obscures what is marked on
/// the field.
fn code_is_marked_secret(form: &guacara_api::guatiao::Value) -> bool {
    use guacara_api::guatiao::{Map, TryAsRef};
    TryAsRef::<Map>::try_as_ref(form)
        .and_then(|form| form.get("properties"))
        .and_then(|properties| TryAsRef::<Map>::try_as_ref(properties))
        .and_then(|properties| properties.get("code"))
        .and_then(|code| TryAsRef::<Map>::try_as_ref(code))
        .and_then(|code| code.get("x-sensitive"))
        .and_then(|mark| TryAsRef::<bool>::try_as_ref(mark))
        .is_some_and(|mark| *mark)
}

#[test]
fn a_second_step_with_a_token_this_instance_did_not_give_is_refused() {
    let (p, server) = locked();
    server.ask_two_step();
    let asked = unlock(&p, &server, Some(MASTER));
    assert_outcome(&asked.outcome, Outcome::NeedsInput);
    let other = Secret::new("not-the-token".to_owned());
    assert_outcome(
        &second_step(&p, &server, &other, TWO_STEP_CODE).outcome,
        Outcome::Refused,
    );
}

#[test]
fn a_new_device_is_confirmed_with_the_code_the_server_sent() {
    let (p, server) = locked();
    server.ask_new_device();
    let asked = unlock(&p, &server, Some(MASTER));
    assert_outcome(&asked.outcome, Outcome::NeedsInput);
    assert!(
        asked
            .why
            .as_deref()
            .is_some_and(|why| why.contains("e-mail"))
    );
    let token = asked.token.clone().expect("a token");
    assert_outcome(
        &second_step(&p, &server, &token, DEVICE_CODE).outcome,
        Outcome::Done,
    );
}

#[test]
fn a_configured_password_with_two_step_login_is_locked_for_a_caller_to_finish() {
    let (p, server) = with_password();
    server.ask_two_step();
    let read = read(&p, &server, FORGE, &[]);
    assert_outcome(&read.outcome, Outcome::Locked);
    assert!(
        read.why
            .as_deref()
            .is_some_and(|why| why.contains("second step"))
    );
}

/// Two rounds of what a page that lists the vault asks.
fn looked_at_twice(p: &Bitwarden, server: &Server) -> Lock {
    for _ in 0..2 {
        assert_outcome(&list(p, server, None, None).outcome, Outcome::Locked);
        assert_outcome(&read(p, server, FORGE, &[]).outcome, Outcome::Locked);
        assert_eq!(*lock_state(&state(p, server)), LockState::Locked);
    }
    state(p, server)
}

#[test]
fn a_configured_password_that_meets_a_second_step_is_sent_once() {
    let (p, server) = with_password();
    server.ask_two_step();
    let lock = looked_at_twice(&p, &server);
    assert!(lock.takes_secret);
    assert!(lock.why.is_some_and(|why| why.contains("API key")));
    assert_eq!(server.count("token:password"), 1);
    let asked = unlock(&p, &server, Some(MASTER));
    assert_outcome(&asked.outcome, Outcome::NeedsInput);
    let done = second_step(&p, &server, &asked.token.expect("a token"), TWO_STEP_CODE);
    assert_outcome(&done.outcome, Outcome::Done);
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
}

#[test]
fn a_configured_password_that_is_refused_is_sent_once_and_the_right_one_unlocks() {
    let mut s = settings();
    s.password = Some(Secret::new("not-the-password".to_owned()));
    let p = build(s);
    let server = Server::new();
    let lock = looked_at_twice(&p, &server);
    assert!(lock.takes_secret);
    assert_eq!(server.count("token:password"), 1);
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
}

#[test]
fn a_login_that_ended_and_meets_a_second_step_is_not_renewed_again_and_again() {
    let (p, server) = with_password();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    server.expire_access();
    server.expire_refresh();
    server.ask_two_step();
    looked_at_twice(&p, &server);
    assert_eq!(server.count("token:password"), 2, "the first, and one more");
}

#[test]
fn a_configured_password_is_tried_again_after_a_server_that_did_not_answer() {
    let (p, server) = with_password();
    server.set_mode(Mode::Down);
    assert_outcome(&read(&p, &server, FORGE, &[]).outcome, Outcome::Unreachable);
    server.set_mode(Mode::Normal);
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
}

#[test]
fn an_api_key_logs_in_and_the_master_password_still_unlocks() {
    let mut s = settings();
    s.client_id = Some(CLIENT_ID.to_owned());
    s.client_secret = Some(Secret::new(CLIENT_SECRET.to_owned()));
    let p = build(s);
    let server = Server::new();
    server.ask_two_step();
    assert_eq!(*lock_state(&state(&p, &server)), LockState::Locked);
    assert_outcome(
        &unlock(&p, &server, Some("not-the-password")).outcome,
        Outcome::Refused,
    );
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    assert_eq!(
        server.count("token:client_credentials"),
        1,
        "an API key skips two-step login"
    );
    assert_eq!(server.count("token:password"), 0);
    assert_eq!(
        value(&read(&p, &server, OWN_KEY, &[]), "password").as_deref(),
        Some(OWN_PASSWORD)
    );
}

#[test]
fn a_refused_api_key_is_sent_once_and_again_when_somebody_unlocks() {
    let mut s = settings();
    s.client_id = Some(CLIENT_ID.to_owned());
    s.client_secret = Some(Secret::new("not-the-secret".to_owned()));
    s.password = Some(Secret::new(MASTER.to_owned()));
    let p = build(s);
    let server = Server::new();
    let lock = looked_at_twice(&p, &server);
    assert!(
        lock.why
            .as_deref()
            .is_some_and(|why| why.contains("API key"))
    );
    assert!(quotes_nothing(&format!("{lock:?}")));
    assert_eq!(server.count("token:client_credentials"), 1);
    let refused = unlock(&p, &server, Some(MASTER));
    assert_outcome(&refused.outcome, Outcome::Unavailable);
    assert!(quotes_nothing(&format!("{refused:?}")));
    assert_eq!(server.count("token:client_credentials"), 2);
    looked_at_twice(&p, &server);
    assert_eq!(server.count("token:client_credentials"), 2);
}

#[test]
fn lock_forgets_the_keys_and_stays_locked_until_a_caller_unlocks() {
    let (p, server) = with_password();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    let lock = p
        .lock(guacara_api::Locking::default(), &server)
        .expect("locks");
    assert_eq!(*lock_state(&lock), LockState::Locked);
    assert_outcome(&read(&p, &server, FORGE, &[]).outcome, Outcome::Locked);
    assert_eq!(*lock_state(&state(&p, &server)), LockState::Locked);
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
}

#[test]
fn a_configured_password_unlocks_once_for_many_reads() {
    let (p, server) = with_password();
    for _ in 0..3 {
        assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    }
    assert_eq!(server.count("token:password"), 1);
    assert_eq!(server.count("accounts/prelogin"), 1);
}

#[test]
fn the_vault_is_fetched_again_only_when_the_account_changed() {
    let (p, server) = with_password();
    for _ in 0..3 {
        assert!(!list(&p, &server, None, None).items.is_empty());
    }
    assert_eq!(server.count("sync?excludeDomains=true"), 1);
    assert_eq!(server.count("accounts/revision-date"), 3);

    server.set_revision(Some(1_700_000_000_001));
    for _ in 0..2 {
        assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    }
    assert_eq!(server.count("sync?excludeDomains=true"), 2);

    server.set_revision(None);
    for _ in 0..2 {
        assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    }
    assert_eq!(
        server.count("sync?excludeDomains=true"),
        4,
        "a server that does not tell the revision is synced with each call"
    );
}

#[test]
fn a_lock_forgets_the_kept_vault() {
    let (p, server) = with_password();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    p.lock(guacara_api::Locking::default(), &server)
        .expect("locks");
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    assert_eq!(server.count("sync?excludeDomains=true"), 2);
}

#[test]
fn ttl_secs_keeps_the_encrypted_vault_for_that_long() {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    s.ttl_secs = Some(300);
    let p = build(s);
    let server = Server::new();
    for _ in 0..3 {
        let read = read(&p, &server, BARE, &[]);
        assert_eq!(read.ask_again_in, Some(300));
    }
    assert_eq!(server.count("sync?excludeDomains=true"), 1);
}

#[test]
fn an_expired_access_token_is_renewed_with_the_refresh_token() {
    let (p, server) = with_password();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    server.expire_access();
    assert_eq!(
        value(&read(&p, &server, FORGE, &[]), "password").as_deref(),
        Some(ITEM_PASSWORD)
    );
    assert_eq!(server.count("token:refresh_token"), 1);
    assert_eq!(server.count("token:password"), 1, "no new login");
}

#[test]
fn a_login_that_ended_with_no_password_configured_is_locked_again() {
    let (p, server) = locked();
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    server.expire_access();
    server.expire_refresh();
    assert_outcome(&read(&p, &server, FORGE, &[]).outcome, Outcome::Locked);
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
}

#[test]
fn a_login_that_ended_logs_in_again_from_the_configured_password() {
    let (p, server) = with_password();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    server.expire_access();
    server.expire_refresh();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    assert_eq!(server.count("token:password"), 2);
}

#[test]
fn every_request_names_the_device_and_the_client() {
    let (p, server) = with_password();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    for seen in server.seen() {
        let header = |name: &str| {
            seen.headers
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.clone())
        };
        assert!(header("Device-Type").is_some(), "{}", seen.path);
        assert_eq!(header("Bitwarden-Client-Name").as_deref(), Some("cli"));
        assert!(header("Bitwarden-Client-Version").is_some());
        assert_eq!(seen.timeout_ms, Some(60_000));
        assert!(seen.max_response_bytes.is_some());
        assert!(!seen.allow_http);
    }
    let login = server
        .seen()
        .into_iter()
        .find(|seen| seen.path.ends_with("connect/token"))
        .expect("a login");
    assert_eq!(
        login.form.get("deviceIdentifier").map(String::as_str),
        Some(DEVICE)
    );
    assert_eq!(
        login.form.get("password").map(String::as_str),
        Some("[kept apart]")
    );
}

#[test]
fn an_instance_with_no_device_id_makes_one() {
    let mut s = settings();
    s.device_id = None;
    s.password = Some(Secret::new(MASTER.to_owned()));
    let p = build(s);
    let server = Server::new();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    let login = server
        .seen()
        .into_iter()
        .find(|seen| seen.path.ends_with("connect/token"))
        .expect("a login");
    let id = login
        .form
        .get("deviceIdentifier")
        .cloned()
        .expect("a device");
    let parts: Vec<usize> = id.split('-').map(str::len).collect();
    assert_eq!(parts, vec![8, 4, 4, 4, 12]);
    assert_eq!(id.as_bytes()[14], b'4', "a random UUID");
}

// --- reading --------------------------------------------------------------------------------------------------------

#[test]
fn each_field_of_an_item_reads() {
    let (p, server) = with_password();
    let read = read(
        &p,
        &server,
        FORGE,
        &["username", "password", "notes", "Token", "uri"],
    );
    assert_eq!(read.outcome, Outcome::Done);
    assert_eq!(value(&read, "username").as_deref(), Some("bot"));
    assert_eq!(value(&read, "password").as_deref(), Some(ITEM_PASSWORD));
    assert_eq!(value(&read, "notes").as_deref(), Some(ITEM_NOTE));
    assert_eq!(value(&read, "Token").as_deref(), Some(CUSTOM));
    assert_eq!(
        value(&read, "uri").as_deref(),
        Some("https://Forge.Example/login")
    );
    assert_eq!(read.revision.as_deref(), Some(REVISION));
}

#[test]
fn a_read_naming_no_field_gives_the_password_and_a_note_gives_its_notes() {
    let (p, server) = with_password();
    assert_eq!(
        value(&read(&p, &server, FORGE, &[]), "password").as_deref(),
        Some(ITEM_PASSWORD)
    );
    assert_eq!(
        value(&read(&p, &server, NOTE, &[]), "notes").as_deref(),
        Some("only a note")
    );
}

#[test]
fn an_ssh_key_says_its_public_half_and_gives_the_private_one_only_by_name() {
    let (p, server) = with_password();
    let item = list(&p, &server, None, None)
        .items
        .into_iter()
        .find(|item| item.id == SSH_KEY)
        .expect("the key is listed");
    assert_eq!(item.kind, "key");
    let said: Vec<(&str, &str, bool, bool)> = item
        .fields
        .iter()
        .map(|field| {
            (
                field.name.as_str(),
                field.kind.as_str(),
                field.public,
                field.main,
            )
        })
        .collect();
    assert_eq!(
        said,
        vec![
            ("private_key", "key", false, false),
            ("public_key", "text", true, false)
        ]
    );
    let both = read(&p, &server, SSH_KEY, &["private_key", "public_key"]);
    assert_eq!(value(&both, "private_key").as_deref(), Some(KEY_PRIVATE));
    assert_eq!(value(&both, "public_key").as_deref(), Some(KEY_PUBLIC));
    let unnamed = read(&p, &server, SSH_KEY, &[]);
    assert!(
        unnamed.fields.is_empty(),
        "a private key is never the main field"
    );
}

#[test]
fn an_organisations_item_opens_through_the_accounts_rsa_key() {
    let (p, server) = with_password();
    assert_eq!(
        value(&read(&p, &server, ORG_ITEM, &[]), "password").as_deref(),
        Some(ORG_PASSWORD)
    );
}

#[test]
fn an_item_with_its_own_key_opens_through_it() {
    let (p, server) = with_password();
    assert_eq!(
        value(&read(&p, &server, OWN_KEY, &[]), "password").as_deref(),
        Some(OWN_PASSWORD)
    );
}

#[test]
fn totp_reads_the_current_code_with_the_seconds_it_lasts_and_the_seed_stays_apart() {
    let (p, server) = with_password();
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_secs()
    };
    let before = now();
    let read = read(&p, &server, FORGE, &["totp"]);
    let after = now();
    let code = value(&read, "totp").expect("a code");
    assert!(
        code == code_at(before) || code == code_at(after),
        "the RFC 6238 code of the seed"
    );
    let field = &read.fields[0];
    let left = field.expires_in.expect("a code expires");
    assert!((1..=30).contains(&left));
    assert_eq!(read.ask_again_in, Some(left));
    let seed = support::read(&p, &server, FORGE, &["totp_seed"]);
    assert_eq!(value(&seed, "totp_seed").as_deref(), Some(SEED));
    assert!(
        value(&support::read(&p, &server, FORGE, &[]), "totp_seed").is_none(),
        "only by name"
    );
}

#[test]
fn an_item_without_a_seed_reads_no_totp() {
    let (p, server) = with_password();
    assert!(read(&p, &server, BARE, &["totp"]).fields.is_empty());
}

#[test]
fn a_missing_item_is_missing_and_a_name_is_not_an_id() {
    let (p, server) = with_password();
    assert_eq!(
        read(&p, &server, ABSENT, &["password"]).outcome,
        Outcome::Missing
    );
    assert_eq!(
        read(&p, &server, TRASHED, &["password"]).outcome,
        Outcome::Missing
    );
    let before = server.seen().len();
    assert_eq!(
        read(&p, &server, "forge", &["password"]).outcome,
        Outcome::Missing
    );
    assert_eq!(server.seen().len(), before, "a name is not looked up");
}

#[test]
fn an_item_at_the_revision_the_caller_holds_is_unchanged() {
    let (p, server) = with_password();
    let mut request = guacara_api::Reading::default();
    request.item = FORGE.to_owned();
    request.unless_revision = Some(REVISION.to_owned());
    request.caller = caller();
    let read = <guacara_api::Read as guacara_api::Answer>::from_answer(
        &SecretProvider::read(&p, request, &server).expect("answers"),
    )
    .expect("a Read");
    assert!(read.fields.is_empty());
}

// --- finding --------------------------------------------------------------------------------------------------------

#[test]
fn a_listing_holds_no_value_and_names_each_items_hosts() {
    let (p, server) = with_password();
    let listed = list(&p, &server, None, None);
    assert_eq!(listed.outcome, Outcome::Done);
    assert_eq!(listed.items.len(), LISTED, "the trash is not listed");
    assert!(
        quotes_nothing(&format!("{listed:?}")),
        "a listing holds no value"
    );
    let forge = listed
        .items
        .iter()
        .find(|item| item.id == FORGE)
        .expect("forge");
    assert_eq!(forge.hosts, vec!["forge.example", "git.forge.example"]);
    assert_eq!(forge.title.as_deref(), Some("forge"));
    let names: Vec<&str> = forge
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "username",
            "password",
            "totp",
            "totp_seed",
            "uri",
            "notes",
            "Token"
        ]
    );
    assert!(
        listed
            .items
            .iter()
            .any(|item| item.id == ORG_ITEM && item.hosts == vec!["org.example"])
    );
}

#[test]
fn a_host_matches_the_whole_name_without_regard_to_case() {
    let (p, server) = with_password();
    let ids = |host: &str| -> Vec<String> {
        list(&p, &server, None, Some(host))
            .items
            .into_iter()
            .map(|item| item.id)
            .collect()
    };
    assert_eq!(ids("FORGE.example"), vec![FORGE]);
    assert_eq!(ids("git.forge.example"), vec![FORGE]);
    assert_eq!(ids("twin.example"), vec![TWIN_A]);
    assert!(ids("example").is_empty());
    assert!(ids("orge.example").is_empty());
    assert!(ids("twin.example.com").is_empty());
}

#[test]
fn a_query_keeps_what_holds_it() {
    let (p, server) = with_password();
    assert_eq!(list(&p, &server, Some("TWIN"), None).items.len(), 2);
    assert!(
        list(&p, &server, Some("no-such-thing"), None)
            .items
            .is_empty()
    );
}

#[test]
fn a_listing_pages_and_gives_each_item_once() {
    let (p, server) = with_password();
    let mut seen = Vec::new();
    let mut after = None;
    loop {
        let mut request = guacara_api::Listing::default();
        request.limit = Some(2);
        request.after = after.clone();
        request.caller = caller();
        let page = SecretProvider::list(&p, request, &server).expect("lists");
        assert!(page.items.len() <= 2);
        seen.extend(page.items.iter().map(|item| item.id.clone()));
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let count = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), count);
    assert_eq!(seen.len(), LISTED);
}

#[test]
fn look_describes_one_item_without_a_value() {
    let (p, server) = with_password();
    let looked = look(&p, &server, FORGE);
    assert_eq!(looked.outcome, Outcome::Done);
    let item = looked.item.as_ref().expect("an item");
    assert_eq!(item.id, FORGE);
    assert!(item.fields.iter().any(|field| field.name == "Token"));
    assert!(quotes_nothing(&format!("{looked:?}")));
    assert_eq!(look(&p, &server, "forge").outcome, Outcome::Missing);
}

#[test]
fn nothing_can_be_written_or_removed() {
    let (p, _) = with_password();
    let info = SecretProvider::describe(&p).expect("describes");
    assert!(!info.can_write && info.can_look && info.can_list && info.can_lock);
}

// --- failing --------------------------------------------------------------------------------------------------------

#[test]
fn a_host_with_no_network_is_unavailable_and_says_why() {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    let p = build(s);
    let read = read(&p, &NoHost, FORGE, &[]);
    assert_eq!(read.outcome, Outcome::Unavailable);
    assert!(
        read.why
            .as_deref()
            .is_some_and(|why| why.contains("no network"))
    );
    let lock = state(&p, &NoHost);
    assert_eq!(*lock_state(&lock), LockState::Unavailable);
}

#[test]
fn a_server_past_its_time_limit_is_unreachable() {
    let (p, server) = with_password();
    server.set_mode(Mode::TimeOut);
    let read = read(&p, &server, FORGE, &[]);
    assert_eq!(read.outcome, Outcome::Unreachable);
    assert!(
        read.why
            .as_deref()
            .is_some_and(|why| why.contains("in time"))
    );
}

#[test]
fn a_server_that_cannot_be_reached_is_unreachable() {
    let (p, server) = with_password();
    server.set_mode(Mode::Down);
    let read = read(&p, &server, FORGE, &[]);
    assert_eq!(read.outcome, Outcome::Unreachable);
    // The host knows whether it was the name, the way there or the certificate.
    assert_eq!(
        read.why.as_deref(),
        Some("no connection to the Bitwarden server: the server could not be reached")
    );
}

#[test]
fn garbage_from_the_server_is_an_error_that_quotes_nothing() {
    for mode in [Mode::Garbage, Mode::WrongShape] {
        let (p, server) = with_password();
        server.set_mode(mode);
        let mut request = guacara_api::Reading::default();
        request.item = FORGE.to_owned();
        request.caller = caller();
        let error = SecretProvider::read(&p, request, &server).expect_err("a fault");
        assert!(quotes_nothing(&format!("{error} {error:?}")), "{mode:?}");
    }
}

#[test]
fn an_answer_past_the_size_limit_is_an_error() {
    let (p, server) = with_password();
    server.set_mode(Mode::Oversized);
    let mut request = guacara_api::Reading::default();
    request.item = FORGE.to_owned();
    request.caller = caller();
    let error = SecretProvider::read(&p, request, &server).expect_err("a fault");
    assert!(error.to_string().contains("size limit"));
}

#[test]
fn a_tampered_item_is_a_fault_and_not_decrypted() {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    let p = build(s);
    let server = Server::tampered();
    let mut request = guacara_api::Reading::default();
    request.item = FORGE.to_owned();
    request.fields = vec!["password".to_owned()];
    request.caller = caller();
    let error = SecretProvider::read(&p, request, &server).expect_err("a fault");
    assert!(error.to_string().contains("does not verify"), "{error}");
    assert!(quotes_nothing(&format!("{error:?}")));
    // The rest of the item, and the rest of the vault, still read.
    assert_eq!(
        value(&read(&p, &server, FORGE, &["username"]), "username").as_deref(),
        Some("bot")
    );
    assert_eq!(
        value(&read(&p, &server, BARE, &[]), "password").as_deref(),
        Some("bare-password")
    );
}

#[test]
fn an_http_server_is_refused_unless_allowed_and_then_passes_through_the_host() {
    let mut s = settings();
    s.server = Some("http://vault.example.test".to_owned());
    assert!(refused(s.clone()).contains("https"));
    let mut identity = settings();
    identity.identity_url = Some("http://identity.example.test".to_owned());
    assert!(refused(identity).contains("identity_url"));
    s.allow_http = true;
    s.password = Some(Secret::new(MASTER.to_owned()));
    let p = build(s);
    let server = Server::new();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    assert!(server.seen().iter().all(|seen| seen.allow_http));
}

#[test]
fn the_identity_and_api_addresses_follow_the_server_or_the_settings() {
    let (p, server) = with_password();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    let paths: Vec<String> = server.seen().into_iter().map(|seen| seen.path).collect();
    assert!(
        paths.contains(&"/identity/accounts/prelogin".to_owned()),
        "{paths:?}"
    );
    assert!(paths.contains(&"/identity/connect/token".to_owned()));
    assert!(paths.contains(&"/api/sync?excludeDomains=true".to_owned()));

    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    s.identity_url = Some("https://login.example.test/id/".to_owned());
    s.api_url = Some("https://data.example.test/v1".to_owned());
    let p = build(s);
    let server = Server::new();
    assert_eq!(read(&p, &server, FORGE, &[]).outcome, Outcome::Done);
    let paths: Vec<String> = server.seen().into_iter().map(|seen| seen.path).collect();
    assert!(paths.contains(&"/id/connect/token".to_owned()), "{paths:?}");
    assert!(paths.contains(&"/v1/sync?excludeDomains=true".to_owned()));
}

#[test]
fn settings_are_validated() {
    let mut s = settings();
    s.timeout_secs = 0;
    assert!(refused(s).contains("timeout_secs"));
    let mut s = settings();
    s.ttl_secs = Some(0);
    assert!(refused(s).contains("ttl_secs"));
    let mut s = settings();
    s.client_id = Some(CLIENT_ID.to_owned());
    assert!(refused(s).contains("client_secret"));
    let mut s = settings();
    s.device_id = Some("not-a-uuid".to_owned());
    assert!(refused(s).contains("device_id"));
    let mut s = settings();
    s.email = Some("nobody".to_owned());
    assert!(refused(s).contains("email"));
    let mut s = settings();
    s.server = Some("vault.example.test".to_owned());
    assert!(refused(s).contains("server"));
}

#[test]
fn without_an_email_address_the_vault_is_unavailable() {
    let mut s = settings();
    s.email = None;
    let p = build(s);
    let server = Server::new();
    let done = unlock(&p, &server, Some(MASTER));
    assert_eq!(done.outcome, Outcome::Unavailable);
    assert!(done.why.as_deref().is_some_and(|why| why.contains("email")));
}

#[test]
fn the_instance_never_shows_a_secret_in_debug() {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    s.client_id = Some(CLIENT_ID.to_owned());
    s.client_secret = Some(Secret::new(CLIENT_SECRET.to_owned()));
    assert!(quotes_nothing(&format!("{s:?}")));
    let p = build(s);
    let server = Server::new();
    assert_outcome(&unlock(&p, &server, Some(MASTER)).outcome, Outcome::Done);
    assert!(quotes_nothing(&format!("{p:?}")));
}

// --- places ---------------------------------------------------------------------------------------------------------

fn places(p: &Bitwarden, server: &Server, under: Option<&str>, deep: bool) -> guacara_api::Placed {
    let mut request = guacara_api::Placing::new(caller());
    request.under = under.map(guacara_api::Place::parse);
    request.deep = deep;
    SecretProvider::places(p, request, server).expect("answers")
}

fn listed_under(p: &Bitwarden, server: &Server, under: &str, deep: bool) -> Vec<String> {
    let mut request = guacara_api::Listing::default();
    request.under = Some(guacara_api::Place::parse(under));
    request.deep = deep;
    request.caller = caller();
    let mut ids: Vec<String> = SecretProvider::list(p, request, server)
        .expect("lists")
        .items
        .into_iter()
        .map(|item| item.id)
        .collect();
    ids.sort();
    ids
}

fn place_of(p: &Bitwarden, server: &Server, id: &str) -> Vec<String> {
    look(p, server, id)
        .item
        .expect("the item")
        .places
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn folders_nest_by_their_names_and_an_organisations_items_sit_in_its_collections() {
    let (p, server) = with_password();
    assert_eq!(place_of(&p, &server, FORGE), ["Work/Servers"]);
    assert_eq!(place_of(&p, &server, BARE), ["Work"]);
    assert!(
        place_of(&p, &server, NOTE).is_empty(),
        "an item in no folder sits at the top"
    );
    assert_eq!(
        place_of(&p, &server, ORG_ITEM),
        [
            format!("{ORG_NAME}/Engineering/Backend"),
            format!("{ORG_NAME}/Engineering")
        ],
        "one place per collection, in the item's order"
    );
    assert_eq!(
        place_of(&p, &server, ORG_LOOSE),
        [ORG_NAME],
        "in no collection the account can see: the organisation itself"
    );
    let listed = list(&p, &server, None, None);
    let forge = listed
        .items
        .iter()
        .find(|item| item.id == FORGE)
        .expect("forge");
    assert_eq!(forge.places, [guacara_api::Place::new(["Work", "Servers"])]);
}

#[test]
fn places_answers_folders_organisations_and_collections_with_their_kinds() {
    let (p, server) = with_password();
    let placed = places(&p, &server, None, true);
    assert_eq!(placed.outcome, Outcome::Done);
    let found: Vec<(String, String, Option<u64>, bool)> = placed
        .places
        .iter()
        .map(|info| {
            (
                info.place.to_string(),
                info.kind.clone().unwrap_or_default(),
                info.items,
                info.writable,
            )
        })
        .collect();
    let expect = |place: &str, kind: &str, items: u64| {
        (place.to_owned(), kind.to_owned(), Some(items), false)
    };
    let mut wanted = vec![
        expect("Empty", "folder", 0),
        expect("Personal", "folder", 0),
        expect("Personal/Banking", "folder", 0),
        expect("Work", "folder", 1),
        expect("Work/Servers", "folder", 1),
        expect(ORG_NAME, "organisation", 1),
        expect(&format!("{ORG_NAME}/Empty collection"), "collection", 0),
        expect(&format!("{ORG_NAME}/Engineering"), "collection", 1),
        expect(&format!("{ORG_NAME}/Engineering/Backend"), "collection", 1),
    ];
    let mut sorted = found.clone();
    sorted.sort();
    wanted.sort();
    assert_eq!(
        sorted, wanted,
        "every place, an empty one and an unnamed parent included, none writable"
    );
    let top: Vec<String> = places(&p, &server, None, false)
        .places
        .iter()
        .map(|info| info.place.to_string())
        .collect();
    assert_eq!(top.len(), 4, "the top's own places: {top:?}");
    let beneath: Vec<String> = places(&p, &server, Some(ORG_NAME), false)
        .places
        .iter()
        .map(|info| info.place.to_string())
        .collect();
    assert_eq!(
        beneath,
        [
            format!("{ORG_NAME}/Empty collection"),
            format!("{ORG_NAME}/Engineering")
        ]
    );
    assert!(
        quotes_nothing(&format!("{placed:?}")),
        "a place holds no value"
    );
}

#[test]
fn a_listing_by_place_keeps_what_sits_there_or_beneath() {
    let (p, server) = with_password();
    assert_eq!(listed_under(&p, &server, "Work", false), [BARE]);
    let mut deep = vec![FORGE.to_owned(), BARE.to_owned()];
    deep.sort();
    assert_eq!(listed_under(&p, &server, "Work", true), deep);
    assert_eq!(listed_under(&p, &server, ORG_NAME, false), [ORG_LOOSE]);
    let mut org = vec![ORG_ITEM.to_owned(), ORG_LOOSE.to_owned()];
    org.sort();
    assert_eq!(listed_under(&p, &server, ORG_NAME, true), org);
    assert_eq!(
        listed_under(&p, &server, &format!("{ORG_NAME}/Engineering"), false),
        [ORG_ITEM]
    );
    assert!(listed_under(&p, &server, "Empty", true).is_empty());
    assert!(
        listed_under(&p, &server, "Wor", true).is_empty(),
        "whole segments only"
    );
}

#[test]
fn a_locked_vault_names_no_place() {
    let (p, server) = locked();
    let placed = places(&p, &server, None, true);
    assert_outcome(&placed.outcome, Outcome::Locked);
    assert!(placed.places.is_empty());
}
