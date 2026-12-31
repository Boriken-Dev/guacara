//! A program that is not the app shares its own vaults: its own settings, its own way to ask, at a door of the test's own.
#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Instant;

use common::{instance, registry};
use guacara::serve::{Given, Keeper, Question, Questions, Shares, Verdict, Wants};
use guacara::{Access, Guacara, Rule, Settings};
use guacara_api::guatiao::ToValue;
use guacara_api::{Outcome, Reading};
use guacara_link::{Asks as _, Error, Identity, Link, door};
use guacara_secrets_memory::{MemorySettings, SeedField, SeedItem};

const SECRET: &str = "marker-4d07";

/// A program that shares: its settings are its own, and may be kept or not.
struct Host {
    guacara: Guacara,
    settings: Mutex<Settings>,
    questions: Questions,
    writable: AtomicBool,
}

impl Keeper for Host {
    fn now(&self) -> (Guacara, Settings) {
        (self.guacara.clone(), self.settings.lock().unwrap().clone())
    }

    fn change(
        &self,
        change: &mut dyn FnMut(&mut Settings) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut held = self.settings.lock().unwrap();
        let mut changed = held.clone();
        change(&mut changed)?;
        if !self.writable.load(Ordering::SeqCst) {
            return Err("the settings cannot be written".to_owned());
        }
        *held = changed;
        Ok(())
    }

    fn ask(&self, question: Question, stands: &dyn Fn() -> bool) -> Verdict {
        self.questions.ask(question, stands)
    }
}

struct Sharing {
    host: Arc<Host>,
    shares: Shares,
    here: Identity,
    door: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    folder: PathBuf,
}

impl Sharing {
    fn new(name: &str) -> Self {
        let mut held = MemorySettings::default();
        held.items = ["mail", "bank"]
            .map(|id| SeedItem {
                id: id.to_owned(),
                title: Some(format!("title of {id}")),
                kind: "login".to_owned(),
                fields: vec![SeedField {
                    name: "password".to_owned(),
                    value: format!("{SECRET}-{id}").into(),
                    ..SeedField::default()
                }],
                ..SeedItem::default()
            })
            .into();
        let mut settings = Settings::default();
        settings.instances.insert(
            "home".to_owned(),
            instance("guacara_secrets_memory", held.to_value().expect("a value")),
        );
        let guacara = Guacara::builder()
            .registry(registry())
            .settings(settings.clone())
            .build()
            .expect("the library");
        let host = Arc::new(Host {
            guacara,
            settings: Mutex::new(settings),
            questions: Questions::default(),
            writable: AtomicBool::new(true),
        });

        // Short: the path of a socket has little room.
        let folder = std::env::temp_dir().join(format!("gv-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let door = if cfg!(windows) {
            format!("pipe:guacara-serve-{name}-{}", std::process::id())
        } else {
            format!("unix:{}", folder.join("d").display())
        };
        let listener = door::listen(&door::named(&door).expect("a door")).expect("it listens");
        let here = Identity::generate().expect("an identity");
        let shares = Shares::new("tests", Arc::clone(&host) as Arc<dyn Keeper>);
        let stop = Arc::<AtomicBool>::default();
        let (serving, identity, raised) = (shares.clone(), here.clone(), Arc::clone(&stop));
        let thread = std::thread::spawn(move || {
            serving.serve_programs(&listener, &identity, &raised);
        });
        Self {
            host,
            shares,
            here,
            door,
            stop,
            thread: Some(thread),
            folder,
        }
    }

    /// What `tool` reads of `item`, on a thread of its own: the person may be asked meanwhile.
    fn read(&self, tool: &Identity, item: &str) -> JoinHandle<Result<(Outcome, String), Error>> {
        let (door, here, tool) = (self.door.clone(), self.here.peer_id(), tool.clone());
        let item = format!("home/{item}");
        std::thread::spawn(move || {
            let link = Link::knock(&door::named(&door).expect("a door"), &tool, here)?;
            let mut reading = Reading::default();
            reading.item = item;
            let read = link.read(reading, None)?;
            let value = read.fields.first();
            let value = value.map(|field| field.value.expose().to_string());
            Ok((read.outcome, value.unwrap_or_default()))
        })
    }

    fn question(&self) -> Question {
        let started = Instant::now();
        loop {
            if let Some(shown) = self.host.questions.shown() {
                return shown.question;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "nobody asked");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn allow(&self, access: Access, confirm: bool) -> Question {
        let question = self.question();
        assert_eq!(question.wants, Wants::Allow);
        self.host
            .questions
            .allow(question.id, Given { access, confirm });
        question
    }
}

impl Drop for Sharing {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn got(read: JoinHandle<Result<(Outcome, String), Error>>) -> Option<(Outcome, String)> {
    read.join().expect("it ends").ok()
}

#[test]
fn a_program_is_asked_about_once_kept_and_then_asked_at_each_use() {
    let sharing = Sharing::new("asks");
    let tool = Identity::generate().expect("an identity");
    let read = sharing.read(&tool, "mail");
    let asked = sharing.allow(Access::Read, true);
    assert_eq!(asked.program_id, Some(tool.peer_id()));
    assert!(asked.program.is_some() && asked.instance.is_empty());
    let asked = sharing.question();
    assert_eq!(asked.wants, Wants::Read);
    assert_eq!(asked.title.as_deref(), Some("title of mail"));
    assert_eq!((&*asked.instance, &*asked.item), ("home", "mail"));
    sharing.host.questions.answer(asked.id, true);
    assert_eq!(got(read), Some((Outcome::Done, format!("{SECRET}-mail"))));

    let kept = sharing.host.now().1.programs;
    let (name, kept) = kept.first_key_value().expect("it is kept");
    assert_eq!(kept.id, tool.peer_id().to_string());
    assert_eq!(asked.program.as_ref(), Some(name));

    // The grant is taken away while the person is asked: their yes gives nothing.
    let read = sharing.read(&tool, "mail");
    let asked = sharing.question();
    sharing.host.settings.lock().unwrap().programs.clear();
    sharing.host.questions.answer(asked.id, true);
    let read = got(read);
    assert!(!read.is_some_and(|(_, value)| value.contains(SECRET)));
}

#[test]
fn a_rule_of_the_settings_keeps_one_item_back() {
    let sharing = Sharing::new("rules");
    let tool = Identity::generate().expect("an identity");
    let read = sharing.read(&tool, "bank");
    sharing.allow(Access::Read, false);
    assert_eq!(got(read), Some((Outcome::Done, format!("{SECRET}-bank"))));
    let mut rule = Rule::default();
    rule.on = "home/bank".to_owned();
    rule.deny = vec!["full".to_owned()];
    for program in sharing.host.settings.lock().unwrap().programs.values_mut() {
        program.rules = vec![rule.clone()];
    }
    let (outcome, value) = got(sharing.read(&tool, "bank")).expect("an answer");
    assert_eq!((outcome, &*value), (Outcome::Refused, ""));
    let mail = got(sharing.read(&tool, "mail"));
    assert_eq!(mail, Some((Outcome::Done, format!("{SECRET}-mail"))));
}

#[test]
fn a_refused_program_is_kept_as_one_and_its_place_is_not_asked_about_at_once() {
    let sharing = Sharing::new("refuses");
    let [first, second] = [(); 2].map(|()| Identity::generate().expect("an identity"));
    let read = sharing.read(&first, "mail");
    let asked = sharing.question();
    sharing.host.questions.answer(asked.id, false);
    assert_eq!(got(read), None);
    let kept = sharing.host.now().1.programs;
    assert!(kept.values().all(|program| program.access == Access::None));
    assert_eq!(kept.len(), 1);
    // Another key of the same place, a moment later: nobody is asked, until the host says so.
    assert_eq!(got(sharing.read(&second, "mail")), None);
    assert!(sharing.host.questions.shown().is_none());
    sharing.shares.forget_program(asked.program_path.as_deref());
    let read = sharing.read(&second, "mail");
    sharing.allow(Access::Read, false);
    assert_eq!(got(read), Some((Outcome::Done, format!("{SECRET}-mail"))));
}

#[test]
fn what_cannot_be_kept_gives_nothing() {
    let sharing = Sharing::new("unkept");
    sharing.host.writable.store(false, Ordering::SeqCst);
    let tool = Identity::generate().expect("an identity");
    let read = sharing.read(&tool, "mail");
    sharing.allow(Access::Full, false);
    assert_eq!(got(read), None);
    assert!(sharing.host.now().1.programs.is_empty());
}
