//! A locked instance answered by the desktop app of the same user, over a door of the test's own.
#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread::JoinHandle;

use common::{instance, registry};
use guacara::peers::Peers;
use guacara::{Access, Guacara, ProgramSettings, Settings};
use guacara_api::guatiao::{Secret, ToValue};
use guacara_api::{Caller, Field, Listing, Looking, Outcome, Reading, Signing, Unlocking, Writing};
use guacara_link::{Asks as _, Identity, Serving, door, serve_door};
use guacara_secrets_memory::{MemorySettings, SeedField, SeedItem};

const PASSWORD: &str = "the-password";
const SECRET: &str = "marker-91ce";

/// The vault `home`, locked, as the file both programs read names it, and `else`, which holds an item too.
fn vaults() -> Settings {
    let seed = |id: &str| SeedItem {
        id: id.to_owned(),
        title: Some(format!("title of {id}")),
        kind: "login".to_owned(),
        fields: vec![SeedField {
            name: "password".to_owned(),
            value: format!("{SECRET}-{id}").into(),
            ..SeedField::default()
        }],
        ..SeedItem::default()
    };
    let vault = |ids: &[&str]| {
        let mut settings = MemorySettings::default();
        settings.password = Some(Secret::new(PASSWORD.to_owned()));
        settings.items = ids.iter().map(|id| seed(id)).collect();
        instance(
            "guacara_secrets_memory",
            settings.to_value().expect("a value"),
        )
    };
    let mut settings = Settings::default();
    settings
        .instances
        .insert("home".to_owned(), vault(&["mail", "bank", "shop"]));
    settings
        .instances
        .insert("else".to_owned(), vault(&["mail"]));
    settings
}

fn caller(attended: bool) -> Caller {
    let mut caller = Caller::new("tests");
    caller.attended = attended;
    caller
}

fn unlock(guacara: &Guacara, name: &str) {
    let mut unlocking = Unlocking::default();
    unlocking.secret = Some(Secret::new(PASSWORD.to_owned()));
    unlocking.caller = caller(true);
    let opened = guacara.unlock(name, unlocking).expect("answers");
    assert_eq!(opened.outcome, Outcome::Done);
}

/// The app, with both vaults open, that lets one program do what `access` says.
struct App {
    settings: Settings,
    identity: PathBuf,
    granted: Arc<Mutex<Access>>,
    asked: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    folder: PathBuf,
}

impl App {
    fn new(name: &str) -> Self {
        // Short: the path of a socket has little room.
        let folder = std::env::temp_dir().join(format!("gs-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let named = if cfg!(windows) {
            format!("pipe:guacara-share-{name}-{}", std::process::id())
        } else {
            format!("unix:{}", folder.join("d").display())
        };
        let listener = door::listen(&door::named(&named).expect("a door")).expect("it listens");
        let here = Identity::generate().expect("an identity");
        let identity = folder.join("program.pem");
        let program = Identity::open_or_create(&identity).expect("an identity");
        let mut settings = vaults();
        settings.serve.programs_in_app = true;
        settings.serve.door = Some(named);
        settings.serve.programs_id = Some(here.peer_id().to_string());

        let guacara = Guacara::builder()
            .registry(registry())
            .settings(vaults())
            .build();
        let guacara = guacara.expect("the library");
        for name in ["home", "else"] {
            unlock(&guacara, name);
        }
        let granted = Arc::new(Mutex::new(Access::Read));
        let (now, asked) = (Arc::clone(&granted), Arc::<AtomicBool>::default());
        let heard = Arc::clone(&asked);
        let id = program.peer_id().to_string();
        let serving: Arc<dyn Serving> = Arc::new(Peers::programs(
            Arc::new(guacara),
            caller(true),
            move || {
                heard.store(true, Ordering::SeqCst);
                let program = ProgramSettings {
                    id: id.clone(),
                    access: *now.lock().unwrap(),
                    confirm: false,
                    ..ProgramSettings::default()
                };
                BTreeMap::from([("tool".to_owned(), program)])
            },
        ));
        let stop = Arc::<AtomicBool>::default();
        let raised = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            serve_door(&listener, &here, &|_| Arc::clone(&serving), &raised);
        });
        Self {
            settings,
            identity,
            granted,
            asked,
            stop,
            thread: Some(thread),
            folder,
        }
    }

    /// Another program with the same settings, whose vaults are locked.
    fn program(&self) -> Guacara {
        let builder = Guacara::builder()
            .registry(registry())
            .settings(self.settings.clone());
        builder.shares(&self.identity).build().expect("the library")
    }

    fn close(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("it ends");
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.close();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn read(guacara: &Guacara, item: &str, attended: bool) -> (Outcome, Option<String>) {
    let mut reading = Reading::default();
    reading.item = item.to_owned();
    reading.fields = vec!["password".to_owned()];
    reading.caller = caller(attended);
    let read = guacara.read("home", reading).expect("answers");
    let value = read.fields.first();
    (
        read.outcome.clone(),
        value.map(|field| field.value.expose().to_string()),
    )
}

#[test]
fn what_the_app_has_open_is_read_without_a_password() {
    let mut app = App::new("reads");
    let program = app.program();
    let mail = Some(format!("{SECRET}-mail"));
    assert_eq!(read(&program, "mail", true), (Outcome::Done, mail));
    // The app's answer opens nothing here.
    let shut = program.clone().without_sharing();
    assert_eq!(read(&shut, "mail", true), (Outcome::Locked, None));

    let mut looking = Looking::default();
    looking.item = "mail".to_owned();
    looking.caller = caller(true);
    let looked = program.look("home", looking).expect("answers");
    assert_eq!(looked.item.expect("the item").id, "mail");

    let mut listing = Listing::default();
    listing.caller = caller(true);
    listing.limit = Some(1);
    let mut ids = Vec::new();
    loop {
        let listed = program.list("home", listing.clone()).expect("answers");
        assert_eq!(listed.outcome, Outcome::Done);
        ids.extend(listed.items.into_iter().map(|item| item.id));
        listing.after = listed.next;
        if listing.after.is_none() {
            break;
        }
    }
    ids.sort();
    assert_eq!(ids, ["bank", "mail", "shop"], "of this vault alone");

    listing.after = Some("app:1".to_owned());
    app.close();
    let listed = program.list("home", listing).expect("answers");
    assert_eq!(listed.outcome, Outcome::Unavailable);
    assert_eq!(read(&program, "mail", true), (Outcome::Locked, None));
}

#[test]
fn what_the_app_does_not_give_is_asked_for_as_before() {
    let app = App::new("refuses");
    let program = app.program();
    assert_eq!(read(&program, "mail", false), (Outcome::Locked, None));
    assert!(!app.asked.load(Ordering::SeqCst), "a service asks nobody");
    *app.granted.lock().unwrap() = Access::None;
    assert_eq!(read(&program, "mail", true), (Outcome::Locked, None));
    *app.granted.lock().unwrap() = Access::Full;
    let mut writing = Writing::default();
    writing.item = Some("mail".to_owned());
    writing.fields = vec![Field::new("password", "another")];
    writing.caller = caller(true);
    let written = program.write("home", writing).expect("answers");
    assert_eq!(written.outcome, Outcome::Locked, "nothing is written there");
}

#[test]
fn nobody_is_asked_unless_the_settings_name_the_app() {
    let app = App::new("named");
    let mut settings = app.settings.clone();
    let with = |settings: &Settings| {
        let builder = Guacara::builder().registry(registry());
        let builder = builder.settings(settings.clone());
        builder.shares(&app.identity).build().expect("the library")
    };
    // Something else listens there, by its key.
    let other = Identity::generate().expect("an identity").peer_id();
    settings.serve.programs_id = Some(other.to_string());
    assert_eq!(
        read(&with(&settings), "mail", true),
        (Outcome::Locked, None)
    );
    settings.serve.programs_id = None;
    assert_eq!(
        read(&with(&settings), "mail", true),
        (Outcome::Locked, None)
    );
    settings
        .serve
        .programs_id
        .clone_from(&app.settings.serve.programs_id);
    settings.serve.programs_in_app = false;
    assert_eq!(
        read(&with(&settings), "mail", true),
        (Outcome::Locked, None)
    );
    assert!(!app.asked.load(Ordering::SeqCst));
}

#[test]
fn what_the_app_gave_is_not_served_to_others() {
    let app = App::new("relays");
    let there = Identity::generate().expect("an identity");
    let id = there.peer_id().to_string();
    let peers: Arc<dyn Serving> = Arc::new(Peers::programs(
        Arc::new(app.program()),
        caller(true),
        move || {
            let program = ProgramSettings {
                id: id.clone(),
                access: Access::Full,
                confirm: false,
                ..ProgramSettings::default()
            };
            BTreeMap::from([("other".to_owned(), program)])
        },
    ));
    let here = Identity::generate().expect("an identity");
    let peer = here.peer_id();
    let (near, far) = guacara_link::pipe().expect("a pipe");
    let stop = Arc::<AtomicBool>::default();
    let raised = Arc::clone(&stop);
    let served =
        std::thread::spawn(move || guacara_link::serve_link(far, None, &here, &peers, &raised));
    let link = guacara_link::Link::over(near, &there, peer).expect("proven");
    let mut reading = Reading::default();
    reading.item = "home/mail".to_owned();
    let read = link.read(reading, None).expect("answers");
    assert_ne!(read.outcome, Outcome::Done);
    assert!(read.fields.is_empty());
    assert!(!app.asked.load(Ordering::SeqCst));
    drop(link);
    stop.store(true, Ordering::SeqCst);
    let _ = served.join();
}

#[test]
fn what_the_app_gave_is_kept_for_no_later_call() {
    let app = App::new("keeps");
    let mut settings = app.settings.clone();
    settings.cache.enabled = true;
    let builder = Guacara::builder().registry(registry()).settings(settings);
    let program = builder.shares(&app.identity).build().expect("the library");
    assert_eq!(read(&program, "mail", true).0, Outcome::Done);
    assert_eq!(read(&program, "mail", false), (Outcome::Locked, None));
    *app.granted.lock().unwrap() = Access::None;
    assert_eq!(read(&program, "mail", true), (Outcome::Locked, None));
}

#[test]
fn nothing_of_the_app_is_read_to_sign_with() {
    let app = App::new("signs");
    *app.granted.lock().unwrap() = Access::Full;
    let mut signing = Signing::default();
    signing.item = "mail".to_owned();
    signing.data = b"data".to_vec().into();
    signing.caller = caller(true);
    let signed = app.program().sign("home", signing).expect("answers");
    assert_eq!(signed.outcome, Outcome::Locked);
    assert!(!app.asked.load(Ordering::SeqCst));
}
