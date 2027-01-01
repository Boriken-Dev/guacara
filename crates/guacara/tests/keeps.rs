//! What a provider asks its host to keep: there after a restart, for its own instance alone, and gone with it.

#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use alloc::sync::Arc;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use common::{instance, registry, unattended};
use guacara::{Guacara, Settings};
use guacara_api::error::unsupported;
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{FromValue, Map, Provider, Schema, ToValue, Value};
use guacara_api::{
    Answer, Fetch, Field, Filed, Filing, Host, Lock, Outcome, ProviderInfo, Read, Reading, Run,
    SecretProvider, Stating,
};

/// One that answers what it kept the last time, and keeps the item it is asked for now.
#[derive(ToValue, FromValue, Schema, Debug, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
struct LastSettings {
    other: bool,
}

#[derive(Provider)]
#[provider(SecretProvider, config = LastSettings, id = "last", name = "Last", crate = ::guacara_api::guatiao)]
struct Last;

impl From<LastSettings> for Last {
    fn from(_: LastSettings) -> Self {
        Self
    }
}

impl SecretProvider for Last {
    fn describe(&self) -> Result<ProviderInfo, ProviderError> {
        Ok(ProviderInfo::new("Last"))
    }

    fn read(&self, request: Reading, host: &dyn Host) -> Result<Value, ProviderError> {
        let kept = Filed::from_answer(&host.keep(Filing::read("last"))?)?;
        host.keep(Filing::write("last", request.item.as_bytes()))?;
        match kept.content {
            Some(kept) => {
                let kept = String::from_utf8_lossy(kept.expose().as_ref()).into_owned();
                Read::of(vec![Field::new("last", kept)]).to_answer()
            }
            None => Read::not(Outcome::Missing, "nothing was kept").to_answer(),
        }
    }

    fn state(&self, _: Stating, _: &dyn Host) -> Result<Lock, ProviderError> {
        Ok(Lock::unlocked())
    }
}

mod library {
    guacara_api::guatiao::local_providers!(
        id = "keeps-test",
        version = "0",
        providers = [super::Last],
    );
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("guacara-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn settings(names: &[&str]) -> Settings {
    let mut settings = Settings::default();
    settings.instances = names
        .iter()
        .map(|name| {
            (
                (*name).to_owned(),
                instance("last", Value::from(Map::new())),
            )
        })
        .collect();
    settings
}

fn started(folder: &Path, names: &[&str]) -> Guacara {
    Guacara::builder()
        .registry(registry())
        .library("keeps-test", library::library)
        .settings(settings(names))
        .keeps(folder)
        .build()
        .expect("builds")
}

/// What the instance had kept, before it keeps `item`.
fn last(guacara: &Guacara, name: &str, item: &str) -> Option<String> {
    let reference = format!("secret:{name}/{item}#last")
        .parse()
        .expect("a reference");
    let read = guacara.resolve(&reference, &unattended()).expect("read");
    read.fields
        .first()
        .map(|field| field.value.expose().clone())
}

#[test]
fn a_piece_is_there_after_a_restart_for_its_own_instance_until_that_is_removed() {
    let dir = Dir::new("kept-test");
    let first = started(&dir.0, &["work", "home"]);
    assert_eq!(last(&first, "work", "one"), None);
    drop(first);

    let mut again = started(&dir.0, &["work", "home"]);
    assert_eq!(last(&again, "work", "two").as_deref(), Some("one"));
    assert_eq!(last(&again, "home", "three"), None);

    let same = again.remove_instance("work").expect("removed");
    again.set_instance("work", same).expect("added again");
    assert_eq!(last(&again, "work", "four"), None);
    assert_eq!(last(&again, "home", "five").as_deref(), Some("three"));

    // Its settings changed and its provider did not: what was kept is still its own.
    let changed = settings(&["home"]).instances.remove("home").expect("one");
    again.set_instance("home", changed).expect("changed");
    assert_eq!(last(&again, "home", "six").as_deref(), Some("five"));
}

/// A program that keeps the pieces itself, by the names it is given.
#[derive(Clone, Default)]
struct Own(Arc<Mutex<Vec<String>>>);

impl Host for Own {
    fn run(&self, _: Run) -> Result<Value, ProviderError> {
        Err(unsupported("runs nothing"))
    }

    fn fetch(&self, _: Fetch) -> Result<Value, ProviderError> {
        Err(unsupported("asks nobody"))
    }

    fn keep(&self, piece: Filing) -> Result<Value, ProviderError> {
        self.0.lock().expect("names").push(piece.name);
        Filed::default().to_answer()
    }
}

#[test]
fn without_a_folder_the_programs_own_host_is_asked_under_the_instances_name() {
    let own = Own::default();
    let guacara = Guacara::builder()
        .registry(registry())
        .library("keeps-test", library::library)
        .settings(settings(&["My work"]))
        .host(own.clone())
        .build()
        .expect("builds");
    let mut reading = Reading::default();
    reading.item = "one".to_owned();
    let _ = guacara.read("My work", reading).expect("read");
    let names = own.0.lock().expect("names").clone();
    assert_eq!(names.len(), 2);
    for name in names {
        let parts: Vec<&str> = name.split('.').collect();
        assert!(matches!(parts[..], ["last", _, "last"]), "{name}");
        assert!(!name.contains(' '), "{name}");
    }
}
