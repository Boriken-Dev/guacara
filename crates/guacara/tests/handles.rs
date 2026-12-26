//! Several handles on one library: what they share, what is each one's own, and one that opens nothing.

extern crate alloc;

mod common;

use core::sync::atomic::Ordering;

use common::{ProbeSettings, attended, control, instance, item, registry};
use guacara::{Ask, Asked, Asker, CacheSettings, Guacara, Settings};
use guacara_api::guatiao::{Secret, ToValue, Value};
use guacara_api::{LockState, Outcome, Reading, Unlocking};
use guacara_secrets_memory::MemorySettings;

struct Gives(&'static str);

impl Asker for Gives {
    fn ask(&self, _ask: Ask) -> Asked {
        Asked::Answered(Value::from(self.0))
    }
}

struct Never;

impl Asker for Never {
    fn ask(&self, ask: Ask) -> Asked {
        panic!("a person was asked: {}", ask.title)
    }
}

fn probe(tag: &str, value: &str, password: Option<&str>) -> guacara::InstanceSettings {
    let settings = ProbeSettings {
        tag: tag.to_owned(),
        memory: MemorySettings {
            password: password.map(|text| Secret::new(text.to_owned())),
            items: vec![item("mail", "password", value)],
            ..MemorySettings::default()
        },
        ..ProbeSettings::default()
    };
    instance("probe", settings.to_value().unwrap())
}

fn library(settings: Settings) -> Guacara {
    Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .expect("built")
}

fn mail() -> Reading {
    let mut reading = Reading::default();
    reading.item = "mail".to_owned();
    reading.caller = attended();
    reading
}

fn state(guacara: &Guacara, name: &str) -> LockState {
    guacara.state(name, &attended()).expect("a state").state
}

#[test]
fn a_handle_has_its_own_asker_and_shares_the_locks() {
    let mut settings = Settings::default();
    settings
        .instances
        .insert("vault".into(), probe("handles-share", "one", Some("open")));
    let window = library(settings);
    let asking = window.clone().with_asker(Gives("open"));
    let shut = window.read("vault", mail()).unwrap();
    assert_eq!(shut.outcome, Outcome::Locked, "nobody to ask here");
    assert_eq!(asking.read("vault", mail()).unwrap().outcome, Outcome::Done);
    assert_eq!(state(&window, "vault"), LockState::Unlocked);
    window.lock("vault", &attended()).unwrap();
    assert_eq!(state(&asking, "vault"), LockState::Locked);
}

#[test]
fn a_handle_without_unlocking_opens_nothing_in_any_way() {
    let mut settings = Settings::default();
    settings
        .instances
        .insert("keys".into(), probe("handles-keys", "open", None));
    let mut kept = probe("handles-kept", "one", Some("open"));
    kept.unlock_with = Some("secret:keys/mail#password".parse().unwrap());
    settings.instances.insert("kept".into(), kept);
    settings
        .instances
        .insert("asks".into(), probe("handles-asks", "two", Some("open")));
    let system = ProbeSettings {
        tag: "handles-system".to_owned(),
        system_lock: true,
        ..ProbeSettings::default()
    };
    settings.instances.insert(
        "system".into(),
        instance("probe", system.to_value().unwrap()),
    );
    let window = library(settings);
    let served = window.clone().with_asker(Never).without_unlocking();
    for name in ["kept", "asks", "system"] {
        let read = served.read(name, mail()).unwrap();
        assert_eq!(read.outcome, Outcome::Locked, "{name}");
        assert!(read.needs_person, "{name}");
        assert_eq!(state(&served, name), LockState::Locked, "{name}");
    }
    assert_eq!(control("handles-system").unlocks.load(Ordering::SeqCst), 0);
    assert_eq!(served.read("keys", mail()).unwrap().outcome, Outcome::Done);
    // Opened by the window, it answers this handle too.
    let mut unlocking = Unlocking::default();
    unlocking.secret = Some(Secret::new("open".to_owned()));
    unlocking.caller = attended();
    window.unlock("asks", unlocking).unwrap();
    assert_eq!(served.read("asks", mail()).unwrap().outcome, Outcome::Done);
}

#[test]
fn what_an_old_handle_reads_is_not_kept_for_the_instance_that_took_the_name() {
    let mut settings = Settings {
        cache: CacheSettings {
            enabled: true,
            ..CacheSettings::default()
        },
        ..Settings::default()
    };
    settings
        .instances
        .insert("vault".into(), probe("handles-old", "old", None));
    settings
        .instances
        .insert("next".into(), probe("handles-next", "new", None));
    let mut window = library(settings);
    let old = window.clone();
    window
        .set_instance(
            "vault",
            probe("handles-new", "secret:next/mail#password", None),
        )
        .unwrap();
    let value = |handle: &Guacara| {
        let read = handle.read("vault", mail()).unwrap();
        read.fields[0].value.expose().clone()
    };
    assert_eq!(value(&old), "old");
    assert_eq!(value(&window), "new");
}
