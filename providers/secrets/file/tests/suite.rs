//! The contract suite every provider passes, run against the library itself.

extern crate alloc;

mod support;

use alloc::collections::BTreeMap;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use guacara_api::error::{internal, unsupported};
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{FromValue, Secret, Value};
use guacara_api::testing::{NoHost, Setup, suite};
use guacara_api::{
    Acted, Acting, Answer, Field, Filed, Filing, Host, Listing, Outcome, Run, SecretProvider,
    Stating, Unlocking, Writing, Written,
};
use guacara_secrets_file::{FileSettings, FileStore, SET_UP};

use support::{PASSWORD, SAFE_ACTION, Scratch, made, map, same_password};

fn setup() -> Setup {
    Setup::new()
        .with_places(true)
        .with_password(PASSWORD)
        .with_provider_action(SAFE_ACTION, Some(same_password()))
}

#[test]
fn an_instance_over_a_file_it_made_passes_the_suite() {
    let scratch = Scratch::new("suite");
    let store = made(&scratch.file());
    suite::run_all(&store, &setup());
}

#[test]
fn an_instance_that_opens_with_its_key_passes_the_suite() {
    let scratch = Scratch::new("suite-key");
    let path = scratch.file();
    drop(made(&path));
    let key = [0x5a; 32];
    let mut sealed = guacara_sealed::open(&path)
        .expect("opened")
        .unlock_password(PASSWORD.as_bytes())
        .expect("unlocked");
    sealed.add_key("another store", &key).expect("a key slot");
    drop(sealed);

    let mut settings = FileSettings::new(&path);
    settings.key = Some(STANDARD.encode(key).into());
    let store = FileStore::try_from(settings).expect("built");
    suite::run_all(&store, &setup());
}

/// A host that keeps files itself, and refuses to while `full`.
#[derive(Default)]
struct Shelf {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    full: AtomicBool,
}

impl Host for Shelf {
    fn run(&self, _: Run) -> Result<Value, ProviderError> {
        Err(unsupported("no programs"))
    }

    fn file(&self, filing: Filing) -> Result<Value, ProviderError> {
        let mut files = self.files.lock().unwrap();
        let Some(content) = filing.content else {
            let bytes = files.get(&filing.name).map(Vec::as_slice);
            return Filed::holding(bytes).to_answer();
        };
        if self.full.load(Ordering::SeqCst) {
            return Err(internal("no room"));
        }
        files.insert(filing.name, content.expose().as_ref().to_vec());
        Filed::default().to_answer()
    }
}

#[test]
fn a_file_the_host_keeps_is_the_same_file_as_one_on_a_disk() {
    let host = Shelf::default();
    let mut settings = FileSettings::new("mine");
    settings.create = true;
    let store = FileStore::at_the_host(settings).expect("built");
    let stands = |store: &FileStore| store.state(Stating::default(), &host).expect("stands");
    assert!(!stands(&store).takes_secret, "it is not made yet");
    let mut making = Acting::default();
    making.action = SET_UP.into();
    making.input = Some(map(&[("password", PASSWORD)]));
    let made = store.act(making, &host).expect("answers");
    assert_eq!(Acted::from_value(&made).unwrap().outcome, Outcome::Done);

    let mut writing = Writing::default();
    writing.title = Some("Mail".into());
    writing.fields = vec![Field::new("password", "kept-by-the-host")];
    let wrote = |store: &FileStore, writing: Writing| store.write(writing, &host);
    let first = Written::from_value(&wrote(&store, writing.clone()).unwrap()).unwrap();
    assert_eq!(first.outcome, Outcome::Done, "{:?}", first.why);

    // What the host did not keep is not there afterwards either.
    host.full.store(true, Ordering::SeqCst);
    wrote(&store, writing).expect_err("no room");
    host.full.store(false, Ordering::SeqCst);
    let mut unlocking = Unlocking::default();
    unlocking.secret = Some(Secret::new(PASSWORD.into()));
    store.unlock(unlocking.clone(), &host).expect("opens");
    let listed = store.list(Listing::default(), &host).expect("lists");
    assert_eq!(listed.items.len(), 1);

    // Its bytes on a disk are a vault file like any other.
    let scratch = Scratch::new("from-a-host");
    let path = scratch.file();
    std::fs::write(&path, &host.files.lock().unwrap()["mine"]).expect("written");
    let on_disk = FileStore::try_from(FileSettings::new(&path)).expect("built");
    on_disk.unlock(unlocking, &NoHost).expect("opens");
    let there = on_disk.list(Listing::default(), &NoHost).expect("lists");
    assert_eq!(there.items[0].title.as_deref(), Some("Mail"));
}
