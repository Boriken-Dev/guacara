//! What the file provider's tests share: a directory of a test's own, and instances over a file made in it.

#![allow(dead_code, reason = "each test binary uses some of these")]

use core::sync::atomic::{AtomicU64, Ordering};
use std::path::PathBuf;

use guacara_api::guatiao::{Map, Value};
use guacara_api::testing::NoHost;
use guacara_api::{
    Acted, Acting, Answer, Field, Lock, Outcome, Read, Reading, SecretProvider, Stating, Unlocked,
    Unlocking, Writing, Written,
};
use guacara_secrets_file::{CHANGE_PASSWORD, FileSettings, FileStore, SET_UP};

pub const PASSWORD: &str = "correct horse battery staple";

/// A directory of a test's own, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "guacara-secrets-file-{}-{}-{name}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Self(dir)
    }

    pub fn file(&self) -> PathBuf {
        self.0.join("items.sealed")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An instance over `path` that may make it.
pub fn instance(path: &std::path::Path) -> FileStore {
    let mut settings = FileSettings::new(path);
    settings.create = true;
    FileStore::try_from(settings).expect("built")
}

pub fn map(pairs: &[(&str, &str)]) -> Value {
    let mut map = Map::new();
    for (key, value) in pairs {
        map.set(key, *value);
    }
    Value::from(map)
}

pub fn act(store: &FileStore, action: &str, input: Option<Value>) -> Acted {
    let mut request = Acting::default();
    request.action = action.to_owned();
    request.input = input;
    Acted::from_answer(&store.act(request, &NoHost).expect("act answers")).expect("an Acted")
}

/// An instance over a file it made with [`PASSWORD`], open.
pub fn made(path: &std::path::Path) -> FileStore {
    let store = instance(path);
    let acted = act(&store, SET_UP, Some(map(&[("password", PASSWORD)])));
    assert_eq!(acted.outcome, Outcome::Done, "set_up makes the file");
    store
}

pub fn state(store: &FileStore) -> Lock {
    store
        .state(Stating::default(), &NoHost)
        .expect("state answers")
}

pub fn unlock(store: &FileStore, secret: Option<&str>) -> Unlocked {
    let mut request = Unlocking::default();
    request.secret = secret.map(|secret| secret.to_owned().into());
    Unlocked::from_answer(&store.unlock(request, &NoHost).expect("unlock answers"))
        .expect("an Unlocked")
}

pub fn put(store: &FileStore, item: &str, value: &str, expect: Option<&str>) -> Written {
    let mut request = Writing::default();
    request.item = Some(item.to_owned());
    request.fields = vec![Field::new("password", value)];
    request.expect = expect.map(str::to_owned);
    Written::from_answer(&store.write(request, &NoHost).expect("write answers")).expect("a Written")
}

pub fn get(store: &FileStore, item: &str) -> Read {
    let mut request = Reading::default();
    request.item = item.to_owned();
    Read::from_answer(&store.read(request, &NoHost).expect("read answers")).expect("a Read")
}

/// The input of a `change_password` that leaves the password as it is: safe for the suite to run.
pub fn same_password() -> Value {
    map(&[("current", PASSWORD), ("password", PASSWORD)])
}

pub const SAFE_ACTION: &str = CHANGE_PASSWORD;
