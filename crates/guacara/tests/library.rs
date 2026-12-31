//! The library with the memory provider: each answer state, references, unlocking through another instance and
//! through the asker, loops, and a provider library loaded from a file.

// The models are `#[non_exhaustive]`: assigning their fields is how a test builds one.
#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use alloc::sync::Arc;
use core::sync::atomic::Ordering;
use core::time::Duration;
use std::sync::Mutex;

use common::{attended, control, item, plugin_library, registry, unattended};
use guacara::{Ask, Asked, Asker, Error, Guacara, InstanceSettings, Settings};
use guacara_api::guatiao::{Map, ToValue, Value};
use guacara_api::{
    Field, HoldAct, HoldPurpose, Holding, Known, Listing, LockState, Looking, Outcome, Place,
    Placing, Reading, Reference, Removing, Unlocking, Watching, Writing,
};
use guacara_secrets_memory::MemorySettings;

fn instance(provider: &str, settings: &impl ToValue) -> InstanceSettings {
    let mut config = InstanceSettings::default();
    config.provider = provider.to_owned();
    let map = <Map as guacara_api::guatiao::FromValue>::from_value(
        &settings.to_value().expect("a value"),
    )
    .expect("settings are a map");
    config.settings = map;
    config
}

fn memory(
    items: Vec<guacara_secrets_memory::SeedItem>,
    password: Option<&str>,
) -> InstanceSettings {
    instance(
        "guacara_secrets_memory",
        &MemorySettings {
            items,
            password: password.map(|p| p.to_owned().into()),
            ..MemorySettings::default()
        },
    )
}

fn build(instances: Vec<(&str, InstanceSettings)>) -> Guacara {
    let mut settings = Settings::default();
    for (name, config) in instances {
        settings.instances.insert(name.to_owned(), config);
    }
    Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .expect("builds")
}

#[test]
fn a_provider_is_found_in_a_registry_the_program_goes_on_using() {
    let mine = Arc::new(registry());
    let mut settings = Settings::default();
    let vault = memory(vec![item("mail", "password", "kept")], None);
    settings.instances.insert("vault".to_owned(), vault);
    let build = || Guacara::builder().settings(settings.clone());
    let without = build().build().expect("builds");
    let caller = unattended();
    let asked = reference("secret:vault/mail#password");
    assert!(matches!(
        without.resolve(&asked, &caller),
        Err(Error::UnknownProvider { .. })
    ));
    let with = build().lends(Arc::clone(&mine)).lends(mine).build();
    let with = with.expect("builds");
    let own = Guacara::builder().registry(registry()).build();
    let own = own.expect("builds").providers().len();
    assert_eq!(with.providers().len(), own, "one offered twice is one");
    assert!(with.settings_schema("guacara_secrets_memory").is_some());
    let read = with.resolve(&asked, &caller).expect("answers");
    assert_eq!(read.fields[0].value.expose(), "kept");
}

fn reference(text: &str) -> Reference {
    text.parse().expect("a reference")
}

struct Answers(Mutex<Vec<Asked>>, Mutex<Vec<String>>);

impl Asker for Answers {
    fn ask(&self, ask: Ask) -> Asked {
        self.1.lock().unwrap().push(ask.instance);
        self.0.lock().unwrap().pop().unwrap_or(Asked::Nobody)
    }
}

fn secret(text: &str) -> Value {
    Value::from(text)
}

#[test]
fn the_library_is_send_and_sync() {
    fn is<T: Send + Sync>() {}
    is::<Guacara>();
}

#[test]
fn a_reference_resolves_to_a_field_and_the_main_field() {
    let guacara = build(vec![(
        "vault",
        memory(vec![item("github", "password", "hunter2")], None),
    )]);
    let read = guacara
        .resolve(&reference("secret:vault/github#password"), &unattended())
        .expect("resolves");
    assert_eq!(read.outcome, Outcome::Done);
    assert_eq!(read.fields[0].value.expose(), "hunter2");
    let main = guacara
        .resolve(&reference("secret:vault/github"), &unattended())
        .expect("resolves");
    assert_eq!(main.fields[0].name, "password");
}

#[test]
fn a_missing_item_is_an_outcome_and_a_missing_field_is_an_error_naming_it() {
    let guacara = build(vec![(
        "vault",
        memory(vec![item("a", "password", "x")], None),
    )]);
    let read = guacara
        .resolve(&reference("secret:vault/nothing"), &unattended())
        .expect("answers");
    assert_eq!(read.outcome, Outcome::Missing);
    let error = guacara
        .resolve(&reference("secret:vault/a#nofield"), &unattended())
        .expect_err("no such field");
    assert_eq!(
        error,
        Error::NoField {
            instance: "vault".into(),
            item: "a".into(),
            field: Some("nofield".into())
        }
    );
}

#[test]
fn an_item_with_no_main_field_gives_nothing_and_says_so() {
    let guacara = build(vec![(
        "vault",
        memory(
            vec![guacara_secrets_memory::SeedItem {
                id: "empty".into(),
                ..Default::default()
            }],
            None,
        ),
    )]);
    let error = guacara
        .resolve(&reference("secret:vault/empty"), &unattended())
        .expect_err("nothing to give");
    assert!(matches!(error, Error::NoField { field: None, .. }));
}

#[test]
fn an_unknown_instance_is_the_librarys_own_error() {
    let guacara = build(vec![]);
    let error = guacara
        .resolve(&reference("secret:nope/x"), &unattended())
        .expect_err("unknown");
    assert_eq!(
        error,
        Error::UnknownInstance {
            name: "nope".into()
        }
    );
    assert!(guacara.state("nope", &unattended()).is_err());
}

#[test]
fn write_read_list_look_remove_go_through() {
    let guacara = build(vec![("vault", memory(vec![], None))]);
    let mut write = Writing::default();
    write.item = Some("site".into());
    write.fields = vec![guacara_api::Field::new("password", "s3cret")];
    write.caller = unattended();
    assert!(guacara.write("vault", write).unwrap().outcome.is_done());

    let mut reading = Reading::default();
    reading.item = "site".into();
    reading.caller = unattended();
    assert_eq!(
        guacara.read("vault", reading).unwrap().fields[0]
            .value
            .expose(),
        "s3cret"
    );
    let mut listing = Listing::default();
    listing.caller = unattended();
    let listed = guacara.list("vault", listing).unwrap();
    assert_eq!(listed.items[0].id, "site");
    let mut looking = Looking::default();
    looking.item = "site".into();
    looking.caller = unattended();
    assert!(guacara.look("vault", looking).unwrap().item.is_some());
    let mut removing = Removing::default();
    removing.item = "site".into();
    removing.caller = unattended();
    assert!(guacara.remove("vault", removing).unwrap().outcome.is_done());
    assert_eq!(
        guacara
            .resolve(&reference("secret:vault/site#password"), &unattended())
            .unwrap()
            .outcome,
        Outcome::Missing
    );
}

fn site(password: &str) -> Writing {
    let mut write = Writing::default();
    write.item = Some("site".into());
    write.fields = vec![Field::new("password", password)];
    write.caller = unattended();
    write
}

#[test]
fn whoever_wants_an_item_somebody_renews_waits_for_it() {
    let guacara = build(vec![("vault", memory(vec![], None))]);
    guacara.write("vault", site("one")).unwrap();
    let mut taking = Holding::new("site", HoldAct::Take, HoldPurpose::Renew);
    taking.caller = unattended();
    let first = guacara.hold("vault", &taking, Duration::ZERO).unwrap();
    let hold = first.hold.expect("held");

    let short = Duration::from_millis(50);
    let refused = guacara.hold("vault", &taking, short).unwrap();
    assert_eq!(refused.outcome, Outcome::Waiting);
    assert_eq!(refused.holders[0].name, unattended().who);

    std::thread::scope(|scope| {
        let second = scope.spawn(|| guacara.hold("vault", &taking, Duration::from_secs(30)));
        let mut renewed = site("two");
        renewed.hold = Some(hold.clone());
        assert!(guacara.write("vault", renewed).unwrap().outcome.is_done());
        let mut release = Holding::new("site", HoldAct::Release, HoldPurpose::Renew).naming(hold);
        release.caller = unattended();
        guacara.hold("vault", &release, Duration::ZERO).unwrap();
        let second = second.join().unwrap().unwrap();
        assert_eq!(second.outcome, Outcome::Done);
    });
}

#[test]
fn a_watch_ends_with_the_change_and_looks_where_the_provider_does_not_tell() {
    let guacara = build(vec![("vault", memory(vec![], None))]);
    let known = guacara.write("vault", site("one")).unwrap().revision;
    let mut watching = Watching::default();
    watching.items = vec![Known::new("site", known)];
    watching.caller = unattended();
    watching.wait_ms = Some(50);
    let none = guacara.watch("vault", watching.clone()).unwrap();
    assert!(none.outcome.is_done() && none.news.is_empty());

    watching.wait_ms = Some(30_000);
    let news = std::thread::scope(|scope| {
        let watched = scope.spawn(|| guacara.watch("vault", watching.clone()));
        let written = guacara.write("vault", site("two")).unwrap();
        let news = watched.join().unwrap().unwrap().news;
        assert_eq!(news[0].revision, written.revision);
        news
    });
    assert_eq!((news.len(), news[0].gone), (1, false));

    let mut removing = Removing::default();
    removing.item = "site".into();
    removing.caller = unattended();
    guacara.remove("vault", removing).unwrap();
    assert!(guacara.watch("vault", watching).unwrap().news[0].gone);
}

#[test]
fn a_locked_instance_is_not_opened_for_a_watch() {
    let guacara = build(vec![("vault", memory(vec![], Some("pw")))]);
    let mut watching = Watching::default();
    watching.items = vec![Known::new("site", None)];
    watching.caller = attended();
    watching.wait_ms = Some(30_000);
    let watched = guacara.watch("vault", watching).unwrap();
    assert_eq!(watched.outcome, Outcome::Locked);
    assert!(watched.needs_person);
}

#[test]
fn a_locked_instance_answers_locked_and_needs_a_person_without_an_asker() {
    let guacara = build(vec![(
        "vault",
        memory(vec![item("a", "password", "x")], Some("open sesame")),
    )]);
    let unattended_answer = guacara
        .resolve(&reference("secret:vault/a"), &unattended())
        .unwrap();
    assert_eq!(unattended_answer.outcome, Outcome::Locked);
    assert!(unattended_answer.needs_person);
    // Attended but nobody to ask: the same.
    let attended_answer = guacara
        .resolve(&reference("secret:vault/a"), &attended())
        .unwrap();
    assert_eq!(attended_answer.outcome, Outcome::Locked);
    assert!(attended_answer.needs_person);
    assert_eq!(
        guacara.state("vault", &unattended()).unwrap().state,
        LockState::Locked
    );
}

#[test]
fn an_asker_unlocks_for_an_attended_caller_only() {
    let answers = Arc::new(Answers(
        Mutex::new(vec![Asked::Answered(secret("open sesame"))]),
        Mutex::default(),
    ));
    struct Shared(Arc<Answers>);
    impl Asker for Shared {
        fn ask(&self, ask: Ask) -> Asked {
            self.0.ask(ask)
        }
    }
    let mut settings = Settings::default();
    settings.instances.insert(
        "vault".into(),
        memory(vec![item("a", "password", "x")], Some("open sesame")),
    );
    let guacara = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .asker(Shared(Arc::clone(&answers)))
        .build()
        .unwrap();
    // Unattended: the asker is never called.
    let read = guacara
        .resolve(&reference("secret:vault/a"), &unattended())
        .unwrap();
    assert_eq!(read.outcome, Outcome::Locked);
    assert!(answers.1.lock().unwrap().is_empty());
    // Attended: asked once, unlocked, read.
    let read = guacara
        .resolve(&reference("secret:vault/a"), &attended())
        .unwrap();
    assert_eq!(read.outcome, Outcome::Done);
    assert_eq!(read.fields[0].value.expose(), "x");
    assert_eq!(answers.1.lock().unwrap().as_slice(), ["vault"]);
}

#[test]
fn a_person_who_declines_leaves_it_locked() {
    for asked in [
        Asked::Declined,
        Asked::Cancelled,
        Asked::TimedOut,
        Asked::Nobody,
    ] {
        let mut settings = Settings::default();
        settings.instances.insert(
            "vault".into(),
            memory(vec![item("a", "password", "x")], Some("pw")),
        );
        let guacara = Guacara::builder()
            .registry(registry())
            .settings(settings)
            .asker(Answers(Mutex::new(vec![asked]), Mutex::default()))
            .build()
            .unwrap();
        let read = guacara
            .resolve(&reference("secret:vault/a"), &attended())
            .unwrap();
        assert_eq!(read.outcome, Outcome::Locked);
        assert!(read.needs_person);
    }
}

#[test]
fn a_wrong_unlock_secret_is_refused_as_data() {
    let guacara = build(vec![("vault", memory(vec![], Some("right")))]);
    let mut unlocking = Unlocking::default();
    unlocking.secret = Some("wrong".to_owned().into());
    unlocking.caller = unattended();
    let answer = guacara.unlock("vault", unlocking).unwrap();
    assert_eq!(answer.outcome, Outcome::Refused);
    let mut unlocking = Unlocking::default();
    unlocking.secret = Some("right".to_owned().into());
    unlocking.caller = unattended();
    assert!(
        guacara
            .unlock("vault", unlocking)
            .unwrap()
            .outcome
            .is_done()
    );
    assert_eq!(
        guacara.state("vault", &unattended()).unwrap().state,
        LockState::Unlocked
    );
    guacara.lock("vault", &unattended()).unwrap();
    assert_eq!(
        guacara.state("vault", &unattended()).unwrap().state,
        LockState::Locked
    );
}

fn chained() -> Guacara {
    let mut inner = memory(vec![item("master", "password", "open sesame")], None);
    inner.unlock_with = None;
    let mut outer = memory(vec![item("a", "password", "deep")], Some("open sesame"));
    outer.unlock_with = Some(reference("secret:keys/master#password"));
    build(vec![("keys", inner), ("vault", outer)])
}

#[test]
fn one_instance_unlocks_another_with_no_person_at_all() {
    let guacara = chained();
    let read = guacara
        .resolve(&reference("secret:vault/a"), &unattended())
        .unwrap();
    assert_eq!(read.outcome, Outcome::Done);
    assert_eq!(read.fields[0].value.expose(), "deep");
}

#[test]
fn places_and_a_listing_by_place_open_an_instance_as_any_other_call_does() {
    let mut filed = item("a", "password", "deep");
    filed.places = vec!["Work/Servers".to_owned()];
    let mut outer = memory(
        vec![filed, item("b", "password", "top")],
        Some("open sesame"),
    );
    outer.unlock_with = Some(reference("secret:keys/master#password"));
    let guacara = build(vec![
        (
            "keys",
            memory(vec![item("master", "password", "open sesame")], None),
        ),
        ("vault", outer),
    ]);
    let mut placing = Placing::new(unattended());
    placing.deep = true;
    let placed = guacara.places("vault", placing).unwrap();
    assert_eq!(placed.outcome, Outcome::Done);
    let names: Vec<String> = placed.places.iter().map(|p| p.place.to_string()).collect();
    assert_eq!(names, ["Work", "Work/Servers"]);
    let mut listing = Listing::default();
    listing.under = Some(Place::parse("Work"));
    let direct = guacara.list("vault", listing.clone()).unwrap();
    assert!(direct.items.is_empty(), "nothing sits directly in Work");
    listing.deep = true;
    let deep = guacara.list("vault", listing).unwrap();
    let ids: Vec<&str> = deep.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["a"]);
}

#[test]
fn a_locked_instance_names_no_place_to_an_unattended_caller() {
    let guacara = build(vec![(
        "vault",
        memory(vec![item("a", "password", "deep")], Some("pw")),
    )]);
    let placed = guacara.places("vault", Placing::new(unattended())).unwrap();
    assert_eq!(placed.outcome, Outcome::Locked);
    assert!(placed.needs_person);
    assert!(placed.places.is_empty());
}

#[test]
fn a_locked_unlocker_leaves_the_chain_locked_and_needing_a_person() {
    let mut outer = memory(vec![item("a", "password", "deep")], Some("pw"));
    outer.unlock_with = Some(reference("secret:keys/master"));
    let guacara = build(vec![
        (
            "keys",
            memory(vec![item("master", "password", "pw")], Some("other")),
        ),
        ("vault", outer),
    ]);
    let read = guacara
        .resolve(&reference("secret:vault/a"), &unattended())
        .unwrap();
    assert_eq!(read.outcome, Outcome::Locked);
    assert!(read.needs_person);
}

#[test]
fn a_wrong_unlock_with_secret_is_refused_and_needs_no_person() {
    let mut outer = memory(vec![item("a", "password", "deep")], Some("right"));
    outer.unlock_with = Some(reference("secret:keys/master"));
    let guacara = build(vec![
        (
            "keys",
            memory(vec![item("master", "password", "wrong")], None),
        ),
        ("vault", outer),
    ]);
    let read = guacara
        .resolve(&reference("secret:vault/a"), &attended())
        .unwrap();
    assert_eq!(read.outcome, Outcome::Refused);
    assert!(!read.needs_person);
}

#[test]
fn a_wrong_unlock_with_secret_is_sent_once_until_it_is_another_or_somebody_unlocks() {
    let mut settings = common::ProbeSettings::default();
    settings.tag = "sent-once".to_owned();
    settings.memory.items = vec![item("a", "password", "deep")];
    settings.memory.password = Some("right".to_owned().into());
    let mut outer = instance("probe", &settings);
    outer.unlock_with = Some(reference("secret:keys/master"));
    let guacara = build(vec![
        (
            "keys",
            memory(vec![item("master", "password", "wrong")], None),
        ),
        ("vault", outer),
    ]);
    let sent = || control("sent-once").unlocks.load(Ordering::SeqCst);
    let read = || {
        let read = guacara.resolve(&reference("secret:vault/a"), &unattended());
        read.unwrap().outcome
    };
    for _ in 0..3 {
        assert_eq!(read(), Outcome::Refused);
    }
    assert_eq!(sent(), 1);
    let mut typed = Unlocking::default();
    typed.secret = Some("also-wrong".to_owned().into());
    guacara.unlock("vault", typed).unwrap();
    assert_eq!(read(), Outcome::Refused);
    assert_eq!(sent(), 3, "after somebody tried, it is tried again");
    let mut writing = Writing::default();
    writing.item = Some("master".to_owned());
    writing.fields.push(Field::new("password", "right"));
    guacara.write("keys", writing).unwrap();
    assert_eq!(read(), Outcome::Done);
    assert_eq!(sent(), 4);
}

#[test]
fn a_loop_of_unlock_with_is_refused_naming_the_instances() {
    let mut a = memory(vec![], Some("pw"));
    a.unlock_with = Some(reference("secret:b/x"));
    let mut b = memory(vec![], Some("pw"));
    b.unlock_with = Some(reference("secret:a/x"));
    let mut settings = Settings::default();
    settings.instances.insert("a".into(), a);
    settings.instances.insert("b".into(), b);
    let error = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .expect_err("a circle");
    let Error::Loop { instances } = error else {
        panic!("a loop")
    };
    assert_eq!(instances, ["a", "b", "a"]);
}

#[test]
fn an_instance_that_unlocks_itself_is_a_loop() {
    let mut a = memory(vec![], Some("pw"));
    a.unlock_with = Some(reference("secret:a/x"));
    let mut settings = Settings::default();
    settings.instances.insert("a".into(), a);
    assert!(matches!(
        Guacara::builder()
            .registry(registry())
            .settings(settings)
            .build(),
        Err(Error::Loop { .. })
    ));
}

fn probe(tag: &str, system_lock: bool, api_key: Option<&str>) -> InstanceSettings {
    let mut settings = common::ProbeSettings::default();
    settings.tag = tag.to_owned();
    settings.system_lock = system_lock;
    settings.memory.items = vec![item("a", "password", "x")];
    settings.api_key = api_key.map(|k| k.to_owned().into());
    instance("probe", &settings)
}

#[test]
fn a_setting_that_is_a_secret_may_be_a_reference_read_through_another_instance() {
    let guacara = build(vec![
        (
            "keys",
            memory(vec![item("api", "password", "key-from-keys")], None),
        ),
        (
            "svc",
            probe("setting-ref", false, Some("secret:keys/api#password")),
        ),
    ]);
    guacara
        .resolve(&reference("secret:svc/a"), &unattended())
        .unwrap();
    assert_eq!(
        common::api_key_of("setting-ref"),
        Some(Some("key-from-keys".to_owned()))
    );
}

#[test]
fn a_literal_setting_is_kept_and_a_broken_reference_is_refused() {
    let guacara = build(vec![
        ("svc", probe("literal", false, Some("plain-key"))),
        ("bad", probe("broken", false, Some("secret:nothing"))),
    ]);
    guacara
        .resolve(&reference("secret:svc/a"), &unattended())
        .unwrap();
    assert_eq!(
        common::api_key_of("literal"),
        Some(Some("plain-key".to_owned()))
    );
    let error = guacara
        .resolve(&reference("secret:bad/a"), &unattended())
        .unwrap_err();
    assert!(matches!(error, Error::Settings { .. }), "{error}");
}

#[test]
fn a_setting_reference_that_loops_is_refused_at_build() {
    let mut settings = Settings::default();
    settings.instances.insert(
        "one".into(),
        probe("l1", false, Some("secret:two/x#password")),
    );
    settings.instances.insert(
        "two".into(),
        probe("l2", false, Some("secret:one/x#password")),
    );
    let error = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .unwrap_err();
    assert!(matches!(error, Error::Loop { .. }));
}

#[test]
fn a_setting_whose_source_is_locked_is_not_given() {
    let guacara = build(vec![
        (
            "keys",
            memory(vec![item("api", "password", "k")], Some("pw")),
        ),
        (
            "svc",
            probe("not-given", false, Some("secret:keys/api#password")),
        ),
    ]);
    let error = guacara
        .resolve(&reference("secret:svc/a"), &unattended())
        .unwrap_err();
    assert!(matches!(error, Error::NotGiven { .. }), "{error}");
}

#[test]
fn settings_the_schema_refuses_never_reach_the_provider() {
    let mut config = InstanceSettings::default();
    config.provider = "guacara_secrets_memory".into();
    let mut map = Map::new();
    map.set("pasword", "x");
    config.settings = map;
    let guacara = build(vec![("bad", config)]);
    let error = guacara
        .resolve(&reference("secret:bad/x"), &unattended())
        .unwrap_err();
    assert!(matches!(error, Error::Settings { .. }));
    assert!(!error.to_string().contains("pasword\":"));
}

#[test]
fn an_unknown_provider_is_an_error_and_the_other_instances_still_work() {
    let mut ghost = InstanceSettings::default();
    ghost.provider = "ghost".into();
    let guacara = build(vec![
        ("ghost", ghost),
        ("vault", memory(vec![item("a", "password", "x")], None)),
    ]);
    assert!(matches!(
        guacara.resolve(&reference("secret:ghost/a"), &unattended()),
        Err(Error::UnknownProvider { .. })
    ));
    assert!(
        guacara
            .resolve(&reference("secret:vault/a"), &unattended())
            .unwrap()
            .outcome
            .is_done()
    );
    let listed = guacara.instances(&unattended());
    assert_eq!(listed.len(), 2);
    assert!(
        listed
            .iter()
            .any(|i| i.name == "ghost" && i.why.is_some() && i.state.is_none())
    );
    assert!(
        listed
            .iter()
            .any(|i| i.name == "vault" && i.state == Some(LockState::Unlocked))
    );
}

#[test]
fn a_system_lock_is_waited_for_once_when_attended_and_never_called_when_not() {
    let guacara = build(vec![("sys", probe("system", true, None))]);
    let control = control("system");
    let read = guacara
        .resolve(&reference("secret:sys/a"), &unattended())
        .unwrap();
    assert_eq!(read.outcome, Outcome::Locked);
    assert!(read.needs_person);
    assert_eq!(control.unlocks.load(Ordering::SeqCst), 0);

    let read = guacara
        .resolve(&reference("secret:sys/a"), &attended())
        .unwrap();
    assert_eq!(read.outcome, Outcome::Waiting);
    assert!(!read.needs_person);
    assert_eq!(control.unlocks.load(Ordering::SeqCst), 1);

    control.system_open.store(true, Ordering::SeqCst);
    let read = guacara
        .resolve(&reference("secret:sys/a"), &attended())
        .unwrap();
    assert_eq!(read.outcome, Outcome::Done);
}

#[test]
fn a_window_of_the_system_is_waited_for_where_the_host_says_so() {
    let told = Arc::new(Mutex::new(Vec::new()));
    let waiting = |tag: &'static str, most: u64| {
        let mut settings = Settings::default();
        let sys = probe(tag, true, None);
        settings.instances.insert("sys".to_owned(), sys);
        let told = Arc::clone(&told);
        Guacara::builder()
            .registry(registry())
            .settings(settings)
            .waits_for_window(Duration::from_millis(most), move |instance| {
                told.lock().unwrap().push(instance.to_owned());
                if most > 1000 {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(100));
                        control(tag).system_open.store(true, Ordering::SeqCst);
                    });
                }
            })
            .build()
            .expect("builds")
    };
    let wanted = reference("secret:sys/a");
    let guacara = waiting("window-read", 20_000);
    // Nobody is there to answer a window.
    let read = guacara.resolve(&wanted, &unattended()).unwrap();
    assert_eq!(read.outcome, Outcome::Locked);
    assert!(told.lock().unwrap().is_empty());
    let read = guacara.resolve(&wanted, &attended()).unwrap();
    assert_eq!(read.outcome, Outcome::Done);
    assert_eq!(*told.lock().unwrap(), ["sys"]);
    assert_eq!(control("window-read").unlocks.load(Ordering::SeqCst), 1);

    let guacara = waiting("window-unlock", 20_000);
    let mut unlocking = Unlocking::default();
    unlocking.caller = attended();
    let unlocked = guacara.unlock("sys", unlocking).unwrap();
    assert_eq!(unlocked.outcome, Outcome::Done);
    assert!(unlocked.lock.is_some_and(|lock| lock.state.is_unlocked()));

    // One that nobody answers in time leaves the answer as it was.
    let guacara = waiting("window-late", 10);
    let read = guacara.resolve(&wanted, &attended()).unwrap();
    assert_eq!(read.outcome, Outcome::Waiting);
    assert_eq!(control("window-late").unlocks.load(Ordering::SeqCst), 1);
}

#[test]
fn a_system_that_cannot_be_asked_ahead_answers_locked_for_a_person_when_attended() {
    let mut settings = common::ProbeSettings::default();
    settings.tag = "system-by-use".to_owned();
    settings.system_lock = true;
    settings.system_by_use = true;
    settings.memory.items = vec![item("a", "password", "x")];
    let guacara = build(vec![("sys", instance("probe", &settings))]);
    let control = control("system-by-use");
    let read = guacara
        .resolve(&reference("secret:sys/a"), &attended())
        .unwrap();
    assert_eq!(read.outcome, Outcome::Locked);
    assert!(
        read.needs_person,
        "the provider's own answer reaches the caller"
    );
    assert_eq!(control.unlocks.load(Ordering::SeqCst), 1);
}

#[test]
fn providers_lists_what_is_offered_and_instances_never_a_setting() {
    let guacara = build(vec![(
        "vault",
        memory(vec![item("a", "password", "TOP-SECRET-MARK")], Some("pw")),
    )]);
    let providers = guacara.providers();
    assert!(
        providers
            .iter()
            .any(|p| p.id == "guacara_secrets_memory" && p.available)
    );
    assert!(providers.iter().any(|p| p.id == "probe"));
    let listed = format!("{:?} {:?}", guacara.instances(&unattended()), guacara);
    assert!(!listed.contains("TOP-SECRET-MARK") && !listed.contains("pw\""));
}

#[test]
fn a_provider_library_loads_from_a_directory_beside_the_test_binary() {
    let library = plugin_library();
    let mut settings = Settings::default();
    settings.libraries = vec![library.parent().unwrap().to_owned()];
    settings.instances.insert(
        "vault".into(),
        memory(vec![item("a", "password", "from-plugin")], None),
    );
    let guacara = Guacara::builder().settings(settings).build().unwrap();
    assert!(
        guacara
            .report()
            .loaded
            .iter()
            .any(|l| l.source.contains("guacara_secrets_memory_plugin")),
        "{:?}",
        guacara.report()
    );
    let read = guacara
        .resolve(&reference("secret:vault/a"), &unattended())
        .unwrap();
    assert_eq!(read.fields[0].value.expose(), "from-plugin");
    // Scanning the directory twice reports a skip, and nothing fails.
    assert!(
        guacara.report().failed.is_empty(),
        "{:?}",
        guacara.report().failed
    );
}

#[test]
fn an_unreadable_library_directory_is_reported_and_takes_nothing_down() {
    let mut settings = Settings::default();
    settings.libraries = vec!["/no/such/place/at/all".into()];
    settings
        .instances
        .insert("vault".into(), memory(vec![], None));
    let guacara = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .unwrap();
    assert!(!guacara.report().is_clean());
    assert!(guacara.state("vault", &unattended()).is_ok());
}
