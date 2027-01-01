//! The vault in memory: open and empty when built, sealed all the same, and locked only once it has a password.

mod support;

use guacara_api::guatiao::Value;
use guacara_api::testing::{NoHost, Setup, suite};
use guacara_api::{
    Acted, Acting, Answer, Field, Listing, Lock, Locking, Outcome, Read, Reading, SecretProvider,
    Stating, Unlocked, Unlocking, Writing, Written,
};
use guacara_secrets_file::{SET_PASSWORD, Temporary, TemporarySettings};

use support::{PASSWORD, SAFE_ACTION, map, same_password};

fn fresh() -> Temporary {
    Temporary::try_from(TemporarySettings::default()).expect("built")
}

fn act(store: &Temporary, action: &str, input: Option<Value>) -> Acted {
    let mut request = Acting::default();
    request.action = action.to_owned();
    request.input = input;
    Acted::from_answer(&store.act(request, &NoHost).expect("act answers")).expect("an Acted")
}

fn with_password() -> Temporary {
    let store = fresh();
    let acted = act(&store, SET_PASSWORD, Some(map(&[("password", PASSWORD)])));
    assert_eq!(acted.outcome, Outcome::Done);
    store
}

fn put(store: &Temporary, item: &str, value: &str) {
    let mut request = Writing::default();
    request.item = Some(item.to_owned());
    request.fields = vec![Field::new("password", value)];
    let written =
        Written::from_answer(&store.write(request, &NoHost).expect("answers")).expect("a Written");
    assert_eq!(written.outcome, Outcome::Done);
}

fn get(store: &Temporary, item: &str) -> Read {
    let mut request = Reading::default();
    request.item = item.to_owned();
    Read::from_answer(&store.read(request, &NoHost).expect("answers")).expect("a Read")
}

fn unlock(store: &Temporary, secret: &str) -> Outcome {
    let mut request = Unlocking::default();
    request.secret = Some(secret.to_owned().into());
    Unlocked::from_answer(&store.unlock(request, &NoHost).expect("answers"))
        .expect("an Unlocked")
        .outcome
}

fn state(store: &Temporary) -> Lock {
    store.state(Stating::default(), &NoHost).expect("answers")
}

#[test]
fn without_a_password_it_passes_the_suite() {
    suite::run_all(&fresh(), &Setup::new().with_places(true));
}

#[test]
fn with_a_password_it_passes_the_suite() {
    let setup = Setup::new()
        .with_places(true)
        .with_password(PASSWORD)
        .with_provider_action(SAFE_ACTION, Some(same_password()));
    suite::run_all(&with_password(), &setup);
}

#[test]
fn it_works_at_once_and_another_instance_has_nothing_of_it() {
    let store = fresh();
    put(&store, "one", "first value");
    assert_eq!(get(&store, "one").fields[0].value.expose(), "first value");

    let listed = fresh().list(Listing::default(), &NoHost).expect("answers");
    assert_eq!(listed.outcome, Outcome::Done);
    assert!(listed.items.is_empty());
}

#[test]
fn a_password_given_later_keeps_the_items_and_lets_it_lock() {
    let store = fresh();
    put(&store, "one", "first value");
    assert!(!store.describe().expect("answers").can_lock);
    assert!(store.lock(Locking::default(), &NoHost).is_err());

    let given = Some(map(&[("password", PASSWORD)]));
    assert_eq!(
        act(&store, SET_PASSWORD, given.clone()).outcome,
        Outcome::Done
    );
    assert!(store.describe().expect("answers").can_lock);
    assert_eq!(act(&store, SET_PASSWORD, given).outcome, Outcome::Conflict);
    assert_eq!(get(&store, "one").outcome, Outcome::Done);

    store.lock(Locking::default(), &NoHost).expect("locks");
    assert_eq!(get(&store, "one").outcome, Outcome::Locked);
    assert_eq!(unlock(&store, "not it"), Outcome::Refused);
    assert_eq!(unlock(&store, PASSWORD), Outcome::Done);
    assert_eq!(get(&store, "one").fields[0].value.expose(), "first value");
}

#[test]
fn it_locks_itself_only_once_it_has_a_password() {
    let after = |secs| TemporarySettings {
        locks_after_secs: Some(secs),
    };
    let store = Temporary::try_from(after(3600)).expect("built");
    assert!(state(&store).locks_in.is_none());
    act(&store, SET_PASSWORD, Some(map(&[("password", PASSWORD)])));
    assert!(state(&store).locks_in.is_some());

    assert!(Temporary::try_from(after(0)).is_err());
}
