//! The cache in memory, with a probe that counts the reads that reach its provider.

// The models are `#[non_exhaustive]`: assigning their fields is how a test builds one.
#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use alloc::sync::Arc;
use core::sync::atomic::Ordering;
use core::time::Duration;
use std::sync::Mutex;
use std::time::Instant;

use common::{Control, ProbeSettings, control, item, registry, unattended};
use guacara::{CacheSettings, Guacara, InstanceSettings, Settings};
use guacara_api::guatiao::{FromValue, Map, ToValue};
use guacara_api::testing::NoHost;
use guacara_api::{Acting, Outcome, Reading, Reference, SecretProvider, Unlocking, Writing};

struct Rig {
    guacara: Guacara,
    control: Arc<Control>,
    offset: Arc<Mutex<Duration>>,
}

impl Rig {
    fn advance(&self, seconds: u64) {
        *self.offset.lock().unwrap() += Duration::from_secs(seconds);
    }

    fn resolve(&self, text: &str) -> guacara_api::Read {
        let reference: Reference = text.parse().unwrap();
        self.guacara.resolve(&reference, &unattended()).unwrap()
    }

    fn reads(&self) -> usize {
        self.control.reads.load(Ordering::SeqCst)
    }
}

fn rig(tag: &str, cache: CacheSettings, password: Option<&str>, lendable: bool) -> Rig {
    let mut probe = ProbeSettings::default();
    probe.tag = tag.to_owned();
    probe.memory.items = vec![
        item("site", "password", "v1"),
        item("other", "password", "o1"),
    ];
    if lendable {
        probe.memory.items[0].lendable = true;
    }
    probe.memory.password = password.map(|p| p.to_owned().into());
    let mut config = InstanceSettings::default();
    config.provider = "probe".into();
    config.settings = <Map as FromValue>::from_value(&probe.to_value().unwrap()).unwrap();
    let mut settings = Settings::default();
    settings.instances.insert("svc".into(), config);
    settings.cache = cache;
    let offset = Arc::new(Mutex::new(Duration::ZERO));
    let base = Instant::now();
    let clock_offset = Arc::clone(&offset);
    let guacara = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .clock(move || base + *clock_offset.lock().unwrap())
        .build()
        .unwrap();
    Rig {
        guacara,
        control: control(tag),
        offset,
    }
}

fn on() -> CacheSettings {
    CacheSettings {
        enabled: true,
        ..CacheSettings::default()
    }
}

#[test]
fn the_cache_is_off_unless_the_settings_turn_it_on() {
    let rig = rig("off", CacheSettings::default(), None, false);
    rig.control.ask_again_in.store(60, Ordering::SeqCst);
    rig.control.expires_in.store(120, Ordering::SeqCst);
    rig.resolve("secret:svc/site");
    rig.resolve("secret:svc/site");
    assert_eq!(rig.reads(), 2);
}

#[test]
fn two_resolves_inside_the_hint_make_one_read_and_a_later_one_asks_again() {
    let rig = rig("hint", on(), None, false);
    rig.control.ask_again_in.store(60, Ordering::SeqCst);
    rig.control.expires_in.store(600, Ordering::SeqCst);
    let first = rig.resolve("secret:svc/site#password");
    let second = rig.resolve("secret:svc/site#password");
    assert_eq!(rig.reads(), 1);
    assert_eq!(
        first.fields[0].value.expose(),
        second.fields[0].value.expose()
    );
    assert!(second.expires_in.is_some());

    rig.advance(30);
    rig.resolve("secret:svc/site#password");
    assert_eq!(rig.reads(), 1, "still inside the hint");
    rig.advance(31);
    let third = rig.resolve("secret:svc/site#password");
    assert_eq!(rig.reads(), 2, "past the hint the provider is asked again");
    assert_eq!(
        third.fields[0].value.expose(),
        "v1",
        "unchanged keeps the entry"
    );
    // The entry's times count from the renewal.
    rig.resolve("secret:svc/site#password");
    assert_eq!(rig.reads(), 2);
}

#[test]
fn an_entry_never_outlives_its_end() {
    let rig = rig("end", on(), None, false);
    rig.control.expires_in.store(10, Ordering::SeqCst);
    rig.resolve("secret:svc/site");
    rig.advance(9);
    rig.resolve("secret:svc/site");
    assert_eq!(rig.reads(), 1);
    rig.advance(1);
    rig.resolve("secret:svc/site");
    assert_eq!(rig.reads(), 2, "ended at expires_in");
}

#[test]
fn a_field_that_ends_sooner_ends_the_entry() {
    let rig = rig("field-end", on(), None, false);
    rig.control.expires_in.store(100, Ordering::SeqCst);
    rig.control.field_expires_in.store(5, Ordering::SeqCst);
    rig.resolve("secret:svc/site");
    rig.advance(5);
    rig.resolve("secret:svc/site");
    assert_eq!(rig.reads(), 2);
}

#[test]
fn the_hosts_ceiling_ends_an_entry_the_provider_would_keep() {
    let rig = rig(
        "ceiling",
        CacheSettings {
            ceiling: 20,
            ..on()
        },
        None,
        false,
    );
    rig.control.expires_in.store(1000, Ordering::SeqCst);
    rig.resolve("secret:svc/site");
    rig.advance(19);
    rig.resolve("secret:svc/site");
    assert_eq!(rig.reads(), 1);
    rig.advance(1);
    rig.resolve("secret:svc/site");
    assert_eq!(rig.reads(), 2);
}

#[test]
fn an_answer_with_no_end_of_its_own_lives_until_the_ceiling() {
    let rig = rig(
        "no-end",
        CacheSettings {
            ceiling: 30,
            ..on()
        },
        None,
        false,
    );
    rig.resolve("secret:svc/site");
    rig.advance(29);
    rig.resolve("secret:svc/site");
    assert_eq!(rig.reads(), 1);
    rig.advance(1);
    rig.resolve("secret:svc/site");
    assert_eq!(rig.reads(), 2);
}

#[test]
fn a_changed_revision_replaces_the_entry() {
    let rig = rig("rotate", on(), None, false);
    rig.control.ask_again_in.store(10, Ordering::SeqCst);
    rig.control.expires_in.store(600, Ordering::SeqCst);
    assert_eq!(
        rig.resolve("secret:svc/site#password").fields[0]
            .value
            .expose(),
        "v1"
    );
    // The provider's value is rotated behind the library's back.
    let memory = rig.control.memory.lock().unwrap().clone().unwrap();
    let mut write = Writing::default();
    write.item = Some("site".into());
    write.fields = vec![guacara_api::Field::new("password", "v2")];
    memory.write(write, &NoHost).unwrap();
    assert_eq!(
        rig.resolve("secret:svc/site#password").fields[0]
            .value
            .expose(),
        "v1",
        "inside the hint the old entry answers"
    );
    rig.advance(11);
    assert_eq!(
        rig.resolve("secret:svc/site#password").fields[0]
            .value
            .expose(),
        "v2",
        "after the hint the rotation is seen"
    );
    assert_eq!(
        rig.resolve("secret:svc/site#password").fields[0]
            .value
            .expose(),
        "v2"
    );
    assert_eq!(rig.reads(), 2);
}

#[test]
fn a_write_through_the_library_drops_what_it_held_of_the_item() {
    let rig = rig("write", on(), None, false);
    rig.control.expires_in.store(600, Ordering::SeqCst);
    rig.resolve("secret:svc/site#password");
    let mut write = Writing::default();
    write.item = Some("site".into());
    write.fields = vec![guacara_api::Field::new("password", "v2")];
    write.caller = unattended();
    rig.guacara.write("svc", write).unwrap();
    assert_eq!(
        rig.resolve("secret:svc/site#password").fields[0]
            .value
            .expose(),
        "v2"
    );
}

#[test]
fn an_unreachable_provider_is_answered_from_the_entry_only_when_allowed_and_not_ended() {
    for (allowed, advance, answered) in [(true, 20, true), (false, 20, false), (true, 200, false)] {
        let rig = rig(
            &format!("unreachable-{allowed}-{advance}"),
            CacheSettings {
                serve_when_unreachable: allowed,
                ..on()
            },
            None,
            false,
        );
        rig.control.ask_again_in.store(10, Ordering::SeqCst);
        rig.control.expires_in.store(100, Ordering::SeqCst);
        rig.resolve("secret:svc/site#password");
        rig.control.unreachable.store(true, Ordering::SeqCst);
        rig.advance(advance);
        let read = rig.resolve("secret:svc/site#password");
        if answered {
            assert_eq!(read.outcome, Outcome::Done);
            assert_eq!(read.fields[0].value.expose(), "v1");
        } else {
            assert_eq!(read.outcome, Outcome::Unreachable);
        }
    }
}

#[test]
fn nothing_is_answered_after_lock() {
    let rig = rig("lock", on(), Some("pw"), false);
    let mut unlocking = Unlocking::default();
    unlocking.secret = Some("pw".to_owned().into());
    unlocking.caller = unattended();
    rig.guacara.unlock("svc", unlocking).unwrap();
    rig.control.expires_in.store(600, Ordering::SeqCst);
    assert!(rig.resolve("secret:svc/site#password").outcome.is_done());
    assert!(rig.resolve("secret:svc/site#password").outcome.is_done());
    assert_eq!(rig.reads(), 1);
    rig.guacara.lock("svc", &unattended()).unwrap();
    let after = rig.resolve("secret:svc/site#password");
    assert_eq!(after.outcome, Outcome::Locked);
    assert!(after.fields.is_empty());
}

#[test]
fn a_read_under_a_lease_is_never_kept() {
    let rig = rig("lease", on(), None, true);
    rig.control.expires_in.store(600, Ordering::SeqCst);
    let mut acting = Acting::default();
    acting.item = Some("site".into());
    acting.action = guacara_secrets_memory::CHECK_OUT.into();
    acting.caller = unattended();
    let lease = rig
        .guacara
        .act("svc", acting, &unattended())
        .unwrap()
        .lease
        .expect("a lease");
    for _ in 0..2 {
        let mut reading = Reading::default();
        reading.item = "site".into();
        reading.fields = vec!["password".into()];
        reading.lease = Some(lease.clone());
        reading.caller = unattended();
        assert!(rig.guacara.read("svc", reading).unwrap().outcome.is_done());
    }
    assert_eq!(rig.reads(), 2);
    // And what the leased reads saw is not there for a plain one.
    rig.resolve("secret:svc/site#password");
    assert_eq!(rig.reads(), 3);
}

#[test]
fn the_cache_holds_no_more_than_it_is_allowed() {
    let rig = rig(
        "bounded",
        CacheSettings {
            max_entries: 1,
            ..on()
        },
        None,
        false,
    );
    rig.control.expires_in.store(600, Ordering::SeqCst);
    rig.resolve("secret:svc/site#password");
    rig.resolve("secret:svc/other#password");
    rig.resolve("secret:svc/other#password");
    rig.resolve("secret:svc/site#password");
    // The first entry stays; the second never fit.
    assert_eq!(rig.reads(), 3);
}
