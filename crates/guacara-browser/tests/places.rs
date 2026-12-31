//! What the link leaves on the system: a registration, here in a folder of the test's own and a registry that is a map;
//! and the pipe or socket only this user opens. Neither the real registry nor a browser's folder is touched.
#![allow(clippy::std_instead_of_core, clippy::std_instead_of_alloc)]

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cabuya::auth::{Identity, Method};
use cabuya::peers::{MemoryPeers, PeerRecord, PeerStore as _};
use coqui_transport::Channel;
use guacara_api::{ItemInfo, Looked, Outcome, Read};
use guacara_browser::door::{self, DoorError};
use guacara_browser::message::LOGINS;
use guacara_browser::pairings::Pairings;
use guacara_browser::registration::{Browser, Places, Registry};
use guacara_browser::{EXTENSION, FIREFOX_EXTENSION, Host, NATIVE_HOST, Service, Standing, Vaults};

fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("guacara-browser")
        .join(name);
    if folder.exists() {
        std::fs::remove_dir_all(&folder).unwrap();
    }
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn program() -> PathBuf {
    std::env::current_exe().unwrap()
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[derive(Clone, Default)]
struct Keys(Arc<Mutex<BTreeMap<String, String>>>);

impl Registry for Keys {
    fn set(&self, key: &str, value: &str) -> io::Result<()> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }

    fn get(&self, key: &str) -> io::Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }

    fn remove(&self, key: &str) -> io::Result<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

#[test]
fn a_registry_names_one_manifest_for_each_browser() {
    let keys = Keys::default();
    let places = Places::Registry {
        registry: Box::new(keys.clone()),
        folder: folder("registry"),
    };
    assert!(places.status(&[]).unwrap().is_empty());
    let written = places.install(&program(), &[], &[]).unwrap();
    assert_eq!(written.len(), Browser::ALL.len());
    let named: Vec<String> = keys.0.lock().unwrap().keys().cloned().collect();
    assert_eq!(
        named,
        [
            r"Software\Chromium\NativeMessagingHosts\dev.boriken.guacara",
            r"Software\Google\Chrome\NativeMessagingHosts\dev.boriken.guacara",
            r"Software\Microsoft\Edge\NativeMessagingHosts\dev.boriken.guacara",
            r"Software\Mozilla\NativeMessagingHosts\dev.boriken.guacara",
        ]
    );
    for registered in &written {
        let manifest = text(&registered.manifest);
        assert!(manifest.contains(NATIVE_HOST));
        let firefox = registered.browser == Some(Browser::Firefox);
        assert_eq!(manifest.contains(FIREFOX_EXTENSION), firefox);
        let origin = format!("\"chrome-extension://{EXTENSION}/\"");
        assert_eq!(manifest.contains(&origin), !firefox);
        assert_eq!(manifest.contains("allowed_origins"), !firefox);
        assert!(!manifest.contains("null"));
    }
    assert_eq!(places.status(&[]).unwrap(), written);

    let removed = places.uninstall(&[Browser::Edge]).unwrap();
    assert_eq!(removed.len(), 1);
    assert_eq!(places.status(&[]).unwrap().len(), 3);
    places.uninstall(&[]).unwrap();
    assert!(keys.0.lock().unwrap().is_empty());
    assert!(places.uninstall(&[]).unwrap().is_empty(), "again is fine");
}

#[test]
fn folders_are_written_for_the_browsers_that_have_run_or_are_named() {
    for (mac, chrome, firefox) in [
        (
            false,
            ".config/google-chrome/NativeMessagingHosts",
            ".mozilla/native-messaging-hosts",
        ),
        (
            true,
            "Library/Application Support/Google/Chrome/NativeMessagingHosts",
            "Library/Application Support/Mozilla/NativeMessagingHosts",
        ),
    ] {
        let home = folder(if mac { "mac" } else { "linux" });
        let places = Places::Folders {
            home: home.clone(),
            mac,
        };
        let none = places.install(&program(), &[], &[]).unwrap_err();
        assert_eq!(none.kind(), io::ErrorKind::NotFound);
        assert_eq!(std::fs::read_dir(&home).unwrap().count(), 0);

        let own = home.join(chrome).parent().unwrap().to_path_buf();
        std::fs::create_dir_all(own).unwrap();
        let written = places.install(&program(), &[], &[]).unwrap();
        assert_eq!(written.len(), 1);
        let file = format!("{NATIVE_HOST}.json");
        assert_eq!(written[0].manifest, home.join(chrome).join(&file));

        places
            .install(&program(), &[Browser::Firefox], &[])
            .unwrap();
        assert!(home.join(firefox).join(&file).is_file());
        assert_eq!(places.status(&[]).unwrap().len(), 2);
        assert_eq!(places.uninstall(&[]).unwrap().len(), 2);
        assert!(places.status(&[]).unwrap().is_empty());
    }
}

#[test]
fn only_the_extension_and_the_ids_that_are_named_may_start_the_program() {
    let places = Places::Profile(folder("profile"));
    let store = "abcdefghijklmnopabcdefghijklmnop".to_string();
    let written = places
        .install(&program(), &[], std::slice::from_ref(&store))
        .unwrap();
    let manifest = text(&written[0].manifest);
    assert_eq!(manifest.matches("chrome-extension://").count(), 2);
    assert!(manifest.contains(&format!("chrome-extension://{store}/")));
    for bad in ["*", "", "abc", "abcdefghijklmnopabcdefghijklmnoz", "a/b"] {
        assert!(places.install(&program(), &[], &[bad.into()]).is_err());
    }
    assert_eq!(text(&written[0].manifest), manifest, "left as it was");
    let relative = places.install(Path::new("guacara"), &[], &[]);
    assert!(relative.is_err());
}

struct Empty;

impl Vaults for Empty {
    fn standing(&self) -> Standing {
        Standing::default()
    }

    fn items(&self) -> Vec<(String, ItemInfo)> {
        vec![]
    }

    fn look(&self, _: &str, _: &str) -> Looked {
        Looked::not(Outcome::Missing, "empty")
    }

    fn read(&self, _: &str, _: &str, _: Vec<String>) -> Read {
        Read::not(Outcome::Missing, "empty")
    }
}

fn service() -> Service {
    let identity = Identity::generate(Method::Noise).unwrap();
    Service::new(
        "A test's app",
        Arc::new(Empty),
        Arc::new(MemoryPeers::default()),
        identity,
    )
}

#[test]
fn the_door_opens_with_the_host_and_closes_with_it() {
    let own = if cfg!(windows) {
        format!("pipe:guacara-browser-test-{}", std::process::id())
    } else {
        format!("unix:{}", folder("s").join("s").display())
    };
    let doors = door::doors(Some(&own)).unwrap();
    assert_eq!(doors.len(), door::MOST);
    let name = doors[0].clone();
    assert_eq!(door::knock(&name).unwrap_err(), DoorError::NotRunning);
    let host = Host::start(service(), &doors[..2]).unwrap();
    let second = Host::start(service(), &doors[..2]).unwrap();
    assert!(door::knock(&doors[1]).is_ok());
    assert_eq!(
        Host::start(service(), &doors[..2]).unwrap_err(),
        DoorError::Taken
    );
    drop(second);
    let channel = door::knock(&name).unwrap();
    // It waits for a proof, and says nothing by itself.
    assert!(channel.receive(Some(Duration::from_millis(50))).is_err());
    drop(host);
    assert_eq!(door::knock(&name).unwrap_err(), DoorError::NotRunning);
    assert!(door::named("tcp:1.2.3.4").is_err());
}

#[test]
fn the_paired_browsers_are_read_while_one_is_added_or_removed() {
    let pairings = Pairings::new(folder("pairings").join("browsers.json"));
    pairings
        .put(&PeerRecord::new("kept").granting(LOGINS))
        .unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let kept = pairings.get("kept").expect("read");
                    assert!(kept.is_some_and(|record| record.grants.contains(LOGINS)));
                }
            });
        }
        let changed: Vec<_> = (0..100)
            .flat_map(|_| {
                let other = PeerRecord::new("other").granting(LOGINS);
                [pairings.put(&other), pairings.remove("other")]
            })
            .collect();
        done.store(true, Ordering::Relaxed);
        assert!(changed.iter().all(Result::is_ok), "{changed:?}");
    });
    assert_eq!(pairings.all().unwrap().len(), 1);
}
