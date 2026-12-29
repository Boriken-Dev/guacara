//! The cache's offline copy in a sealed file, with the probe that counts the reads that reach its provider.

// The models are `#[non_exhaustive]`: assigning their fields is how a test builds one.
#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use common::{Control, ProbeSettings, control, item, registry, unattended};
use guacara::{
    Ask, Asked, Asker, CacheFileSettings, CacheSettings, CacheState, Error, Guacara,
    InstanceSettings, Settings,
};
use guacara_api::guatiao::{FromValue, Map, ToValue, Value};
use guacara_api::{Acting, Caller, Outcome, Reading, Reference};
use guacara_secrets_memory::MemorySettings;

/// The key the `keys` instance holds, and its base64.
const KEY: [u8; 32] = [7; 32];
const KEY_TEXT: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";
/// What the probe's item holds: long enough that finding it in the file's plaintext means it is there.
const VALUE: &str = "offline-copy-marker-value";

/// A directory of a test's own, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "guacara-cache-file-{}-{}-{name}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self) -> PathBuf {
        self.0.join("cache.sealed")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Rig {
    guacara: Guacara,
    control: Arc<Control>,
    offset: Arc<Mutex<Duration>>,
}

impl Rig {
    fn advance(&self, seconds: u64) {
        *self.offset.lock().unwrap() += Duration::from_secs(seconds);
    }

    fn resolve(&self) -> guacara_api::Read {
        self.resolve_item("site")
    }

    fn resolve_item(&self, id: &str) -> guacara_api::Read {
        let reference: Reference = format!("secret:svc/{id}#password").parse().unwrap();
        self.guacara.resolve(&reference, &unattended()).unwrap()
    }

    fn reads(&self) -> usize {
        self.control.reads.load(Ordering::SeqCst)
    }
}

/// The cache on, with its offline copy at `path`, opened by the key the `keys` instance holds.
fn with_key(path: &Path) -> CacheSettings {
    CacheSettings {
        file: Some(CacheFileSettings {
            path: path.to_owned(),
            key: Some("secret:keys/cache#key".parse().unwrap()),
            ask: false,
        }),
        ..without_key(path)
    }
}

/// The cache on, with its offline copy at `path` and no key: only a password opens it.
fn without_key(path: &Path) -> CacheSettings {
    CacheSettings {
        enabled: true,
        serve_when_unreachable: true,
        file: Some(CacheFileSettings {
            path: path.to_owned(),
            key: None,
            ask: false,
        }),
        ..CacheSettings::default()
    }
}

fn rig(tag: &str, cache: CacheSettings, lendable: bool) -> Rig {
    let mut probe = ProbeSettings::default();
    probe.tag = tag.to_owned();
    probe.memory.items = vec![
        item("site", "password", VALUE),
        item("second", "password", "marker-of-the-second"),
        item("third", "password", "marker-of-the-third"),
    ];
    probe.memory.items[0].lendable = lendable;
    let mut svc = InstanceSettings::default();
    svc.provider = "probe".into();
    svc.settings = <Map as FromValue>::from_value(&probe.to_value().unwrap()).unwrap();
    let mut keys = MemorySettings::default();
    keys.items = vec![item("cache", "key", KEY_TEXT)];
    let mut keys_instance = InstanceSettings::default();
    keys_instance.provider = "guacara_secrets_memory".into();
    keys_instance.settings = <Map as FromValue>::from_value(&keys.to_value().unwrap()).unwrap();
    let mut settings = Settings::default();
    settings.instances.insert("svc".into(), svc);
    settings.instances.insert("keys".into(), keys_instance);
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
    let rig = Rig {
        guacara,
        control: control(tag),
        offset,
    };
    rig.control.unreachable.store(false, Ordering::SeqCst);
    rig
}

/// What the file holds, opened with the key: the plaintext of its payload.
fn plaintext(path: &Path) -> Vec<u8> {
    let mut sealed = guacara_sealed::open(path)
        .unwrap()
        .unlock_key(&KEY)
        .unwrap();
    sealed.read().unwrap().to_vec()
}

fn holds(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

#[test]
fn an_entry_survives_a_restart_of_the_library_and_answers_when_its_provider_is_unreachable() {
    let scratch = Scratch::new("restart");
    let first = rig("file-restart", with_key(&scratch.file()), false);
    assert_eq!(
        first.guacara.cache_state(),
        CacheState::Locked,
        "nothing opened it yet"
    );
    first.control.ask_again_in.store(60, Ordering::SeqCst);
    first.control.expires_in.store(600, Ordering::SeqCst);
    assert!(first.resolve().outcome.is_done());
    assert_eq!(
        first.guacara.cache_state(),
        CacheState::Open,
        "its key opened it on first use"
    );
    let kept = plaintext(&scratch.file());
    assert!(holds(&kept, VALUE), "the entry is in the file");
    assert!(
        !holds(&kept, KEY_TEXT),
        "the key that opens it is never kept in it"
    );
    let bytes = std::fs::read(scratch.file()).unwrap();
    assert!(!holds(&bytes, VALUE), "and not in the clear");
    drop(first);

    let second = rig("file-restart", with_key(&scratch.file()), false);
    second.control.unreachable.store(true, Ordering::SeqCst);
    let before = second.reads();
    let read = second.resolve();
    assert_eq!(read.outcome, Outcome::Done);
    assert_eq!(read.fields[0].value.expose(), VALUE);
    assert_eq!(second.reads(), before + 1, "the provider was asked first");

    // Reachable again: an entry from the file is asked about, and the answer replaces it.
    second.control.unreachable.store(false, Ordering::SeqCst);
    assert!(second.resolve().outcome.is_done());
    assert_eq!(second.reads(), before + 2);
    assert!(second.resolve().outcome.is_done());
    assert_eq!(
        second.reads(),
        before + 2,
        "answered by the provider, the entry is fresh again"
    );
}

#[test]
fn an_entry_from_the_file_answers_while_fresh_only_when_the_settings_say_so() {
    let scratch = Scratch::new("fresh");
    let first = rig("file-fresh", with_key(&scratch.file()), false);
    first.control.ask_again_in.store(60, Ordering::SeqCst);
    first.control.expires_in.store(600, Ordering::SeqCst);
    first.resolve();
    drop(first);

    let fresh = CacheSettings {
        serve_fresh_from_file: true,
        ..with_key(&scratch.file())
    };
    let second = rig("file-fresh", fresh, false);
    let before = second.reads();
    assert_eq!(second.resolve().fields[0].value.expose(), VALUE);
    assert_eq!(
        second.reads(),
        before,
        "answered from the file without asking"
    );
    second.advance(61);
    second.resolve();
    assert_eq!(
        second.reads(),
        before + 1,
        "past its ask_again_in it is asked about"
    );
}

#[test]
fn an_entry_is_never_answered_from_the_file_past_its_end() {
    let scratch = Scratch::new("ended");
    let first = rig("file-ended", with_key(&scratch.file()), false);
    first.control.ask_again_in.store(10, Ordering::SeqCst);
    first.control.expires_in.store(60, Ordering::SeqCst);
    first.resolve();
    drop(first);

    let second = rig("file-ended", with_key(&scratch.file()), false);
    second.control.unreachable.store(true, Ordering::SeqCst);
    second.guacara.cache_unlock(None, &unattended()).unwrap();
    second.advance(61);
    let read = second.resolve();
    assert_eq!(read.outcome, Outcome::Unreachable);
    assert!(read.fields.is_empty());
}

#[test]
fn a_read_under_a_lease_never_lands_in_the_file() {
    let scratch = Scratch::new("lease");
    let first = rig("file-lease", with_key(&scratch.file()), true);
    first.control.expires_in.store(600, Ordering::SeqCst);
    assert_eq!(
        first.guacara.cache_unlock(None, &unattended()).unwrap(),
        Outcome::Done
    );
    let mut acting = Acting::default();
    acting.item = Some("site".into());
    acting.action = guacara_secrets_memory::CHECK_OUT.into();
    acting.caller = unattended();
    let lease = first
        .guacara
        .act("svc", acting, &unattended())
        .unwrap()
        .lease
        .expect("a lease");
    let mut reading = Reading::default();
    reading.item = "site".into();
    reading.fields = vec!["password".into()];
    reading.lease = Some(lease);
    reading.caller = unattended();
    assert!(
        first
            .guacara
            .read("svc", reading)
            .unwrap()
            .outcome
            .is_done()
    );
    assert!(
        !holds(&plaintext(&scratch.file()), VALUE),
        "the leased read is not in the file"
    );
    drop(first);

    let second = rig("file-lease", with_key(&scratch.file()), true);
    second.control.unreachable.store(true, Ordering::SeqCst);
    assert_eq!(second.resolve().outcome, Outcome::Unreachable);
}

#[test]
fn a_locked_cache_file_answers_nothing() {
    let scratch = Scratch::new("locked");
    let first = rig("file-locked", with_key(&scratch.file()), false);
    first.control.ask_again_in.store(10, Ordering::SeqCst);
    first.control.expires_in.store(600, Ordering::SeqCst);
    first.resolve();
    first.guacara.cache_lock();
    assert_eq!(first.guacara.cache_state(), CacheState::Locked);
    first.control.unreachable.store(true, Ordering::SeqCst);
    first.advance(20);
    assert_eq!(
        first.resolve().outcome,
        Outcome::Unreachable,
        "memory was wiped with the lock"
    );
    assert_eq!(
        first.guacara.cache_state(),
        CacheState::Locked,
        "the key does not open it again by itself"
    );
    drop(first);

    // A library with no key and no password given leaves it locked: nothing comes from the file.
    let second = rig("file-locked", without_key(&scratch.file()), false);
    second.control.unreachable.store(true, Ordering::SeqCst);
    assert_eq!(second.resolve().outcome, Outcome::Unreachable);
    assert_eq!(second.guacara.cache_state(), CacheState::Locked);
}

#[test]
fn a_password_makes_and_opens_the_file_and_a_wrong_one_is_refused() {
    let scratch = Scratch::new("password");
    let first = rig("file-password", without_key(&scratch.file()), false);
    first.control.ask_again_in.store(10, Ordering::SeqCst);
    first.control.expires_in.store(600, Ordering::SeqCst);
    first.resolve();
    assert!(
        !scratch.file().exists(),
        "nothing makes it until it is unlocked"
    );
    let password = "cache password".to_owned().into();
    assert_eq!(
        first
            .guacara
            .cache_unlock(Some(&password), &unattended())
            .unwrap(),
        Outcome::Done
    );
    assert!(
        scratch.file().exists(),
        "unlocking made it, with what memory held"
    );
    drop(first);

    let second = rig("file-password", without_key(&scratch.file()), false);
    let wrong = "not it".to_owned().into();
    assert_eq!(
        second
            .guacara
            .cache_unlock(Some(&wrong), &unattended())
            .unwrap(),
        Outcome::Refused
    );
    assert_eq!(second.guacara.cache_state(), CacheState::Locked);
    assert!(
        second.guacara.cache_unlock(None, &unattended()).is_err(),
        "no password and no key"
    );
    assert_eq!(
        second
            .guacara
            .cache_unlock(Some(&password), &unattended())
            .unwrap(),
        Outcome::Done
    );
    second.control.unreachable.store(true, Ordering::SeqCst);
    assert_eq!(second.resolve().fields[0].value.expose(), VALUE);

    second.guacara.cache_clear().unwrap();
    assert_eq!(second.resolve().outcome, Outcome::Unreachable, "cleared");
    drop(second);
    let third = rig("file-password", without_key(&scratch.file()), false);
    third
        .guacara
        .cache_unlock(Some(&password), &unattended())
        .unwrap();
    third.control.unreachable.store(true, Ordering::SeqCst);
    assert_eq!(
        third.resolve().outcome,
        Outcome::Unreachable,
        "cleared in the file too"
    );
}

/// A person who types these, one after the other, and then closes the question.
struct Types(Mutex<Vec<&'static str>>, Arc<AtomicU64>);

impl Asker for Types {
    fn ask(&self, ask: Ask) -> Asked {
        assert!(!format!("{ask:?}").contains("cache password"));
        self.1.fetch_add(1, Ordering::SeqCst);
        match self.0.lock().unwrap().pop() {
            Some(typed) => Asked::Answered(Value::from(typed)),
            None => Asked::Cancelled,
        }
    }
}

#[test]
fn a_person_is_asked_once_for_the_password_where_the_settings_say_so() {
    let scratch = Scratch::new("asking");
    let first = rig("file-asking", without_key(&scratch.file()), false);
    first.control.ask_again_in.store(10, Ordering::SeqCst);
    first.control.expires_in.store(600, Ordering::SeqCst);
    first.resolve();
    let password = "cache password".to_owned().into();
    let done = first.guacara.cache_unlock(Some(&password), &unattended());
    assert_eq!(done.unwrap(), Outcome::Done);
    drop(first);

    let mut attended = Caller::new("test");
    attended.attended = true;
    // Asked for, the person there, what they type last first; whether it answers, and how often they were asked.
    for (ask, caller, types, answers, times) in [
        (true, &attended, vec!["cache password", "not it"], true, 2),
        (true, &attended, vec![], false, 1),
        (true, &attended, vec!["d", "c", "b", "a"], false, 3),
        (true, &unattended(), vec!["cache password"], false, 0),
        (false, &attended, vec!["cache password"], false, 0),
    ] {
        let mut cache = without_key(&scratch.file());
        cache.file.as_mut().unwrap().ask = ask;
        let second = rig("file-asking", cache, false);
        second.control.unreachable.store(true, Ordering::SeqCst);
        let asked = Arc::new(AtomicU64::new(0));
        let person = Types(Mutex::new(types), Arc::clone(&asked));
        let guacara = second.guacara.clone().with_asker(person);
        let reference: Reference = "secret:svc/site#password".parse().unwrap();
        for _ in 0..2 {
            let read = guacara.resolve(&reference, caller).unwrap();
            assert_eq!(read.outcome.is_done(), answers);
        }
        assert_eq!(asked.load(Ordering::SeqCst), times);
    }

    // A file that is not there is not made by a question.
    let mut cache = without_key(&scratch.0.join("other.sealed"));
    cache.file.as_mut().unwrap().ask = true;
    let third = rig("file-asking", cache, false);
    let asked = Arc::new(AtomicU64::new(0));
    let guacara = third
        .guacara
        .clone()
        .with_asker(Types(Mutex::default(), Arc::clone(&asked)));
    let reference: Reference = "secret:svc/site#password".parse().unwrap();
    assert!(
        guacara
            .resolve(&reference, &attended)
            .unwrap()
            .outcome
            .is_done()
    );
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[test]
fn a_host_that_does_not_allow_the_file_refuses_to_turn_it_on() {
    let scratch = Scratch::new("refused");
    let cache = CacheSettings {
        file_allowed: false,
        ..with_key(&scratch.file())
    };
    let rig = rig("file-refused", cache, false);
    assert_eq!(rig.guacara.cache_state(), CacheState::Off);
    let password = "cache password".to_owned().into();
    let refused = rig.guacara.cache_unlock(Some(&password), &unattended());
    assert!(matches!(refused, Err(Error::Cache { .. })), "{refused:?}");
    rig.control.expires_in.store(600, Ordering::SeqCst);
    rig.resolve();
    assert!(!scratch.file().exists(), "nothing is written");
    assert_eq!(rig.guacara.cache_state(), CacheState::Off);
}

#[test]
fn two_libraries_on_one_file_keep_what_either_added_and_drop_what_either_forgot() {
    let scratch = Scratch::new("two");
    let one = rig("file-two", with_key(&scratch.file()), false);
    one.control.ask_again_in.store(60, Ordering::SeqCst);
    one.control.expires_in.store(600, Ordering::SeqCst);
    assert!(one.resolve().outcome.is_done());
    let two = rig("file-two", with_key(&scratch.file()), false);
    assert!(two.resolve_item("second").outcome.is_done());
    // `one` has not seen the second item, and writes over a file that holds it.
    assert!(one.resolve_item("third").outcome.is_done());
    let kept = plaintext(&scratch.file());
    for marker in [VALUE, "marker-of-the-second", "marker-of-the-third"] {
        assert!(holds(&kept, marker), "{marker} is in the file");
    }

    // What `two` forgets goes from the file, also what only `one` had put there.
    let _ = two.guacara.lock("svc", &unattended());
    let kept = plaintext(&scratch.file());
    for marker in [VALUE, "marker-of-the-second", "marker-of-the-third"] {
        assert!(!holds(&kept, marker), "{marker} is gone from the file");
    }

    // `one` still held them: only what its provider gives it again comes back.
    one.advance(61);
    assert!(one.resolve().outcome.is_done());
    let kept = plaintext(&scratch.file());
    assert!(holds(&kept, VALUE));
    assert!(!holds(&kept, "marker-of-the-second"));
    assert!(!holds(&kept, "marker-of-the-third"));
    assert_eq!(one.guacara.cache_state(), CacheState::Open);
}

#[test]
fn an_older_copy_put_back_closes_the_file_and_the_cache_goes_on_from_memory() {
    let scratch = Scratch::new("rolled-back");
    let first = rig("file-rolled-back", with_key(&scratch.file()), false);
    first.control.ask_again_in.store(60, Ordering::SeqCst);
    first.control.expires_in.store(600, Ordering::SeqCst);
    assert!(first.resolve().outcome.is_done());
    assert_eq!(first.guacara.cache_state(), CacheState::Open);
    let older = std::fs::read(scratch.file()).unwrap();
    first.guacara.cache_clear().unwrap();
    std::fs::write(scratch.file(), &older).unwrap();

    // The next write finds a file older than the one this process verified.
    assert!(first.resolve().outcome.is_done());
    assert_eq!(first.guacara.cache_state(), CacheState::Locked, "closed");
    assert_eq!(
        std::fs::read(scratch.file()).unwrap(),
        older,
        "and not written over"
    );
    first.control.unreachable.store(true, Ordering::SeqCst);
    assert_eq!(
        first.resolve().fields[0].value.expose(),
        VALUE,
        "memory still answers"
    );
}
