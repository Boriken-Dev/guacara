//! The provider against a stand-in for the host running `bw`: locked, unlocked and unauthenticated, what a read
//! gives, how items are found, and how a failing program is told apart.
#![allow(
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

mod support;

use guacara_api::guatiao::Secret;
use guacara_api::{Answer, LockState, Outcome, SecretProvider};
use support::*;

#[test]
fn a_vault_that_is_locked_says_so_and_takes_the_master_password() {
    let (p, bw) = locked();
    let lock = state(&p, &bw);
    assert_eq!(lock.state, LockState::Locked);
    assert!(lock.takes_secret);
    assert_eq!(read(&p, &bw, FORGE, &["password"]).outcome, Outcome::Locked);
}

#[test]
fn an_unauthenticated_cli_is_unavailable_with_a_reason() {
    let p = build(settings());
    let bw = FakeBw::new(None, false);
    let lock = state(&p, &bw);
    assert_eq!(lock.state, LockState::Unavailable);
    assert!(lock.why.is_some_and(|why| why.contains("not logged in")));
}

#[test]
fn unlocking_with_the_master_password_opens_the_vault_and_keeps_the_session_in_memory() {
    let (p, bw) = locked();
    let done = unlock(&p, &bw, Some(MASTER));
    assert_eq!(done.outcome, Outcome::Done);
    assert_eq!(state(&p, &bw).state, LockState::Unlocked);
    let read = read(&p, &bw, FORGE, &["password"]);
    assert_eq!(read.outcome, Outcome::Done);
    assert_eq!(value(&read, "password").as_deref(), Some(ITEM_PASSWORD));
    assert_eq!(bw.count("unlock"), 1);
}

#[test]
fn a_wrong_master_password_is_refused_and_nothing_quotes_it() {
    let (p, bw) = locked();
    let done = unlock(&p, &bw, Some("not-the-planted-master"));
    assert_eq!(done.outcome, Outcome::Refused);
    assert!(!format!("{done:?}").contains("not-the-planted-master"));
    assert_eq!(state(&p, &bw).state, LockState::Locked);
}

#[test]
fn an_unlock_without_a_secret_asks_for_one() {
    let (p, bw) = locked();
    assert_eq!(unlock(&p, &bw, None).outcome, Outcome::Locked);
    assert_eq!(bw.count("unlock"), 0);
}

#[test]
fn lock_forgets_the_session_and_stays_locked_until_a_caller_unlocks() {
    let (p, bw) = with_password();
    assert_eq!(read(&p, &bw, FORGE, &["username"]).outcome, Outcome::Done);
    let lock = p.lock(guacara_api::Locking::new(caller()), &bw).unwrap();
    assert_eq!(lock.state, LockState::Locked);
    assert_eq!(read(&p, &bw, FORGE, &["username"]).outcome, Outcome::Locked);
    assert_eq!(unlock(&p, &bw, Some(MASTER)).outcome, Outcome::Done);
    assert_eq!(read(&p, &bw, FORGE, &["username"]).outcome, Outcome::Done);
}

#[test]
fn a_session_in_the_settings_reads_with_no_login_or_unlock() {
    let mut s = settings();
    s.session = Some(Secret::new(SESSION.to_owned()));
    let p = build(s);
    let bw = FakeBw::new(None, true);
    let read = read(&p, &bw, FORGE, &["username"]);
    assert_eq!(value(&read, "username").as_deref(), Some("bot"));
    assert_eq!(bw.count("unlock") + bw.count("login"), 0);
}

#[test]
fn many_reads_log_in_and_unlock_once() {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    s.client_id = Some("user.test".to_owned());
    s.client_secret = Some(Secret::new(CLIENT_SECRET.to_owned()));
    let p = build(s);
    let bw = FakeBw::new(None, false);
    for _ in 0..3 {
        assert_eq!(read(&p, &bw, FORGE, &["password"]).outcome, Outcome::Done);
        assert_eq!(read(&p, &bw, BARE, &["password"]).outcome, Outcome::Done);
    }
    assert_eq!(bw.count("login"), 1);
    assert_eq!(bw.count("unlock"), 1);
}

#[test]
fn a_session_that_lapsed_is_replaced_once_from_the_password() {
    let (p, bw) = with_password();
    assert_eq!(read(&p, &bw, FORGE, &["password"]).outcome, Outcome::Done);
    bw.expire_sessions();
    assert_eq!(read(&p, &bw, FORGE, &["password"]).outcome, Outcome::Done);
    assert_eq!(bw.count("unlock"), 2);
}

#[test]
fn a_lapsed_session_with_no_password_is_locked_again() {
    let (p, bw) = locked();
    unlock(&p, &bw, Some(MASTER));
    bw.expire_sessions();
    assert_eq!(read(&p, &bw, FORGE, &["password"]).outcome, Outcome::Locked);
}

#[test]
fn each_field_of_an_item_reads() {
    let (p, bw) = with_password();
    let read = read(
        &p,
        &bw,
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
}

#[test]
fn a_read_naming_no_field_gives_the_password_and_a_note_gives_its_notes() {
    let (p, bw) = with_password();
    assert_eq!(
        value(&read(&p, &bw, FORGE, &[]), "password").as_deref(),
        Some(ITEM_PASSWORD)
    );
    assert_eq!(
        value(&read(&p, &bw, NOTE, &[]), "notes").as_deref(),
        Some("only a note")
    );
}

#[test]
fn totp_reads_the_current_code_with_the_seconds_it_lasts_and_the_seed_stays_apart() {
    let (p, bw) = with_password();
    let read = read(&p, &bw, FORGE, &["totp"]);
    assert_eq!(value(&read, "totp").as_deref(), Some("123456"));
    let field = &read.fields[0];
    let left = field.expires_in.expect("a code expires");
    assert!((1..=30).contains(&left));
    assert_eq!(read.ask_again_in, Some(left));
    let seed = support::read(&p, &bw, FORGE, &["totp_seed"]);
    assert_eq!(value(&seed, "totp_seed").as_deref(), Some(SEED));
}

#[test]
fn an_item_without_a_seed_reads_no_totp() {
    let (p, bw) = with_password();
    assert!(read(&p, &bw, BARE, &["totp"]).fields.is_empty());
}

#[test]
fn a_missing_item_is_missing_and_a_name_is_not_an_id() {
    let (p, bw) = with_password();
    assert_eq!(
        read(&p, &bw, ABSENT, &["password"]).outcome,
        Outcome::Missing
    );
    let before = bw.count("get");
    assert_eq!(
        read(&p, &bw, "forge", &["password"]).outcome,
        Outcome::Missing
    );
    assert_eq!(bw.count("get"), before, "a name is not looked up");
}

#[test]
fn an_item_at_the_revision_the_caller_holds_is_unchanged() {
    let (p, bw) = with_password();
    let mut request = guacara_api::Reading::default();
    request.item = FORGE.to_owned();
    request.unless_revision = Some(REVISION.to_owned());
    request.caller = caller();
    let read =
        guacara_api::Read::from_answer(&SecretProvider::read(&p, request, &bw).unwrap()).unwrap();
    assert!(read.fields.is_empty());
}

#[test]
fn a_listing_holds_no_value_and_names_each_items_hosts() {
    let (p, bw) = with_password();
    let listed = list(&p, &bw, None, None);
    assert_eq!(listed.outcome, Outcome::Done);
    assert_eq!(listed.items.len(), 5);
    let text = format!("{listed:?}");
    for planted in ALL {
        assert!(!text.contains(planted), "a listing holds no value");
    }
    let forge = listed.items.iter().find(|item| item.id == FORGE).unwrap();
    assert_eq!(forge.hosts, vec!["forge.example", "git.forge.example"]);
    assert_eq!(forge.title.as_deref(), Some("forge"));
}

#[test]
fn a_host_matches_the_whole_name_without_regard_to_case() {
    let (p, bw) = with_password();
    let ids = |host: &str| -> Vec<String> {
        list(&p, &bw, None, Some(host))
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
    let (p, bw) = with_password();
    let found = list(&p, &bw, Some("TWIN"), None);
    assert_eq!(found.items.len(), 2);
    assert!(list(&p, &bw, Some("no-such-thing"), None).items.is_empty());
}

#[test]
fn a_listing_pages_and_gives_each_item_once() {
    let (p, bw) = with_password();
    let mut seen = Vec::new();
    let mut after = None;
    loop {
        let mut request = guacara_api::Listing::default();
        request.limit = Some(2);
        request.after = after.clone();
        request.caller = caller();
        let page = guacara_api::SecretProvider::list(&p, request, &bw).unwrap();
        seen.extend(page.items.iter().map(|item| item.id.clone()));
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 5);
}

#[test]
fn look_describes_one_item_without_a_value() {
    let (p, bw) = with_password();
    let mut request = guacara_api::Looking::default();
    request.item = FORGE.to_owned();
    request.caller = caller();
    let looked = guacara_api::SecretProvider::look(&p, request, &bw).unwrap();
    assert_eq!(looked.outcome, Outcome::Done);
    let item = looked.item.as_ref().unwrap();
    assert_eq!(item.id, FORGE);
    assert!(item.fields.iter().any(|field| field.name == "Token"));
    let text = format!("{looked:?}");
    for planted in ALL {
        assert!(!text.contains(planted));
    }
}

#[test]
fn nothing_can_be_written_or_removed() {
    let (p, _) = with_password();
    let info = guacara_api::SecretProvider::describe(&p).unwrap();
    assert!(!info.can_write && info.can_look && info.can_list && info.can_lock);
}

#[test]
fn a_program_that_does_not_start_is_unavailable() {
    let (p, bw) = locked();
    bw.set_mode(Mode::Dead);
    let lock = state(&p, &bw);
    assert_eq!(lock.state, LockState::Unavailable);
}

#[test]
fn a_program_stopped_for_taking_too_long_is_unreachable() {
    let (p, bw) = with_password();
    bw.set_mode(Mode::TimesOut);
    assert_eq!(
        read(&p, &bw, FORGE, &["password"]).outcome,
        Outcome::Unreachable
    );
    assert_eq!(list(&p, &bw, None, None).outcome, Outcome::Unreachable);
}

#[test]
fn garbage_from_the_program_is_an_error_that_quotes_nothing() {
    let (p, bw) = with_password();
    bw.set_mode(Mode::Garbage);
    let error = guacara_api::SecretProvider::read(
        &p,
        {
            let mut r = guacara_api::Reading::default();
            r.item = FORGE.to_owned();
            r
        },
        &bw,
    )
    .err()
    .expect("an answer that is not JSON is the provider's error");
    assert!(!error.message().contains("not what bw prints"));
}

#[test]
fn the_server_is_set_while_logged_out_and_refused_when_the_cli_is_elsewhere() {
    let mut s = settings();
    s.server = Some("https://vault.example".to_owned());
    s.password = Some(Secret::new(MASTER.to_owned()));
    s.client_id = Some("user.test".to_owned());
    s.client_secret = Some(Secret::new(CLIENT_SECRET.to_owned()));
    let p = build(s.clone());
    let bw = FakeBw::new(None, false);
    assert_eq!(read(&p, &bw, FORGE, &["password"]).outcome, Outcome::Done);
    assert_eq!(bw.server().as_deref(), Some("https://vault.example"));

    let p = build(s);
    let other = FakeBw::new(Some("https://elsewhere.example"), true);
    assert_eq!(
        read(&p, &other, FORGE, &["password"]).outcome,
        Outcome::Unavailable
    );
    assert_eq!(other.server().as_deref(), Some("https://elsewhere.example"));
}

#[test]
fn settings_are_validated() {
    let bad = |edit: &dyn Fn(&mut guacara_secrets_bitwarden::BitwardenSettings)| {
        let mut s = settings();
        edit(&mut s);
        refused(s)
    };
    assert!(bad(&|s| s.program = " ".into()).contains("program"));
    assert!(bad(&|s| s.timeout_secs = 0).contains("timeout_secs"));
    assert!(bad(&|s| s.server = Some("http://vault.example".into())).contains("https"));
    assert!(bad(&|s| s.server = Some("vault.example".into())).contains("https"));
    assert!(bad(&|s| s.client_id = Some("user.x".into())).contains("client_id"));
    assert!(bad(&|s| s.data_dir = Some(" ".into())).contains("data_dir"));
    assert!(
        bad(&|s| {
            s.session = Some(Secret::new("a".into()));
            s.password = Some(Secret::new("b".into()));
        })
        .contains("not both")
    );
    let mut ok = settings();
    ok.server = Some("http://vault.example/".into());
    ok.allow_http = true;
    build(ok);
}

#[test]
fn the_instance_never_shows_a_secret_in_debug() {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    s.session = None;
    s.client_id = Some("user.test".to_owned());
    s.client_secret = Some(Secret::new(CLIENT_SECRET.to_owned()));
    assert!(!format!("{s:?}").contains(MASTER));
    assert!(!format!("{s:?}").contains(CLIENT_SECRET));
    assert!(!format!("{:?}", build(s)).contains(MASTER));
}

#[test]
fn no_secret_is_in_an_argument() {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    s.client_id = Some("user.test".to_owned());
    s.client_secret = Some(Secret::new(CLIENT_SECRET.to_owned()));
    let p = build(s);
    let bw = FakeBw::new(None, false);
    read(&p, &bw, FORGE, &["password", "totp"]);
    let args = format!("{:?}", bw.calls());
    for planted in ALL {
        assert!(!args.contains(planted), "an argument holds {planted}");
    }
    assert!(
        bw.carried().iter().any(|value| value == MASTER),
        "the password travels in the environment"
    );
}
