//! The browser link as the app serves it: off at the start, a pairing the person confirms, a login of an open vault
//! filled, and a browser forgotten; over a pipe or socket of the test's own.
#![allow(clippy::std_instead_of_core, clippy::std_instead_of_alloc)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use coqui_transport::frame::LengthPrefix;
use coqui_transport::memory::{Stream, pipe};
use coqui_transport::{Channel, StreamChannel, StreamChannelBuilder};
use guacara_app::{
    App, AppProvider, AppSettings, Asked, BrowserQuestion, Listing, Removing, Unlocking, Writing,
    Written,
};
use guacara_browser::relay::{self, Find, Found, FromBrowser, Open, Pair, ToBrowser};
use guacara_browser::{Answer, Outcome, Request, Want, door};
use guatiao::{FromValue, Secret};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

const WAIT: Duration = Duration::from_secs(20);
const PASSWORD: &str = "right-horse-7c1";
const SEEDED: &str = "seeded-secret-41d9";

fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("guacara-app-browsers")
        .join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

/// Two vaults with a password each, the second one's kept in the first.
fn config(folder: &Path) -> PathBuf {
    let path = folder.join("guacara.cfg");
    let text = format!(
        r#"
[instances.home]
provider = "guacara_secrets_memory"
[instances.home.settings]
password = "{PASSWORD}"
[[instances.home.settings.items]]
id = "mail"
title = "Mail"
kind = "login"
hosts = ["mail.example.test"]
fields = [{{ name = "username", value = "ana", kind = "text", public = true }}, {{ name = "password", value = "{SEEDED}", kind = "password" }}]
[[instances.home.settings.items]]
id = "second"
fields = [{{ name = "password", value = "inner" }}]

[instances.work]
provider = "guacara_secrets_memory"
unlock_with = "secret:home/second#password"
[instances.work.settings]
password = "inner"
[[instances.work.settings.items]]
id = "work-mail"
title = "Work mail"
kind = "login"
hosts = ["mail.example.test"]
fields = [{{ name = "password", value = "work-secret", kind = "password" }}]
"#
    );
    std::fs::write(&path, text).expect("written");
    path
}

fn link(folder: &Path, name: &str) -> String {
    if cfg!(windows) {
        format!("pipe:guacara-app-test-{name}-{}", std::process::id())
    } else {
        format!("unix:{}", folder.join("s").display())
    }
}

fn open(config: &Path, link: &str) -> AppProvider {
    AppProvider::try_from(AppSettings {
        config: Some(config.display().to_string()),
        link: Some(link.to_owned()),
        ..AppSettings::default()
    })
    .expect("opens")
}

fn framed(stream: Stream) -> StreamChannel {
    StreamChannelBuilder::new()
        .codec(LengthPrefix::u32_le())
        .stream(stream)
        .max_message(relay::MAX_TO_BROWSER)
        .build()
        .expect("a channel")
}

/// The extension's side: the relay on a thread, and what it says.
struct Browser {
    channel: Arc<StreamChannel>,
    said: Receiver<ToBrowser>,
    last: u32,
}

impl Browser {
    fn new(link: &str) -> Self {
        let (ours, theirs) = pipe(1 << 16);
        let doors = door::doors(Some(link)).expect("the doors");
        thread::spawn(move || {
            relay::run(&relay::browser(theirs).expect("framed"), |door| {
                doors.get(door).map(door::knock)
            });
        });
        let channel = Arc::new(framed(ours));
        let (tell, said) = channel_of();
        let reading = Arc::clone(&channel);
        thread::spawn(move || {
            while let Ok(Some(bytes)) = reading.receive(None) {
                let text = String::from_utf8(bytes).expect("text");
                let message = json::from_str_as(&text, Presentation::new()).expect("a message");
                if tell.send(message).is_err() {
                    break;
                }
            }
        });
        Self {
            channel,
            said,
            last: 0,
        }
    }

    fn send(&mut self, open: Option<Open>, pair: Option<Pair>, ask: Option<Request>) {
        self.tell(FromBrowser {
            id: 0,
            find: None,
            open,
            pair,
            ask,
        });
    }

    fn find(&mut self) -> Vec<Found> {
        self.tell(FromBrowser {
            id: 0,
            find: Some(Find {}),
            open: None,
            pair: None,
            ask: None,
        });
        self.next().found.expect("which ones")
    }

    fn tell(&mut self, mut message: FromBrowser) {
        self.last += 1;
        message.id = self.last;
        let text = json::to_string_of(&message, Presentation::new()).expect("written");
        self.channel.send(text.as_bytes()).expect("sent");
    }

    fn next(&self) -> ToBrowser {
        self.said.recv_timeout(WAIT).expect("it says something")
    }

    fn ask(&mut self, ask: Request) -> Answer {
        self.send(None, None, Some(ask));
        self.next().answer.expect("an answer")
    }

    fn open(&mut self, app: &str) -> Answer {
        let open = Open {
            key: key(),
            app: app.to_owned(),
        };
        self.send(Some(open), None, None);
        self.next().answer.expect("an answer")
    }
}

fn channel_of() -> (std::sync::mpsc::Sender<ToBrowser>, Receiver<ToBrowser>) {
    channel()
}

fn key() -> Secret<String> {
    Secret::new(STANDARD.encode([3; 32]))
}

fn question(app: &AppProvider) -> BrowserQuestion {
    let started = Instant::now();
    loop {
        if let Some(question) = app.browsers().expect("answers").question {
            return question;
        }
        assert!(started.elapsed() < WAIT, "nobody was asked");
        thread::sleep(Duration::from_millis(5));
    }
}

fn unlock(app: &AppProvider) {
    let request = Unlocking {
        secret: Some(Secret::new(PASSWORD.to_owned())),
        input: None,
    };
    app.unlock("home", request).expect("answers");
}

fn fill(url: &str, item: &str) -> Request {
    Request::Fill {
        url: url.to_owned(),
        item: item.to_owned(),
        want: vec![Want::Username, Want::Password],
    }
}

#[test]
fn a_paired_browser_can_create_and_update_a_login_with_approval() {
    const MARKER: &str = "browser-save-marker";
    const NEW: &str = "browser-update-marker";
    let folder = folder("save");
    let link = link(&folder, "save");
    let app = open(&config(&folder), &link);
    app.serve_browsers(true).unwrap();
    let mut browser = Browser::new(&link);
    let found = browser.find().remove(0).app;
    browser.send(
        None,
        Some(Pair {
            key: key(),
            name: "Test browser".into(),
            app: found,
        }),
        None,
    );
    assert!(browser.next().code.is_some());
    app.answer_browser(question(&app).id, true).unwrap();
    assert_eq!(browser.next().answer.unwrap().outcome, Outcome::Done);

    let save = |password: &str| Request::Save {
        url: "https://accounts.example.test:8443/signup?step=2".into(),
        username: Some("Ana".into()),
        password: Secret::new(password.into()),
    };
    assert_eq!(browser.ask(save(MARKER)).outcome, Outcome::Locked);
    unlock(&app);
    browser.send(None, None, Some(save(MARKER)));
    let asked = question(&app);
    assert_eq!(asked.kind, Asked::Save);
    assert_eq!(
        asked.site.as_deref(),
        Some("https://accounts.example.test:8443")
    );
    assert_eq!(asked.username.as_deref(), Some("Ana"));
    assert_eq!(asked.browser, "Test browser");
    assert_eq!(asked.vaults, ["home"]);
    assert_eq!(asked.default_choice, Some(0));
    assert!(asked.updates.is_empty());
    assert!(!format!("{asked:?}").contains(MARKER));
    assert_eq!(app.browsers().unwrap().changes, 0);
    app.answer_browser_save(asked.id, 0).unwrap();
    assert_eq!(browser.next().answer.unwrap().outcome, Outcome::Done);
    assert_eq!(app.browsers().unwrap().changes, 1);
    assert_eq!(app.sharing().unwrap().changes, 1);

    let item = app
        .list("home", Listing::default())
        .unwrap()
        .items
        .into_iter()
        .find(|item| item.title.as_deref() == Some("accounts.example.test"))
        .unwrap();
    assert_eq!(item.kind, "login");
    assert_eq!(item.hosts, ["accounts.example.test:8443"]);
    assert_eq!(item.username.as_deref(), Some("Ana"));
    let address = "https://accounts.example.test:8443";
    let filled = browser.ask(fill(address, &item.reference)).filled.unwrap();
    assert!(filled.password.unwrap().expose() == MARKER);

    browser.send(None, None, Some(save(NEW)));
    let asked = question(&app);
    assert_eq!(asked.default_choice, None);
    assert_eq!(asked.updates.len(), 1);
    assert_eq!(asked.updates[0].item, item.id);
    assert!(!format!("{asked:?}").contains(NEW));
    app.answer_browser_save(asked.id, 1).unwrap();
    assert_eq!(browser.next().answer.unwrap().outcome, Outcome::Done);
    assert_eq!(app.browsers().unwrap().changes, 2);
    let filled = browser.ask(fill(address, &item.reference)).filled.unwrap();
    assert!(filled.password.unwrap().expose() == NEW);
    assert_eq!(filled.username.unwrap().expose(), "Ana");
    assert_eq!(browser.ask(Request::Status {}).locked_vaults, 1);

    // What the app writes and removes itself is not counted.
    let change = Writing {
        item: Some(item.id.clone()),
        title: Some("Accounts".into()),
        ..Writing::default()
    };
    let wrote = Written::from_value(&app.write("home", change).unwrap()).unwrap();
    assert!(wrote.revision.is_some(), "{:?}", wrote.why);
    let gone = app.remove(&item.reference, Removing::default()).unwrap();
    assert!(gone.why.is_none(), "{:?}", gone.why);
    assert_eq!(app.browsers().unwrap().changes, 2);
}

#[test]
fn it_is_off_until_it_is_turned_on_and_off_again_after() {
    let folder = folder("off");
    let link = link(&folder, "off");
    let app = open(&config(&folder), &link);
    let browsers = app.browsers().expect("answers");
    assert!(!browsers.on && browsers.paired.is_empty() && browsers.why.is_none());
    assert_eq!(Browser::new(&link).open("x").outcome, Outcome::Failed);
    let door = door::named(&link).expect("a door");
    assert_eq!(door::knock(&door).unwrap_err(), door::DoorError::NotRunning);
    assert!(!folder.join("guacara.browsers").exists(), "nothing written");

    assert!(app.serve_browsers(true).expect("answers").on);
    assert!(
        app.serve_browsers(true).expect("answers").on,
        "again is fine"
    );
    assert!(door::knock(&door).is_ok());

    // One with other settings runs beside it, and a browser finds both and tells them apart.
    let work = folder.join("work.cfg");
    std::fs::copy(folder.join("guacara.cfg"), &work).expect("copied");
    let other = open(&work, &link);
    assert!(other.serve_browsers(true).expect("answers").on);
    let found = Browser::new(&link).find();
    assert_eq!(found.len(), 2);
    assert_ne!(found[0].app, found[1].app);
    assert_eq!(found[1].name, "Guácara (work)");

    assert!(!app.serve_browsers(false).expect("answers").on);
    assert_eq!(door::knock(&door).unwrap_err(), door::DoorError::NotRunning);
}

#[test]
fn paired_in_the_app_filled_from_an_open_vault_and_forgotten() {
    let folder = folder("walk");
    let link = link(&folder, "walk");
    let app = open(&config(&folder), &link);
    app.serve_browsers(true).expect("answers");

    let mut browser = Browser::new(&link);
    let pair = Pair {
        key: key(),
        name: "Chrome on Windows".to_owned(),
        app: browser.find().remove(0).app,
    };
    browser.send(None, Some(pair), None);
    let code = browser.next().code.expect("a code");
    let asked = question(&app);
    assert_eq!(asked.kind, Asked::Pair);
    assert_eq!(asked.browser, "Chrome on Windows");
    assert_eq!(asked.code.as_deref(), Some(code.as_str()));
    let after = app.answer_browser(asked.id, true).expect("answers");
    let answer = browser.next().answer.expect("an answer");
    assert_eq!(answer.outcome, Outcome::Done, "{answer:?} {after:?}");
    let id = answer.app.expect("the app's id");
    let paired = app.browsers().expect("answers").paired;
    assert_eq!(paired.len(), 1);
    assert!(paired[0].paired_at.is_some());

    // Both vaults are locked, and asking opens neither.
    let url = "https://mail.example.test";
    let logins = || Request::Logins {
        url: url.to_owned(),
    };
    let answer = browser.ask(logins());
    assert_eq!((answer.outcome, answer.locked_vaults), (Outcome::Locked, 2));

    // With the first open, the second one's password could be read, and still it is not opened.
    unlock(&app);
    let answer = browser.ask(logins());
    assert_eq!((answer.outcome, answer.locked_vaults), (Outcome::Done, 1));
    assert_eq!(answer.logins.len(), 1, "{:?}", answer.logins);
    assert_eq!(answer.logins[0].username.as_deref(), Some("ana"));
    let locked = browser.ask(fill(url, "secret:work/work-mail"));
    assert_eq!(locked.outcome, Outcome::Locked);
    assert_eq!(browser.ask(logins()).locked_vaults, 1);

    let answer = browser.ask(fill(url, &answer.logins[0].item));
    let filled = answer.filled.expect("filled");
    assert_eq!(filled.password.expect("a password").expose(), SEEDED);

    // Another site is a question, which the window can answer while it does other things.
    browser.send(
        None,
        None,
        Some(fill("https://evil.test", "secret:home/mail")),
    );
    let asked = question(&app);
    assert_eq!(asked.kind, Asked::Fill);
    assert_eq!(asked.site.as_deref(), Some("https://evil.test"));
    assert_eq!(asked.saved_for, ["mail.example.test"]);
    assert_eq!(asked.more_hosts, 0);
    assert_eq!(app.instances().expect("answers").instances.len(), 2);
    app.answer_browser(asked.id, false).expect("answers");
    let answer = browser.next().answer.expect("an answer");
    assert_eq!(answer.outcome, Outcome::Refused);

    assert_eq!(browser.ask(Request::Show {}).outcome, Outcome::Done);
    assert_eq!(app.browsers().expect("answers").shows, 1);

    app.lock("home").expect("answers");
    let answer = browser.ask(fill(url, "secret:home/mail"));
    assert_eq!(answer.outcome, Outcome::Locked);
    unlock(&app);

    // The pairing outlives the app; a value and a key are in no file it keeps.
    drop(browser);
    drop(app);
    let app = open(&folder.join("guacara.cfg"), &link);
    app.serve_browsers(true).expect("answers");
    unlock(&app);
    let mut browser = Browser::new(&link);
    assert_eq!(browser.open(&id).outcome, Outcome::Done);
    let file = std::fs::read_to_string(folder.join("guacara.browsers/paired.json"))
        .expect("the paired browsers");
    assert!(file.contains("Chrome on Windows") && file.contains(&paired[0].peer));
    assert!(!file.contains(key().expose()) && !file.contains(SEEDED));

    let left = app.forget_browser(&paired[0].peer).expect("answers");
    assert!(left.paired.is_empty());
    let answer = browser.ask(fill(url, "secret:home/mail"));
    assert_eq!(answer.outcome, Outcome::Unpaired);
    assert_eq!(browser.open(&id).outcome, Outcome::Unpaired);
}

/// Registers with a profile of the test's own, never with the user's browsers.
fn with_command(folder: &Path, command: &Path) -> AppProvider {
    AppProvider::try_from(AppSettings {
        config: Some(config(folder).display().to_string()),
        link: Some(link(folder, "setup")),
        command: Some(command.display().to_string()),
        browser_profile: Some(folder.join("profile").display().to_string()),
    })
    .expect("opens")
}

#[test]
fn a_browser_is_told_of_the_command_only_when_asked_and_told_to_forget_it() {
    let folder = folder("setup");
    let (command, other) = (folder.join("guacara"), folder.join("another"));
    std::fs::write(&command, "").expect("written");
    std::fs::write(&other, "").expect("written");
    let app = with_command(&folder, &command);
    let before = app.browser_setup().expect("answers");
    assert_eq!(before.command, Some(command.display().to_string()));
    assert!(before.browsers.is_empty() && before.why.is_none());
    assert!(!folder.join("profile").exists(), "looking writes nothing");
    assert_eq!(app.agents().expect("answers").command, before.command);

    let after = app.set_up_browsers(true).expect("answers");
    assert_eq!(after.why, None);
    assert_eq!(after.browsers.len(), 1);
    assert!(after.browsers[0].works && after.browsers[0].own);
    assert_eq!(after.browsers[0].program, before.command);

    // To another copy of the app, that is another one's command.
    let seen = with_command(&folder, &other).browser_setup();
    let seen = seen.expect("answers").browsers;
    assert!(seen[0].works && !seen[0].own);
    std::fs::remove_file(&command).expect("removed");
    let gone = app.browser_setup().expect("answers");
    assert_eq!(gone.command, None);
    assert!(!gone.browsers[0].works && !gone.browsers[0].own);

    let over = app.set_up_browsers(false).expect("answers");
    assert!(over.browsers.is_empty() && over.why.is_none());
}

#[test]
fn an_app_that_came_without_the_command_tells_no_browser_anything() {
    let folder = folder("no-command");
    let app = with_command(&folder, &folder.join("guacara"));
    let answer = app.set_up_browsers(true).expect("answers");
    assert!(
        answer
            .why
            .expect("says so")
            .contains("without the guacara command")
    );
    assert!(answer.browsers.is_empty() && !folder.join("profile").exists());
}
