//! The whole link over memory: what a browser would write to the relay on one side, a stand-in for the app's vaults on
//! the other, and the person's answers given by the test.
#![allow(clippy::std_instead_of_core, clippy::std_instead_of_alloc)]

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use cabuya::auth::{Identity, Method, Proof, Sealed, Trust, prove_out};
use cabuya::mux::{Limits, Mux, Side, StreamEnd};
use cabuya::peers::{MemoryPeers, PeerRecord, PeerStore};
use coqui_transport::frame::LengthPrefix;
use coqui_transport::memory::{Stream, pipe};
use coqui_transport::{Channel, Failure, StreamChannel, StreamChannelBuilder};
use guacara_api::{Field, FieldInfo, ItemInfo, Looked, Outcome as Kept, Read, Writing};
use guacara_browser::door::DoorError;
use guacara_browser::message::{LOGINS, MAX_MESSAGE, PAIR};
use guacara_browser::relay::{self, Find, Found, FromBrowser, Open, Pair, ToBrowser};
use guacara_browser::{
    Answer, Match, Outcome, Question, Request, Service, Standing, Subject, Vaults, Want,
};
use guatiao::Secret;
use guatiao::value::wire;
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

const WAIT: Duration = Duration::from_secs(20);
const PASSWORD: &str = "MARKER-PASSWORD";
const CODE: &str = "123456";

/// Two vaults: one that can be locked, and one that always is.
#[derive(Default)]
struct Fake {
    locked: AtomicBool,
    reads: AtomicU32,
    writes: AtomicU32,
}

fn login(id: &str, title: &str, hosts: &[&str]) -> ItemInfo {
    let mut username = FieldInfo::new("username", "text");
    username.public = true;
    let mut password = FieldInfo::new("password", "password");
    password.main = true;
    let mut info = ItemInfo::new(id, "login").with_fields(
        vec![username, password, FieldInfo::new("totp", "totp")],
        vec![],
    );
    info.title = Some(title.into());
    info.revision = Some("revision".into());
    info.hosts = hosts.iter().map(ToString::to_string).collect();
    info
}

impl Fake {
    fn all() -> Vec<ItemInfo> {
        let mut note = login("note", "A note", &["example.com"]);
        note.kind = "note".into();
        let mut hidden = login("hidden", "Hidden name", &["hidden.test"]);
        hidden.fields[0].public = false;
        let first = "bank.test\u{2028}Only\u{61c} this\u{202e}\nsite";
        let mut hosts = vec![first.to_owned(), "\u{200b}".to_owned(), "h".repeat(9000)];
        hosts.extend((0..5000).map(|n| format!("host{n}.test")));
        let many: Vec<&str> = hosts.iter().map(String::as_str).collect();
        let odd = format!("Two\u{2028}lines\u{61c}\r\n{}", "long ".repeat(4000));
        vec![
            login("many", &odd, &many),
            login("www", "Shop", &["www.example.com"]),
            login("main", "Example", &["example.com"]),
            login("other", "Elsewhere", &["elsewhere.test"]),
            login("a/b #1", "Odd id", &["odd.test"]),
            note,
            hidden,
        ]
    }
}

impl Vaults for Fake {
    fn standing(&self) -> Standing {
        let locked = self.locked.load(Ordering::SeqCst);
        Standing {
            open: u32::from(!locked),
            locked: 1 + u32::from(locked),
        }
    }

    fn items(&self) -> Vec<(String, ItemInfo)> {
        if self.locked.load(Ordering::SeqCst) {
            return vec![];
        }
        Self::all()
            .into_iter()
            .map(|item| ("home".to_string(), item))
            .collect()
    }

    fn look(&self, vault: &str, item: &str) -> Looked {
        if vault != "home" || self.locked.load(Ordering::SeqCst) {
            return Looked::not(Kept::Locked, "a fake");
        }
        // Found in any letter case, as some vaults do.
        let found = Self::all()
            .into_iter()
            .find(|info| info.id.eq_ignore_ascii_case(item));
        match found {
            Some(info) => Looked::of(info),
            None => Looked::not(Kept::Missing, "a fake"),
        }
    }

    fn read(&self, vault: &str, item: &str, fields: Vec<String>) -> Read {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let looked = self.look(vault, item);
        let Some(info) = looked.item else {
            return Read::not(looked.outcome, "a fake");
        };
        let read = fields.iter().map(|name| {
            let field = info.fields.iter().find(|f| &f.name == name).unwrap();
            let value = match name.as_str() {
                "username" => "alice",
                "password" => PASSWORD,
                _ => CODE,
            };
            let mut read = Field::new(name, value);
            read.public = field.public;
            if name == "totp" {
                read.expires_in = Some(17);
            }
            read
        });
        Read::of(read.collect())
    }

    fn writable(&self) -> Vec<String> {
        if self.locked.load(Ordering::SeqCst) {
            vec![]
        } else {
            vec!["home".into()]
        }
    }

    fn write(&self, vault: &str, writing: Writing) -> Kept {
        assert_eq!(vault, "home");
        if self.locked.load(Ordering::SeqCst) {
            return Kept::Locked;
        }
        self.writes.fetch_add(1, Ordering::SeqCst);
        assert!(!format!("{writing:?}").contains(PASSWORD));
        if writing.item.is_some() {
            assert_eq!(writing.item.as_deref(), Some("main"));
            assert_eq!(writing.expect.as_deref(), Some("revision"));
            assert_eq!(writing.fields.len(), 1);
            assert_eq!(writing.fields[0].name, "password");
            assert!(writing.title.is_none() && writing.hosts.is_none() && writing.kind.is_none());
            return Kept::Conflict;
        }
        assert!(writing.create_only);
        assert_eq!(writing.title.as_deref(), Some("example.com"));
        assert_eq!(writing.kind.as_deref(), Some("login"));
        assert_eq!(writing.hosts.unwrap(), ["example.com:8443"]);
        assert!(writing.fields[0].public && !writing.fields[1].public);
        assert_eq!(writing.fields[0].value.expose(), "alice");
        assert!(writing.fields[1].value.expose() == PASSWORD);
        Kept::Done
    }
}

/// The app: a service, and a thread for each connection made to it.
struct App {
    service: Service,
    peers: Arc<MemoryPeers>,
    vaults: Arc<Fake>,
    id: String,
}

impl App {
    fn new() -> Self {
        let identity = Identity::generate(Method::Noise).unwrap();
        let id = identity.peer_id().to_string();
        let peers = Arc::new(MemoryPeers::default());
        let vaults = Arc::new(Fake::default());
        Self {
            service: Service::new("A test's app", vaults.clone(), peers.clone(), identity),
            peers,
            vaults,
            id,
        }
    }

    fn knock(service: &Service) -> StreamChannel {
        let (ours, theirs) = pipe(1 << 16);
        let service = service.clone();
        thread::spawn(move || {
            let _ = service.serve(&proving(ours));
        });
        proving(theirs)
    }

    fn browser(&self, key: u8) -> Browser {
        let service = self.service.clone();
        Browser::new(key, move |door| {
            (door == 0).then(|| Ok(Self::knock(&service)))
        })
    }

    /// A browser the person has paired, with its link open.
    fn paired(&self, key: u8) -> Browser {
        let mut browser = self.browser(key);
        self.pair(key);
        let answer = browser.open(&self.id);
        assert_eq!(answer.outcome, Outcome::Done, "{answer:?}");
        browser
    }

    fn pair(&self, key: u8) {
        let record = PeerRecord::new(&peer(key))
            .granting(LOGINS)
            .claiming("name", "A test's browser");
        self.peers.put(&record).unwrap();
    }

    fn question(&self) -> Question {
        until(|| self.service.asking().question())
    }

    fn reads(&self) -> u32 {
        self.vaults.reads.load(Ordering::SeqCst)
    }
}

fn until<T>(mut look: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(started.elapsed() < WAIT, "it did not happen in time");
        thread::sleep(Duration::from_millis(5));
    }
}

fn proving(stream: Stream) -> StreamChannel {
    StreamChannelBuilder::new()
        .codec(LengthPrefix::u32_le().refuse_empty())
        .stream(stream)
        .max_message(cabuya::auth::MAX_PROOF_MESSAGE)
        .build()
        .unwrap()
}

fn peer(key: u8) -> String {
    let identity = Identity::from_secret(Method::Noise, &[key; 32]).unwrap();
    identity.peer_id().to_string()
}

/// A browser with the extension: it writes to the relay's input and reads its output.
struct Browser {
    key: u8,
    last: u32,
    channel: StreamChannel,
    kept: HashMap<u32, Vec<ToBrowser>>,
    relay: Option<JoinHandle<()>>,
}

impl Browser {
    fn new(
        key: u8,
        dial: impl Fn(usize) -> Option<Result<StreamChannel, DoorError>> + Send + Sync + 'static,
    ) -> Self {
        let (ours, theirs) = pipe(1 << 16);
        let relay = thread::spawn(move || relay::run(&relay::browser(theirs).unwrap(), dial));
        let channel = StreamChannelBuilder::new()
            .codec(LengthPrefix::u32_le())
            .stream(ours)
            .max_message(relay::MAX_TO_BROWSER)
            .build()
            .unwrap();
        Self {
            key,
            last: 0,
            channel,
            kept: HashMap::new(),
            relay: Some(relay),
        }
    }

    fn key(&self) -> Secret<String> {
        Secret::new(STANDARD.encode([self.key; 32]))
    }

    fn send(&mut self, mut message: FromBrowser) -> u32 {
        self.last += 1;
        message.id = self.last;
        let text = json::to_string_of(&message, Presentation::new()).unwrap();
        self.channel.send(text.as_bytes()).unwrap();
        self.last
    }

    fn next(&mut self, id: u32) -> ToBrowser {
        loop {
            if let Some(kept) = self.kept.get_mut(&id).filter(|kept| !kept.is_empty()) {
                return kept.remove(0);
            }
            let bytes = self.channel.receive(Some(WAIT)).unwrap().expect("open");
            let text = String::from_utf8(bytes).unwrap();
            let message: ToBrowser = json::from_str_as(&text, Presentation::new()).unwrap();
            self.kept.entry(message.id).or_default().push(message);
        }
    }

    fn answer(&mut self, id: u32) -> Answer {
        self.next(id).answer.expect("an answer")
    }

    fn start(&mut self, ask: Request) -> u32 {
        self.send(FromBrowser {
            id: 0,
            find: None,
            open: None,
            pair: None,
            ask: Some(ask),
        })
    }

    fn ask(&mut self, ask: Request) -> Answer {
        let id = self.start(ask);
        self.answer(id)
    }

    fn open(&mut self, app: &str) -> Answer {
        let open = Open {
            key: self.key(),
            app: app.into(),
        };
        let id = self.send(FromBrowser {
            id: 0,
            find: None,
            open: Some(open),
            pair: None,
            ask: None,
        });
        self.answer(id)
    }

    /// Which apps run, each with its name.
    fn find(&mut self) -> Vec<Found> {
        let id = self.send(FromBrowser {
            id: 0,
            find: Some(Find {}),
            open: None,
            pair: None,
            ask: None,
        });
        self.next(id).found.expect("which ones")
    }

    fn pair(&mut self, app: &str, name: &str) -> u32 {
        let pair = Pair {
            key: self.key(),
            name: name.into(),
            app: app.into(),
        };
        self.send(FromBrowser {
            id: 0,
            find: None,
            open: None,
            pair: Some(pair),
            ask: None,
        })
    }

    fn close(mut self) {
        self.channel.close();
        self.relay.take().unwrap().join().unwrap();
    }
}

fn logins(url: &str) -> Request {
    Request::Logins { url: url.into() }
}

fn fill(url: &str, item: &str, want: &[Want]) -> Request {
    Request::Fill {
        url: url.into(),
        item: item.into(),
        want: want.to_vec(),
    }
}

const SAVE_SITE: &str = "https://example.com:8443";

fn save(username: &str, password: &str) -> Request {
    Request::Save {
        url: SAVE_SITE.into(),
        username: Some(username.into()),
        password: Secret::new(password.into()),
    }
}

const ALL: &[Want] = &[Want::Username, Want::Password, Want::Code];

#[test]
fn pairing_shows_both_sides_one_code_and_keeps_only_the_public_key() {
    let app = App::new();
    let mut browser = app.browser(1);
    let id = browser.pair(&app.id, "Chrome \u{202e}on this\ncomputer");
    let shown = browser.next(id);
    assert!(shown.answer.is_none());
    let question = app.question();
    let Subject::Pair {
        browser: name,
        code,
    } = &question.subject
    else {
        panic!("not a pairing: {question:?}");
    };
    assert_eq!(name, "Chrome on thiscomputer", "nothing that hides text");
    assert_eq!(shown.code.as_ref(), Some(code));
    assert_eq!(code.len(), 7, "{code}");
    // Nothing is given before the person says so, on this link or another.
    assert!(app.peers.get(&peer(1)).unwrap().is_none());
    assert!(app.service.asking().answer(question.id, true));
    let answer = browser.answer(id);
    assert_eq!(answer.outcome, Outcome::Done, "{answer:?}");
    assert_eq!(answer.app.as_ref(), Some(&app.id));

    let kept = app.peers.get(&peer(1)).unwrap().unwrap();
    let paired = guacara_browser::Paired::from(&kept);
    assert_eq!(paired.name, "Chrome on thiscomputer");
    assert!(paired.paired_at.is_some());
    assert!(!format!("{kept:?}").contains(&STANDARD.encode([1; 32])));

    // The same link serves at once, and so does the next one.
    assert_eq!(browser.ask(Request::Status {}).outcome, Outcome::Done);
    assert_eq!(browser.open(&app.id).outcome, Outcome::Done);
    browser.close();
}

#[test]
fn a_pairing_the_person_refuses_gives_nothing() {
    let app = App::new();
    let mut browser = app.browser(1);
    let id = browser.pair(&app.id, "Chrome");
    browser.next(id);
    app.service.asking().answer(app.question().id, false);
    let answer = browser.answer(id);
    assert_eq!(answer.outcome, Outcome::Refused);
    assert!(answer.app.is_none());
    assert!(app.peers.get(&peer(1)).unwrap().is_none());
    assert_eq!(browser.ask(Request::Status {}).outcome, Outcome::Unpaired);
}

#[test]
fn a_second_pairing_waits_for_no_one_and_a_closed_browser_withdraws_its_own() {
    let app = App::new();
    let mut first = app.browser(1);
    let id = first.pair(&app.id, "First");
    first.next(id);
    app.question();
    let mut second = app.browser(2);
    let asked = second.pair(&app.id, "Second");
    second.next(asked);
    assert_eq!(second.answer(asked).outcome, Outcome::Busy);
    first.close();
    until(|| app.service.asking().question().is_none().then_some(()));
    assert!(app.peers.get(&peer(1)).unwrap().is_none());
}

#[test]
fn an_unpaired_browser_gets_nothing() {
    let app = App::new();
    let mut browser = app.browser(1);
    assert_eq!(browser.open(&app.id).outcome, Outcome::Unpaired);
    for ask in [
        Request::Status {},
        Request::Show {},
        logins("https://example.com"),
        fill("https://example.com", "secret:home/main", ALL),
        save("alice", PASSWORD),
    ] {
        let answer = browser.ask(ask);
        assert_eq!(answer.outcome, Outcome::Unpaired);
        assert_eq!(answer.locked_vaults, 0, "not even how many are locked");
        assert!(answer.logins.is_empty() && answer.filled.is_none());
    }
    assert_eq!(app.reads(), 0);
    assert_eq!(app.service.asking().shows(), 0);
}

#[test]
fn save_bounds_are_refused_over_the_wire_before_a_question() {
    let app = App::new();
    let mut browser = app.paired(1);
    for request in [
        save("alice", ""),
        save("alice", &"é".repeat(1025)),
        save(&"é".repeat(1025), PASSWORD),
        save("alice\nbob", PASSWORD),
    ] {
        assert!(!format!("{request:?}").contains(PASSWORD));
        let answer = browser.ask(request);
        assert_eq!(answer.outcome, Outcome::Refused);
        assert!(!format!("{answer:?}").contains(PASSWORD));
        assert!(app.service.asking().question().is_none());
    }
    let boundary = browser.start(save(&"é".repeat(1024), &"é".repeat(1024)));
    let question = app.question();
    assert!(app.service.asking().answer_save(question.id, None));
    assert_eq!(browser.answer(boundary).outcome, Outcome::Refused);
}

#[test]
fn save_always_asks_and_uses_only_the_offered_choices() {
    let app = App::new();
    let mut browser = app.paired(1);
    let mut second = app.paired(2);
    for (choice, outcome, writes) in [
        (None, Outcome::Refused, 0),
        (Some(2), Outcome::Refused, 0),
        (Some(0), Outcome::Done, 1),
        (Some(1), Outcome::Refused, 2),
    ] {
        let id = browser.start(save("alice", PASSWORD));
        let question = app.question();
        assert!(!format!("{question:?}").contains(PASSWORD));
        let Subject::Save {
            site,
            username,
            vaults,
            updates,
            default_choice,
            ..
        } = question.subject
        else {
            panic!("expected a save question");
        };
        assert_eq!(site, SAVE_SITE);
        assert_eq!(username.as_deref(), Some("alice"));
        assert_eq!(vaults, ["home"]);
        assert_eq!(default_choice, None, "there is a login to update");
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].item, "main");
        assert!(!app.service.asking().answer(question.id, true));
        assert_eq!(second.ask(save("alice", PASSWORD)).outcome, Outcome::Busy);
        assert!(app.service.asking().answer_save(question.id, choice));
        let answer = browser.answer(id);
        assert_eq!(answer.outcome, outcome);
        assert!(answer.filled.is_none() && !format!("{answer:?}").contains(PASSWORD));
        if choice == Some(1) {
            assert!(answer.why.unwrap().contains("changed"));
        }
        assert_eq!(app.vaults.writes.load(Ordering::SeqCst), writes);
    }
}

#[test]
fn saving_never_opens_a_vault_and_a_gone_browser_withdraws_its_question() {
    let app = App::new();
    let mut browser = app.paired(1);
    app.vaults.locked.store(true, Ordering::SeqCst);
    assert_eq!(
        browser.ask(save("alice", PASSWORD)).outcome,
        Outcome::Locked
    );
    assert!(app.service.asking().question().is_none());
    app.vaults.locked.store(false, Ordering::SeqCst);
    let id = browser.start(save("alice", PASSWORD));
    let question = app.question();
    app.vaults.locked.store(true, Ordering::SeqCst);
    assert!(app.service.asking().answer_save(question.id, Some(0)));
    assert_eq!(browser.answer(id).outcome, Outcome::Locked);
    app.vaults.locked.store(false, Ordering::SeqCst);
    browser.start(save("alice", PASSWORD));
    let question = app.question();
    browser.close();
    until(|| app.service.asking().question().is_none().then_some(()));
    assert!(!app.service.asking().answer_save(question.id, Some(0)));
    assert_eq!(app.vaults.writes.load(Ordering::SeqCst), 0);
}

#[test]
fn a_removed_browser_is_refused_on_the_link_it_has_and_on_a_new_one() {
    let app = App::new();
    let mut browser = app.paired(1);
    assert_eq!(browser.ask(Request::Status {}).outcome, Outcome::Done);
    app.peers.remove(&peer(1)).unwrap();
    let answer = browser.ask(fill("https://example.com", "secret:home/main", ALL));
    assert_eq!(answer.outcome, Outcome::Unpaired);
    assert_eq!(browser.open(&app.id).outcome, Outcome::Unpaired);
    assert_eq!(app.reads(), 0);
}

#[test]
fn a_browser_removed_while_the_person_is_asked_gets_nothing() {
    let app = App::new();
    let mut browser = app.paired(1);
    let id = browser.start(fill("https://evil.test", "secret:home/main", ALL));
    let question = app.question();
    app.peers.remove(&peer(1)).unwrap();
    app.service.asking().answer(question.id, true);
    assert_eq!(browser.answer(id).outcome, Outcome::Unpaired);
    assert_eq!(app.reads(), 0);
}

#[test]
fn the_logins_of_a_site_are_named_without_a_secret_the_exact_ones_first() {
    let app = App::new();
    let mut browser = app.paired(1);
    let answer = browser.ask(logins("https://example.com/sign-in?next=/"));
    assert_eq!(answer.outcome, Outcome::Done, "{answer:?}");
    assert_eq!(answer.locked_vaults, 1);
    let [exact, other] = answer.logins.as_slice() else {
        panic!("two, and not the note: {answer:?}");
    };
    assert_eq!(exact.title, "Example");
    assert_eq!(exact.username.as_deref(), Some("alice"));
    assert_eq!((exact.matched, exact.asks), (Match::Exact, false));
    assert!(exact.has_code && exact.saved_for.is_none());
    assert_eq!((other.matched, other.asks), (Match::OtherHost, true));
    assert_eq!(other.saved_for.as_deref(), Some("www.example.com"));

    for near in [
        "https://example.com.evil.test",
        "https://notexample.com",
        "https://ex\u{430}mple.com",
        "https://192.0.2.7",
    ] {
        let answer = browser.ask(logins(near));
        assert_eq!(answer.outcome, Outcome::Done);
        assert!(answer.logins.is_empty(), "{near}: {answer:?}");
    }
    let hidden = browser.ask(logins("https://hidden.test"));
    assert_eq!(hidden.logins[0].username, None, "not a public field");
    let page = browser.ask(logins("chrome://settings"));
    assert_eq!(page.outcome, Outcome::Refused);
}

#[test]
fn a_login_is_filled_with_what_was_asked_for_and_nothing_else() {
    let app = App::new();
    let mut browser = app.paired(1);
    let url = "https://example.com";
    let answer = browser.ask(fill(url, "secret:home/main", &[Want::Password]));
    assert_eq!(answer.outcome, Outcome::Done, "{answer:?}");
    let filled = answer.filled.unwrap();
    assert_eq!(filled.password.unwrap().expose(), PASSWORD);
    assert!(filled.username.is_none() && filled.code.is_none());

    let all = browser.ask(fill(url, "secret:home/main", ALL));
    let filled = all.filled.unwrap();
    assert_eq!(filled.username.unwrap().expose(), "alice");
    assert_eq!(filled.code.unwrap().expose(), CODE);
    assert_eq!(filled.code_ends_in, Some(17));

    // An id with anything in it comes back as the listing named it.
    let odd = browser.ask(logins("https://odd.test")).logins.remove(0);
    let answer = browser.ask(fill("https://odd.test", &odd.item, ALL));
    assert_eq!(answer.outcome, Outcome::Done, "{odd:?} {answer:?}");
}

#[test]
fn a_login_of_another_site_is_given_only_when_the_person_says_so_in_the_app() {
    let app = App::new();
    let mut browser = app.paired(1);
    let asked = |url: &str| fill(url, "secret:home/main", ALL);
    for (url, related, exposed) in [
        ("https://evil.test", false, false),
        ("https://example.com.evil.test", false, false),
        ("https://www.example.com", true, false),
        ("http://example.com", true, true),
    ] {
        let before = app.reads();
        let id = browser.start(asked(url));
        let question = app.question();
        let Subject::Fill {
            title,
            site,
            saved_for,
            related: is_related,
            exposed: is_exposed,
            ..
        } = &question.subject
        else {
            panic!("{question:?}");
        };
        assert_eq!((title.as_str(), site.as_str()), ("Example", url));
        assert_eq!(saved_for, &["example.com"]);
        assert_eq!((*is_related, *is_exposed), (related, exposed), "{url}");
        app.service.asking().answer(question.id, false);
        let answer = browser.answer(id);
        assert_eq!(answer.outcome, Outcome::Refused);
        assert!(answer.filled.is_none());
        assert_eq!(app.reads(), before, "nothing was read for {url}");
    }
    let id = browser.start(asked("https://evil.test"));
    app.service.asking().answer(app.question().id, true);
    assert_eq!(browser.answer(id).outcome, Outcome::Done);
}

#[test]
fn what_an_item_says_of_itself_stays_one_short_line_in_a_question() {
    let app = App::new();
    let mut browser = app.paired(1);
    let id = browser.start(fill("https://evil.test", "secret:home/many", ALL));
    let question = app.question();
    let Subject::Fill {
        title,
        saved_for,
        more_hosts,
        ..
    } = &question.subject
    else {
        panic!("{question:?}");
    };
    assert!(title.starts_with("Twolineslong"), "{title:?}");
    assert!(title.chars().count() <= 200);
    assert_eq!((saved_for.len(), *more_hosts), (5, 4998));
    assert_eq!(saved_for[0], "bank.testOnly thissite");
    assert!(saved_for.iter().all(|host| host.chars().count() <= 200));
    let shown = saved_for.concat() + title;
    assert!(
        !shown.contains(['\u{2028}', '\u{61c}', '\u{202e}', '\n']),
        "{shown:?}"
    );
    app.service.asking().answer(question.id, false);
    assert_eq!(browser.answer(id).outcome, Outcome::Refused);
}

#[test]
fn a_question_that_waits_holds_up_no_other_request() {
    let app = App::new();
    let mut browser = app.paired(1);
    let waiting = browser.start(fill("https://evil.test", "secret:home/main", ALL));
    let question = app.question();
    assert_eq!(browser.ask(Request::Status {}).outcome, Outcome::Done);
    assert_eq!(browser.ask(Request::Show {}).outcome, Outcome::Done);
    assert_eq!(app.service.asking().shows(), 1);
    let answer = browser.ask(fill("https://example.com", "secret:home/main", ALL));
    assert_eq!(answer.outcome, Outcome::Done);
    app.service.asking().answer(question.id, false);
    assert_eq!(browser.answer(waiting).outcome, Outcome::Refused);
}

#[test]
fn what_is_no_login_of_an_open_vault_is_not_given() {
    let app = App::new();
    let mut browser = app.paired(1);
    let url = "https://example.com";
    for (item, outcome) in [
        ("secret:home/nothing", Outcome::Missing),
        ("secret:home/MAIN", Outcome::Missing),
        ("secret:home/note", Outcome::Refused),
        ("secret:home/main#password", Outcome::Missing),
        ("main", Outcome::Missing),
        ("", Outcome::Missing),
        ("secret:closed/main", Outcome::Locked),
    ] {
        let answer = browser.ask(fill(url, item, ALL));
        assert_eq!(answer.outcome, outcome, "{item:?}");
        assert!(answer.filled.is_none());
    }
    assert_eq!(app.reads(), 0);
}

#[test]
fn a_locked_app_says_locked_and_nothing_more() {
    let app = App::new();
    let mut browser = app.paired(1);
    app.vaults.locked.store(true, Ordering::SeqCst);
    for ask in [
        Request::Status {},
        logins("https://example.com"),
        fill("https://example.com", "secret:home/main", ALL),
    ] {
        let answer = browser.ask(ask);
        assert_eq!(answer.outcome, Outcome::Locked, "{answer:?}");
        assert!(answer.logins.is_empty() && answer.filled.is_none());
    }
    assert_eq!(app.reads(), 0);
    assert_eq!(browser.ask(Request::Show {}).outcome, Outcome::Done);
}

#[test]
fn an_app_that_is_not_there_or_goes_away_is_said_to_be() {
    let mut alone = Browser::new(1, |door| (door < 2).then_some(Err(DoorError::NotRunning)));
    assert_eq!(alone.open(&peer(9)).outcome, Outcome::NotRunning);
    assert_eq!(alone.ask(Request::Status {}).outcome, Outcome::NotRunning);

    let app = App::new();
    let mut browser = app.paired(1);
    let waiting = browser.start(fill("https://evil.test", "secret:home/main", ALL));
    app.question();
    app.service.stop();
    assert_ne!(browser.answer(waiting).outcome, Outcome::Done);
    until(|| {
        let outcome = browser.ask(Request::Status {}).outcome;
        assert_ne!(outcome, Outcome::Unpaired);
        (outcome == Outcome::NotRunning).then_some(())
    });
}

#[test]
fn an_app_closed_while_nothing_is_asked_leaves_no_later_request_waiting() {
    for round in 0..12 {
        let app = App::new();
        let mut browser = app.paired(1);
        app.service.stop();
        // The end comes to the relay at any moment of these requests.
        thread::sleep(Duration::from_millis(round * 30));
        until(|| {
            let started = Instant::now();
            let outcome = browser.ask(Request::Status {}).outcome;
            assert!(started.elapsed() < Duration::from_secs(5), "round {round}");
            assert_ne!(outcome, Outcome::Unpaired);
            (outcome == Outcome::NotRunning).then_some(())
        });
        browser.close();
    }
}

#[test]
fn another_app_is_not_taken_for_the_one_that_was_paired() {
    let (paired, stranger) = (App::new(), App::new());
    stranger.pair(1);
    let mut browser = stranger.browser(1);
    let answer = browser.open(&paired.id);
    assert_eq!(answer.outcome, Outcome::OtherApp, "{answer:?}");
    // And no link was kept to it.
    assert_eq!(browser.ask(Request::Status {}).outcome, Outcome::NotRunning);
}

#[test]
fn every_app_that_runs_is_found_and_each_is_reached_wherever_it_is() {
    let apps = [App::new(), App::new()];
    let doors: Vec<Service> = apps.iter().map(|app| app.service.clone()).collect();
    // The first door is one nobody is behind, and the last is the first app's again.
    let mut browser = Browser::new(1, move |door| match door {
        0 => Some(Err(DoorError::NotRunning)),
        1..=3 => Some(Ok(App::knock(&doors[(door - 1) % 2]))),
        _ => None,
    });
    let found = browser.find();
    let ids: Vec<&str> = found.iter().map(|each| each.app.as_str()).collect();
    assert_eq!(ids, [apps[0].id.as_str(), apps[1].id.as_str()]);
    assert_eq!(found[1].name, "A test's app");
    // Nobody is asked, and nobody is paired by it.
    assert!(
        apps.iter()
            .all(|app| app.service.asking().question().is_none())
    );

    let id = browser.pair(&apps[1].id, "Chrome");
    assert!(browser.next(id).code.is_some());
    let question = apps[1].question();
    assert!(apps[0].service.asking().question().is_none());
    assert!(apps[1].service.asking().answer(question.id, true));
    assert_eq!(browser.answer(id).app.as_ref(), Some(&apps[1].id));
    assert_eq!(browser.open(&apps[1].id).outcome, Outcome::Done);
    assert_eq!(browser.open(&apps[0].id).outcome, Outcome::Unpaired);

    apps[1].service.stop();
    assert_eq!(browser.find().len(), 1);
}

#[test]
fn the_relay_answers_what_it_cannot_read_and_goes_on() {
    let app = App::new();
    let mut browser = app.paired(1);
    for bad in [
        "",
        "{",
        "[]",
        "null",
        "{\"id\":\"one\"}",
        "{\"id\":1,\"ask\":{\"op\":\"everything\"}}",
        "\u{0}",
    ] {
        if bad.is_empty() {
            continue;
        }
        browser.channel.send(bad.as_bytes()).unwrap();
        assert_eq!(browser.answer(0).outcome, Outcome::Failed, "{bad:?}");
    }
    browser.channel.send(&[0xff, 0xfe]).unwrap();
    assert_eq!(browser.answer(0).outcome, Outcome::Failed);
    let id = browser.send(FromBrowser {
        id: 0,
        find: None,
        open: None,
        pair: None,
        ask: None,
    });
    assert_eq!(browser.answer(id).outcome, Outcome::Failed);
    assert_eq!(browser.ask(Request::Status {}).outcome, Outcome::Done);
}

#[test]
fn a_frame_over_the_limit_ends_the_relay_without_being_kept() {
    for head in [
        u32::try_from(relay::MAX_FROM_BROWSER).unwrap() + 1,
        u32::MAX,
        0,
    ] {
        let (mut ours, theirs) = pipe(1 << 16);
        let relay = thread::spawn(move || {
            relay::run(&relay::browser(theirs).unwrap(), |_| None);
        });
        ours.write_all(&head.to_ne_bytes()).unwrap();
        until(|| relay.is_finished().then_some(()));
        relay.join().unwrap();
    }
}

/// A peer that speaks the link and none of the relay's manners.
fn raw(app: &App, key: u8) -> Mux<'static, Sealed<'static, StreamChannel>> {
    let identity = Identity::from_secret(Method::Noise, &[key; 32]).unwrap();
    let proof = Proof::builder(identity)
        .responders(Trust::asked(|_, _, _| true))
        .build()
        .unwrap();
    let channel = App::knock(&app.service);
    let record = Method::Noise.record_length(4 * MAX_MESSAGE);
    let proven = prove_out(&proof, &channel, WAIT, record).unwrap();
    let sealed = Sealed::owning(channel, proven.session);
    Mux::start(sealed, Side::Dialed, Limits::default(), None)
}

/// One message of any shape on a stream of the logins' protocol, and the answer to it.
fn exchange(mux: &Mux<'_, Sealed<'static, StreamChannel>>, request: &impl guatiao::Walk) -> Answer {
    let stream = mux.open(LOGINS).unwrap();
    let mut bytes = zeroize::Zeroizing::new(Vec::with_capacity(4096));
    wire::encode_of(request, &mut bytes).unwrap();
    stream.send(&bytes).unwrap();
    stream.finish().unwrap();
    let answer = stream.receive(Some(WAIT)).unwrap().unwrap();
    wire::decode_as::<Answer>(&answer).unwrap()
}

#[test]
fn an_unknown_wire_op_is_refused_and_the_same_connection_goes_on() {
    #[derive(guatiao::ToValue)]
    #[map(tag = "op", rename_all = "snake_case")]
    enum FutureRequest {
        FutureSave { password: Secret<String> },
    }

    let app = App::new();
    app.pair(1);
    let mux = raw(&app, 1);
    let answer = exchange(
        &mux,
        &FutureRequest::FutureSave {
            password: Secret::new(PASSWORD.into()),
        },
    );
    assert_eq!(answer.outcome, Outcome::Failed);
    assert!(!format!("{answer:?}").contains(PASSWORD));
    assert!(app.service.asking().question().is_none());
    assert_eq!(exchange(&mux, &Request::Status {}).outcome, Outcome::Done);
}

#[test]
fn a_peer_with_no_manners_gets_an_error_and_never_a_value() {
    let app = App::new();
    app.pair(1);
    let mux = raw(&app, 1);
    for bad in [&b"not a value"[..], &[], &[0xff; 4096]] {
        let stream = mux.open(LOGINS).unwrap();
        if stream.send(bad).is_ok()
            && let Ok(Some(answer)) = stream.receive(Some(WAIT))
        {
            let answer: Answer = wire::decode_as(&answer).unwrap();
            assert_eq!(answer.outcome, Outcome::Failed);
        }
    }
    // A protocol it does not have.
    let stream = mux.open("guacara-vault/1").unwrap();
    assert!(!matches!(stream.receive(Some(WAIT)), Ok(Some(_))));
    assert!(matches!(stream.end(), Some(StreamEnd::Refused(_))));
    // A message over the limit is never answered as if it had been read.
    let stream = mux.open(LOGINS).unwrap();
    let _ = stream.send(&vec![0; MAX_MESSAGE + 1]);
    if let Ok(Some(answer)) = stream.receive(Some(WAIT)) {
        let answer: Answer = wire::decode_as(&answer).unwrap();
        assert_eq!(answer.outcome, Outcome::Failed);
    }
    assert_eq!(app.reads(), 0);
    // The service itself goes on.
    assert_eq!(app.browser(1).open(&app.id).outcome, Outcome::Done);
}

#[test]
fn a_stranger_may_open_nothing_but_the_pairing() {
    let app = App::new();
    let mux = raw(&app, 1);
    let stream = mux.open(LOGINS).unwrap();
    assert!(!matches!(stream.receive(Some(WAIT)), Ok(Some(_))));
    assert!(matches!(stream.end(), Some(StreamEnd::Refused(_))));
    // A request sent where a pairing belongs is no pairing.
    let stream = mux.open(PAIR).unwrap();
    stream
        .send(&wire::to_bytes_of(&Request::Status {}).unwrap())
        .unwrap();
    let answer: Answer = wire::decode_as(&stream.receive(Some(WAIT)).unwrap().unwrap()).unwrap();
    assert_eq!(answer.outcome, Outcome::Failed);
    assert!(app.service.asking().question().is_none());
}

#[test]
fn a_connection_that_proves_nothing_is_dropped() {
    let app = App::new();
    let (ours, theirs) = pipe(1 << 16);
    let service = app.service.clone();
    let serving = thread::spawn(move || service.serve(&proving(ours)).is_err());
    let channel = proving(theirs);
    channel.send(b"{\"id\":1}").unwrap();
    assert!(serving.join().unwrap());
    assert!(matches!(
        channel.receive(Some(WAIT)),
        Ok(None) | Err(Failure::PathLost)
    ));
}
