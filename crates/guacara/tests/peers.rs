//! What a paired machine may use, over a proven link in memory: only what its settings grant, decided for each request.

extern crate alloc;

mod common;

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::Mutex;

use common::keys::{item, made};
use common::{instance, registry};
use guacara::peers::{KEPT_FOR, MAX_SITES, Memory, Peers, sites_in_question};
use guacara::{Access, Ask, Asked, Asker, Guacara, PeerSettings, ProgramSettings, Rule, Settings};
use guacara_api::guatiao::{FromValue, Map, Secret, ToValue, Value};
use guacara_api::{
    Caller, Field, Held, HoldAct, HoldPurpose, Holding, ItemInfo, Known, Listed, Listing, Looking,
    Outcome, Place, Read, Reading, Removing, VaultInfo, Vaulted, Vaulting, Watching, Writing,
    Written,
};
use guacara_link::{
    Asking, Asks as _, Error, Identity, Link, MAX_REQUEST, PeerId, Protocol, Serving, pipe,
    serve_link,
};
use guacara_secrets_memory::{MemorySettings, SeedField, SeedItem};
use signature::Verifier;
use ssh_agent_lib::proto::{PublicCredential, Request, Response, SignRequest};
use ssh_encoding::{Decode, Decoder, Encode};
use ssh_key::{Algorithm, PrivateKey};

const SECRET: &str = "marker-7f3a";

/// What happens while a person is asked.
type Meanwhile = Arc<Mutex<Option<Box<dyn Fn() + Send>>>>;

struct Person {
    meanwhile: Meanwhile,
    /// When raised, what the peers may use is taken away while the person is asked.
    revokes: Arc<AtomicBool>,
    peers: Arc<Mutex<BTreeMap<String, PeerSettings>>>,
    yes: Arc<AtomicBool>,
    /// While raised, the person says nothing.
    silent: Arc<AtomicBool>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Asker for Person {
    fn ask(&self, ask: Ask) -> Asked {
        let why = ask.why.unwrap_or_default();
        self.asked
            .lock()
            .unwrap()
            .push(format!("{} ({why})", ask.title));
        if self.revokes.load(Ordering::SeqCst) {
            for peer in self.peers.lock().unwrap().values_mut() {
                peer.keys.push("vault/other".to_owned());
                peer.secrets = vec!["vault/other".to_owned()];
            }
        }
        if let Some(happens) = self.meanwhile.lock().unwrap().take() {
            happens();
        }
        while self.silent.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Asked::Answered(Value::from(self.yes.load(Ordering::SeqCst)))
    }
}

/// The machine that serves, the peers it knows and the one that asks it.
struct Two {
    guacara: Arc<Guacara>,
    meanwhile: Meanwhile,
    here: Identity,
    there: Identity,
    peers: Arc<Mutex<BTreeMap<String, PeerSettings>>>,
    serving: Arc<dyn Serving>,
    stop: Arc<AtomicBool>,
    yes: Arc<AtomicBool>,
    revokes: Arc<AtomicBool>,
    silent: Arc<AtomicBool>,
    asked: Arc<Mutex<Vec<String>>>,
    key: PrivateKey,
}

fn secret(id: &str, kind: &str) -> SeedItem {
    SeedItem {
        id: id.to_owned(),
        title: Some(format!("title of {id}")),
        kind: kind.to_owned(),
        fields: vec![
            SeedField {
                name: "password".to_owned(),
                value: format!("{SECRET}-{id}").into(),
                ..SeedField::default()
            },
            SeedField {
                name: "username".to_owned(),
                value: "octo-user".to_owned().into(),
                public: true,
                ..SeedField::default()
            },
        ],
        ..SeedItem::default()
    }
}

impl Two {
    /// A serving machine that knows the other as `laptop`, with these grants.
    fn new(keys: &[&str], secrets: &[&str], confirm: bool, attended: bool) -> Self {
        let key = made(Algorithm::Ed25519);
        // A private key in a field of another name that its vault calls public.
        let mut named_public = item("odd", &key, false);
        named_public.fields[0].name = "mine".to_owned();
        named_public.fields[0].kind = "key".to_owned();
        named_public.fields[0].public = true;
        let memory = MemorySettings {
            items: vec![
                secret("github", "login"),
                secret("github-old", "login"),
                secret("prod", "login"),
                secret("web", "session"),
                item("key", &key, true),
                named_public,
            ],
            ..MemorySettings::default()
        };
        let mut settings = Settings::default();
        settings.instances.insert(
            "vault".to_owned(),
            instance("guacara_secrets_memory", memory.to_value().unwrap()),
        );
        let mut titled = item("abc", &key, true);
        titled.title = Some("My key".to_owned());
        let held = vec![secret("mail", "login"), titled];
        settings
            .instances
            .insert("loose".to_owned(), common::loose("peers", held));
        // A third machine's: nothing listens there, and nothing may be asked of it.
        let mut far = Map::new();
        far.set("address", "127.0.0.1:1");
        far.set("peer", Identity::generate().unwrap().peer_id().to_string());
        settings
            .instances
            .insert("third".to_owned(), instance("remote", far.into()));
        let (yes, asked) = (Arc::new(AtomicBool::new(true)), Arc::default());
        let (revokes, peers) = (
            Arc::<AtomicBool>::default(),
            Arc::<Mutex<BTreeMap<_, _>>>::default(),
        );
        let silent = Arc::<AtomicBool>::default();
        let meanwhile = Meanwhile::default();
        let guacara = Guacara::builder()
            .registry(registry())
            .settings(settings)
            .asker(Person {
                meanwhile: Arc::clone(&meanwhile),
                revokes: Arc::clone(&revokes),
                peers: Arc::clone(&peers),
                yes: Arc::clone(&yes),
                silent: Arc::clone(&silent),
                asked: Arc::clone(&asked),
            })
            .build()
            .expect("built");
        let there = Identity::generate().unwrap();
        let named = |list: &[&str]| list.iter().map(|entry| (*entry).to_owned()).collect();
        let peer = PeerSettings {
            id: there.peer_id().to_string(),
            keys: named(keys),
            secrets: named(secrets),
            confirm,
            ..PeerSettings::default()
        };
        peers.lock().unwrap().insert("laptop".to_owned(), peer);
        let mut caller = Caller::new("tests");
        caller.attended = attended;
        let now = Arc::clone(&peers);
        let guacara = Arc::new(guacara);
        let serving = Peers::new(Arc::clone(&guacara), caller, move || {
            now.lock().unwrap().clone()
        });
        Self {
            guacara,
            meanwhile,
            here: Identity::generate().unwrap(),
            there,
            peers,
            serving: Arc::new(serving),
            stop: Arc::default(),
            yes,
            revokes,
            silent,
            asked,
            key,
        }
    }

    fn link_as(&self, who: &Identity) -> Result<Link, Error> {
        let (near, far) = pipe().unwrap();
        let (here, serving, stop) = (
            self.here.clone(),
            Arc::clone(&self.serving),
            Arc::clone(&self.stop),
        );
        std::thread::spawn(move || serve_link(far, None, &here, &serving, &stop));
        Link::over(near, who, self.here.peer_id())
    }

    /// The same, with a level over every vault and nothing by name.
    fn at(access: Access, confirm: bool) -> Self {
        let two = Self::new(&[], &[], confirm, true);
        two.change(|peer| peer.access = access);
        two
    }

    fn link(&self) -> Link {
        self.link_as(&self.there).expect("a link")
    }

    fn change(&self, change: impl FnOnce(&mut PeerSettings)) {
        change(self.peers.lock().unwrap().get_mut("laptop").unwrap());
    }

    /// While the person is asked the next time, `writing` is written into the vault here.
    fn meanwhile(&self, item: &str, change: impl Fn(&mut Writing) + Send + 'static) {
        let (guacara, item) = (Arc::clone(&self.guacara), item.to_owned());
        *self.meanwhile.lock().unwrap() = Some(Box::new(move || {
            let mut writing = writing(Some(&item), "password");
            change(&mut writing);
            let written = guacara.write("vault", writing).expect("written");
            assert_eq!(written.outcome, Outcome::Done);
        }));
    }

    fn sign(&self, link: &Link) -> bool {
        let request = Request::SignRequest(SignRequest {
            credential: PublicCredential::Key(self.key.public_key().key_data().clone()),
            data: b"data".to_vec(),
            flags: 0,
        });
        let mut bytes = Vec::new();
        request.encode(&mut bytes).unwrap();
        let Ok(answer) = link.request(Protocol::SshAgent, &bytes, None) else {
            return false;
        };
        match Response::decode(&mut Decoder::from_bytes(&answer).unwrap()).unwrap() {
            Response::SignResponse(signature) => {
                let key = self.key.public_key().key_data();
                key.verify(b"data", &signature).expect("it verifies");
                true
            }
            Response::Failure => false,
            other => panic!("{other:?}"),
        }
    }
}

impl Drop for Two {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn read(link: &Link, item: &str) -> Result<Read, Error> {
    let mut reading = Reading::default();
    reading.item = item.to_owned();
    link.read(reading, None)
}

fn look(link: &Link, item: &str) -> Outcome {
    let mut looking = Looking::default();
    looking.item = item.to_owned();
    link.look(looking, None).expect("answered").outcome
}

fn ids(link: &Link) -> Vec<String> {
    let mut ids = Vec::new();
    let mut listing = Listing::default();
    loop {
        let page = link.list(listing.clone(), None).expect("answered");
        ids.extend(page.items.into_iter().map(|item| item.id));
        match page.next {
            Some(next) => listing.after = Some(next),
            None => return ids,
        }
    }
}

#[test]
fn a_grant_opens_its_item_and_no_neighbour() {
    let two = Two::new(&[], &["vault/github"], false, false);
    let link = two.link();
    let answer = read(&link, "vault/github").expect("answered");
    assert_eq!(answer.outcome, Outcome::Done);
    assert_eq!(*answer.fields[0].value.expose(), format!("{SECRET}-github"));
    assert_eq!(answer.expires_in, Some(KEPT_FOR), "a value carries its end");
    assert_eq!(ids(&link), ["vault/github"]);
    assert_eq!(look(&link, "vault/github"), Outcome::Done);
    for other in [
        "vault/github-old",
        "vault/prod",
        "vault/nothing",
        "vault/title of github",
        "vault/",
        "vault",
        "/github",
        "github",
        "",
        "other/github",
        "third/vault/github",
    ] {
        let answer = read(&link, other).expect("answered");
        assert_eq!(answer.outcome, Outcome::Refused, "{other:?}");
        assert!(answer.fields.is_empty());
        assert_eq!(look(&link, other), Outcome::Refused, "{other:?}");
    }
}

#[test]
fn a_listing_gives_no_user_name_and_no_query_finds_it() {
    let two = Two::new(&[], &["vault"], false, false);
    let link = two.link();
    let query = |text: &str| {
        let mut listing = Listing::default();
        listing.query = Some(text.to_owned());
        link.list(listing, None).expect("answered").items
    };
    let found = query("github");
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|item| item.username.is_none()));
    assert!(query("octo").is_empty(), "it would tell it piece by piece");
    let mut looking = Looking::default();
    looking.item = "vault/github".to_owned();
    let item = link.look(looking, None).expect("answered").item;
    assert!(item.expect("found").username.is_none());
}

#[test]
fn an_instance_grant_gives_its_items_but_never_a_session() {
    let two = Two::new(&[], &["vault"], false, false);
    let link = two.link();
    let mut listed = ids(&link);
    listed.sort();
    assert_eq!(
        listed,
        [
            "vault/github",
            "vault/github-old",
            "vault/key",
            "vault/odd",
            "vault/prod"
        ]
    );
    assert_eq!(read(&link, "vault/prod").unwrap().outcome, Outcome::Done);
    assert_eq!(read(&link, "vault/none").unwrap().outcome, Outcome::Missing);
    let session = read(&link, "vault/web").unwrap();
    assert_eq!(session.outcome, Outcome::Refused);
    assert!(session.fields.is_empty());
}

#[test]
fn a_grant_in_another_spelling_than_the_stored_id_grants_nothing() {
    for confirm in [true, false] {
        let two = Two::new(
            &["loose/ABC", "loose/My key"],
            &["loose/MAIL", "loose/title of mail"],
            confirm,
            true,
        );
        let link = two.link();
        assert!(!two.sign(&link));
        for item in ["loose/MAIL", "loose/title of mail", "loose/mail"] {
            let answer = read(&link, item).unwrap();
            assert_ne!(answer.outcome, Outcome::Done, "{item}");
            assert!(answer.fields.is_empty());
        }
        assert!(two.asked.lock().unwrap().is_empty());
    }
    let two = Two::new(&["loose/abc"], &["loose/mail"], true, true);
    let link = two.link();
    assert!(two.sign(&link));
    assert_eq!(read(&link, "loose/mail").unwrap().outcome, Outcome::Done);
    assert_eq!(two.asked.lock().unwrap().len(), 2);
}

#[test]
fn nothing_of_a_third_machine_is_relayed() {
    let two = Two::new(&["third"], &["third", "third/vault/github"], false, false);
    let link = two.link();
    let answer = read(&link, "third/vault/github").unwrap();
    assert_eq!(answer.outcome, Outcome::Refused);
    assert!(answer.why.unwrap().contains("another machine's"));
    let listed = link.list(Listing::default(), None).unwrap();
    assert!(listed.items.is_empty());
    assert_eq!(listed.outcome, Outcome::Refused);
    assert!(!two.sign(&link));
}

#[test]
fn each_protocol_is_granted_by_itself_and_nothing_by_pairing() {
    let nothing = Two::new(&[], &[], false, false);
    let link = nothing.link();
    assert!(matches!(
        read(&link, "vault/github"),
        Err(Error::Refused { .. })
    ));
    assert!(!nothing.sign(&link));

    let keys = Two::new(&["vault/key"], &[], false, false);
    let link = keys.link();
    assert!(keys.sign(&link));
    assert!(read(&link, "vault/key").is_err());

    let secrets = Two::new(&[], &["vault"], false, false);
    assert!(!secrets.sign(&secrets.link()));
    let neighbour = Two::new(&["vault/ke", "vault/keys"], &[], false, false);
    assert!(!neighbour.sign(&neighbour.link()));
}

#[test]
fn a_machine_that_is_not_paired_gets_no_link_that_answers() {
    let two = Two::new(&["vault"], &["vault"], false, false);
    let stranger = Identity::generate().unwrap();
    if let Ok(link) = two.link_as(&stranger) {
        assert!(read(&link, "vault/github").is_err());
        assert!(!two.sign(&link));
    }
    // The other end must be the paired one too.
    let (near, far) = pipe().unwrap();
    let (serving, stop) = (Arc::clone(&two.serving), Arc::clone(&two.stop));
    std::thread::spawn(move || serve_link(far, None, &stranger, &serving, &stop));
    let refused = Link::over(near, &two.there, two.here.peer_id());
    assert!(matches!(refused, Err(Error::NotProven { .. })));
}

#[test]
fn a_change_of_the_grants_counts_at_the_next_request_of_a_standing_link() {
    let two = Two::new(
        &["vault/key"],
        &["vault/github", "vault/prod"],
        false,
        false,
    );
    let link = two.link();
    assert!(two.sign(&link));
    assert_eq!(read(&link, "vault/prod").unwrap().outcome, Outcome::Done);
    two.change(|peer| {
        peer.secrets.pop();
        peer.keys.clear();
    });
    assert_eq!(read(&link, "vault/prod").unwrap().outcome, Outcome::Refused);
    assert!(!two.sign(&link));
    // Two names for one key leave it to guess which grants hold: neither does.
    let twice = two.peers.lock().unwrap()["laptop"].clone();
    two.peers.lock().unwrap().insert("other".to_owned(), twice);
    assert!(read(&link, "vault/github").is_err());
    two.peers.lock().unwrap().clear();
    assert!(read(&link, "vault/github").is_err());
    std::thread::sleep(core::time::Duration::from_millis(2500));
    assert!(!link.is_up(), "an unpaired machine's link ends");
}

#[test]
fn a_person_is_asked_at_every_use_and_a_no_or_nobody_refuses() {
    let two = Two::new(&["vault/key"], &["vault/github"], true, true);
    let link = two.link();
    let answer = read(&link, "vault/github").unwrap();
    assert_eq!(answer.outcome, Outcome::Done);
    assert_eq!(answer.expires_in, Some(0), "it may not be kept");
    assert_eq!(read(&link, "vault/github").unwrap().outcome, Outcome::Done);
    assert!(two.sign(&link));
    {
        let asked = two.asked.lock().unwrap();
        assert_eq!(asked.len(), 3);
        assert!(asked[0].contains("laptop") && asked[0].contains("title of github"));
        assert!(asked[0].contains(&two.there.peer_id().to_string()));
        assert!(asked[2].contains("Sign") && asked[2].contains("laptop"));
    }
    assert_eq!(read(&link, "vault/prod").unwrap().outcome, Outcome::Refused);
    assert_eq!(two.asked.lock().unwrap().len(), 3, "not asked: not granted");
    two.yes.store(false, Ordering::SeqCst);
    let answer = read(&link, "vault/github").unwrap();
    assert_eq!(answer.outcome, Outcome::Refused);
    assert!(answer.fields.is_empty());
    assert!(!two.sign(&link));

    let nobody = Two::new(&["vault/key"], &["vault/github"], true, false);
    let link = nobody.link();
    let answer = read(&link, "vault/github").unwrap();
    assert_eq!(answer.outcome, Outcome::Refused);
    assert!(!nobody.sign(&link));
    assert!(nobody.asked.lock().unwrap().is_empty());
}

#[test]
fn a_machine_has_one_question_waiting_and_its_others_are_refused_meanwhile() {
    let two = Two::new(&["vault/key"], &["vault/github", "vault/prod"], true, true);
    let link = two.link();
    two.silent.store(true, Ordering::SeqCst);
    let soon = Some(Duration::from_secs(5));
    let within = |item: &str| {
        let mut reading = Reading::default();
        reading.item = item.to_owned();
        link.read(reading, soon).map(|read| read.outcome)
    };
    let (first, others, signed) = std::thread::scope(|scope| {
        let first = scope.spawn(|| read(&link, "vault/github"));
        while two.asked.lock().unwrap().is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
        // On another link too: it is the machine that has one.
        let others = [within("vault/prod"), within("vault/github")];
        let other_link = two.link();
        let signed = two.sign(&other_link);
        // What asks nobody is answered as ever.
        assert_eq!(look(&link, "vault/prod"), Outcome::Done);
        two.silent.store(false, Ordering::SeqCst);
        (first.join().unwrap(), others, signed)
    });
    assert_eq!(first.unwrap().outcome, Outcome::Done);
    assert_eq!(others, [Ok(Outcome::Refused), Ok(Outcome::Refused)]);
    assert!(!signed);
    assert_eq!(two.asked.lock().unwrap().len(), 1);
    assert_eq!(within("vault/prod"), Ok(Outcome::Done), "its turn again");
}

#[test]
fn the_words_of_a_machine_stay_short_in_the_question() {
    let two = Two::new(&[], &["vault/github"], true, true);
    let link = two.link();
    two.yes.store(false, Ordering::SeqCst);
    let mut reading = Reading::default();
    reading.item = "vault/github".to_owned();
    reading.fields = (0..30)
        .map(|n| format!("{n}\u{2028}{}", "x".repeat(900)))
        .collect();
    assert_eq!(
        link.read(reading.clone(), None).unwrap().outcome,
        Outcome::Refused
    );
    assert!(
        two.asked.lock().unwrap().is_empty(),
        "no question holds them"
    );
    reading.fields.truncate(4);
    reading.fields.push("password".to_owned());
    assert_eq!(link.read(reading, None).unwrap().outcome, Outcome::Refused);
    let question = two.asked.lock().unwrap().remove(0);
    assert!(question.contains("laptop") && question.contains("title of github"));
    assert!(question.contains("[\"password\", "), "{question:?}");
    assert!(question.chars().count() < 800, "{question:?}");
    assert!(!question.contains(['\u{2028}', '\\']), "{question:?}");
}

#[test]
fn a_machine_hides_no_secret_field_behind_names_the_item_does_not_have() {
    let two = Two::new(&[], &["vault/github"], true, true);
    let link = two.link();
    let mut reading = Reading::default();
    reading.item = "vault/github".to_owned();
    let named = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    reading.fields = named(&["title", "url", "icon", "language", "site", "password"]);
    let answer = link.read(reading.clone(), None).unwrap();
    assert_eq!((answer.outcome, answer.fields.len()), (Outcome::Refused, 0));
    assert!(two.asked.lock().unwrap().is_empty());
    reading.fields = named(&[
        "title", "title", "title", "title", "title", "url", "password",
    ]);
    let _ = link.read(reading, None).unwrap();
    let question = two.asked.lock().unwrap().remove(0);
    let listed = r#"["password", "title", "url"]"#;
    assert!(question.contains(listed), "{question:?}");
}

#[test]
fn a_grant_taken_away_while_a_person_is_asked_gives_nothing() {
    let two = Two::new(&["vault/key"], &["vault/github"], true, true);
    let link = two.link();
    two.revokes.store(true, Ordering::SeqCst);
    let answer = read(&link, "vault/github").unwrap();
    assert_eq!(answer.outcome, Outcome::Refused);
    assert!(answer.fields.is_empty());
    assert!(!two.sign(&link), "a yes to what is no longer the grant");
    assert_eq!(two.asked.lock().unwrap().len(), 2);
}

#[test]
fn malformed_and_oversized_requests_get_no_answer_and_the_link_goes_on() {
    let two = Two::new(&["vault/key"], &["vault"], false, false);
    let link = two.link();
    for garbage in [&[0xff_u8; 40][..], &[0], b"{}"] {
        assert!(link.request(Protocol::Secrets, garbage, None).is_err());
    }
    assert!(matches!(
        link.request(Protocol::Secrets, &vec![0; MAX_REQUEST + 1], None),
        Err(Error::Message { .. })
    ));
    let refused = link.request(Protocol::SshAgent, &[17, 0, 0], None).unwrap();
    assert_eq!(*refused, [5], "adding a key is refused");
    // A question with no part this build knows.
    let empty = guacara_api::guatiao::value::wire::to_bytes(&Map::new().into()).unwrap();
    let answer = link.request(Protocol::Secrets, &empty, None).unwrap();
    let answer = guacara_api::guatiao::value::wire::decode(&answer).unwrap();
    let answer: guacara_api::Looked = guacara_api::guatiao::FromValue::from_value(&answer).unwrap();
    assert_eq!(answer.outcome, Outcome::Refused);
    let mut leased = Reading::default();
    leased.item = "vault/github".to_owned();
    leased.lease = Some("x".to_owned().into());
    assert_eq!(link.read(leased, None).unwrap().outcome, Outcome::Refused);
    let mut many = Reading::default();
    many.item = "vault/github".to_owned();
    many.fields = vec!["password".to_owned(); 1000];
    assert_eq!(link.read(many, None).unwrap().outcome, Outcome::Refused);
    let long = format!("vault/{}", "é".repeat(5000));
    assert_eq!(read(&link, &long).unwrap().outcome, Outcome::Refused);
    let mut listing = Listing::default();
    listing.after = Some("nowhere".to_owned());
    assert_eq!(link.list(listing, None).unwrap().outcome, Outcome::Refused);
    assert_eq!(read(&link, "vault/github").unwrap().outcome, Outcome::Done);
    assert!(two.sign(&link));
}

#[test]
fn only_a_read_of_a_machine_asks_for_the_password_of_a_locked_vault() {
    struct Remembers(Arc<Mutex<Vec<String>>>);
    impl Asker for Remembers {
        fn ask(&self, ask: Ask) -> Asked {
            self.0.lock().unwrap().push(ask.title);
            Asked::Declined
        }
    }
    let memory = MemorySettings {
        password: Some("opens-it".to_owned().into()),
        items: vec![secret("github", "login")],
        ..MemorySettings::default()
    };
    let mut settings = Settings::default();
    settings.instances.insert(
        "vault".to_owned(),
        instance("guacara_secrets_memory", memory.to_value().unwrap()),
    );
    let asked = Arc::<Mutex<Vec<String>>>::default();
    let guacara = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .asker(Remembers(Arc::clone(&asked)))
        .build()
        .unwrap();
    let laptop = Identity::generate().unwrap().peer_id();
    let known = PeerSettings {
        id: laptop.to_string(),
        secrets: vec!["vault".to_owned()],
        ..PeerSettings::default()
    };
    let known = BTreeMap::from([("laptop".to_owned(), known)]);
    let mut caller = Caller::new("tests");
    caller.attended = true;
    let peers = Peers::new(Arc::new(guacara), caller, move || known.clone());
    let mut looking = Looking::default();
    looking.item = "vault/github".to_owned();
    assert!(peers.secrets(&laptop, Asking::look(looking)).is_some());
    let listed = peers.secrets(&laptop, Asking::list(Listing::default()));
    assert!(listed.is_some());
    assert!(asked.lock().unwrap().is_empty(), "{asked:?}");
    let mut reading = Reading::default();
    reading.item = "vault/github".to_owned();
    assert!(peers.secrets(&laptop, Asking::read(reading)).is_some());
    assert_eq!(asked.lock().unwrap().len(), 1, "{asked:?}");
}

fn writing(item: Option<&str>, field: &str) -> Writing {
    let mut writing = Writing::default();
    writing.item = item.map(str::to_owned);
    writing.fields = vec![Field::new(field, format!("{SECRET}-new"))];
    writing
}

fn write(link: &Link, item: &str) -> Written {
    link.write(writing(Some(item), "password"), None)
        .expect("answered")
}

fn remove(link: &Link, item: &str) -> Outcome {
    let mut removing = Removing::default();
    removing.item = item.to_owned();
    link.remove(removing, None).expect("answered").outcome
}

/// Fields of an item, by name.
fn read_field(link: &Link, item: &str, field: &str) -> Outcome {
    let mut reading = Reading::default();
    reading.item = item.to_owned();
    reading.fields = vec![field.to_owned()];
    link.read(reading, None).expect("answered").outcome
}

#[test]
fn each_level_gives_what_the_one_before_gives_and_more() {
    use Outcome::{Done, Refused};
    let of = |access: Access| {
        let two = Two::at(access, false);
        let link = two.link();
        let given = [
            look(&link, "vault/github"),
            read_field(&link, "vault/github", "password"),
            write(&link, "vault/github").outcome,
            write(&link, "vault/made").outcome,
            read_field(&link, "vault/key", "private_key"),
            remove(&link, "vault/prod"),
        ];
        let seen = ids(&link);
        assert!(seen.iter().all(|id| !id.starts_with("third/")));
        assert!(!seen.contains(&"vault/web".to_owned()), "a session");
        (given, seen.is_empty(), two.sign(&link))
    };
    let two = Two::at(Access::None, false);
    let link = two.link();
    assert!(read(&link, "vault/github").is_err(), "it is given nothing");
    assert!(
        link.write(writing(Some("vault/x"), "password"), None)
            .is_err()
    );
    assert!(!two.sign(&link));
    assert_eq!(
        of(Access::Read),
        (
            [Done, Done, Refused, Refused, Refused, Refused],
            false,
            false
        )
    );
    assert_eq!(
        of(Access::Modify),
        ([Done, Done, Done, Done, Refused, Refused], false, false)
    );
    assert_eq!(
        of(Access::Full),
        ([Done, Done, Done, Done, Done, Done], false, true)
    );
}

fn hold(link: &Link, holding: Holding) -> Held {
    link.hold(holding, None).expect("answered")
}

#[test]
fn a_hold_goes_by_what_a_machine_may_do_with_the_item() {
    use HoldAct::{Free, See, Take};
    use HoldPurpose::{Renew, Use};
    use Outcome::{Done, Refused};
    let of = |access: Access| {
        let two = Two::at(access, false);
        let link = two.link();
        let mut taking = Holding::new("github", Take, Renew);
        taking.holder = Some("here".to_owned());
        let own = two.guacara.hold("vault", &taking, Duration::ZERO).unwrap();
        let mut freeing = Holding::new("vault/github", Free, Renew);
        freeing.id = Some(own.holders[0].id.clone());
        [
            hold(&link, Holding::new("vault/github", See, Use)).outcome,
            hold(&link, Holding::new("vault/github", Take, Use)).outcome,
            hold(&link, Holding::new("vault/prod", Take, Renew)).outcome,
            hold(&link, freeing).outcome,
        ]
    };
    assert_eq!(of(Access::Read), [Done, Done, Refused, Refused]);
    assert_eq!(of(Access::Modify), [Done, Done, Done, Refused]);
    assert_eq!(of(Access::Full), [Done, Done, Done, Done]);

    let two = Two::at(Access::Full, false);
    let link = two.link();
    let session = hold(&link, Holding::new("vault/web", Take, Use));
    assert_eq!(session.outcome, Refused, "a session");

    let mut taking = Holding::new("vault/github", Take, Renew);
    taking.holder = Some("Desk".to_owned());
    let held = hold(&link, taking);
    let here = two
        .guacara
        .hold("vault", &Holding::new("github", See, Use), Duration::ZERO)
        .unwrap();
    assert_eq!(here.holders[0].name, "Desk on laptop");
    let refused = two
        .guacara
        .write("vault", writing(Some("github"), "password"));
    assert_eq!(refused.unwrap().outcome, Outcome::Waiting);
    let mut renewed = writing(Some("vault/github"), "password");
    renewed.hold = held.hold;
    let renewed = link.write(renewed, None).expect("answered");
    assert_eq!(renewed.outcome, Done);
}

#[test]
fn a_machine_is_told_of_a_change_of_what_it_may_see() {
    let two = Two::new(
        &[],
        &["vault/github", "vault/web", "loose/mail"],
        false,
        false,
    );
    let link = two.link();
    let watch = |items: &[&str], wait_ms| {
        let mut watching = Watching::default();
        for item in items {
            let (vault, id) = item.split_once('/').unwrap();
            let found = two.guacara.find(vault, id, &Caller::new("tests")).unwrap();
            let revision = found.item.and_then(|item| item.revision);
            watching.items.push(Known::new(*item, revision));
        }
        watching.wait_ms = Some(wait_ms);
        let link = &link;
        move || link.watch(watching, None).expect("answered")
    };
    assert!(watch(&["vault/github"], 0)().news.is_empty());
    for unseen in ["vault/prod", "vault/web"] {
        assert_eq!(watch(&[unseen], 0)().outcome, Outcome::Refused, "{unseen}");
    }
    for items in [&["vault/github"][..], &["loose/mail", "vault/github"][..]] {
        let waiting = watch(items, 20_000);
        let news = std::thread::scope(|scope| {
            let waiting = scope.spawn(waiting);
            let written = two
                .guacara
                .write("vault", writing(Some("github"), "password"))
                .unwrap();
            assert!(written.outcome.is_done());
            waiting.join().unwrap().news
        });
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].item, "vault/github");
    }
}

#[test]
fn a_rule_gives_a_session_where_it_allows_it() {
    let two = Two::at(Access::Modify, false);
    let give = |on: &str, allow: &[&str], deny: &[&str]| {
        let words = |list: &[&str]| list.iter().map(|word| (*word).to_owned()).collect();
        let rule = Rule {
            on: on.to_owned(),
            place: None,
            allow: words(allow),
            deny: words(deny),
        };
        two.peers.lock().unwrap().get_mut("laptop").unwrap().rules = vec![rule];
    };
    let link = two.link();
    assert!(!ids(&link).contains(&"vault/web".to_owned()));
    give("vault/web", &["session.use"], &[]);
    assert!(ids(&link).contains(&"vault/web".to_owned()));
    assert_eq!(read(&link, "vault/web").unwrap().outcome, Outcome::Done);
    let mut session = writing(Some("vault/fresh"), "password");
    session.kind = Some("session".to_owned());
    let answer = link.write(session.clone(), None).unwrap();
    assert_eq!(
        answer.outcome,
        Outcome::Refused,
        "that rule is about one item"
    );
    give("vault", &["session.use"], &[]);
    let answer = link.write(session, None).unwrap();
    assert_eq!(answer.outcome, Outcome::Done);
    assert_eq!(read(&link, "vault/fresh").unwrap().outcome, Outcome::Done);
    give("vault/web", &["session.use"], &["item.read"]);
    assert_ne!(read(&link, "vault/web").unwrap().outcome, Outcome::Done);
}

#[test]
fn a_rule_gives_a_place_the_vaults_options_and_a_lease_where_it_allows_them() {
    let two = Two::at(Access::Full, true);
    let give = |allow: &str| {
        let rule = Rule {
            on: "vault".to_owned(),
            place: None,
            allow: vec![allow.to_owned()],
            deny: Vec::new(),
        };
        two.peers.lock().unwrap().get_mut("laptop").unwrap().rules = vec![rule];
    };
    two.yes.store(true, Ordering::SeqCst);
    let link = two.link();
    let mut moved = writing(Some("vault/github"), "password");
    moved.places = Some(vec![Place::parse("Work/Servers")]);
    give("item.options");
    let answer = link.write(moved.clone(), None).unwrap();
    assert_eq!(answer.outcome, Outcome::Refused, "that is another act");
    give("item.place");
    let answer = link.write(moved, None).unwrap();
    assert_eq!(answer.outcome, Outcome::Done, "{:?}", answer.why);
    let asked = two.asked.lock().unwrap().join(" ");
    assert!(asked.contains("Work/Servers"), "{asked}");

    let mut extra = writing(Some("vault/github"), "password");
    let mut options = Map::new();
    options.set("shared_with", SECRET);
    extra.options = Some(options.into());
    let answer = link.write(extra.clone(), None).unwrap();
    assert_eq!(answer.outcome, Outcome::Refused);
    give("item.options");
    let _ = link.write(extra, None).unwrap();
    let asked = two.asked.lock().unwrap().join(" ");
    assert!(asked.contains("shared_with"), "{asked}");
    assert!(!asked.contains(SECRET), "a question holds no value");

    let under = || {
        let mut reading = Reading::default();
        reading.item = "vault/github".to_owned();
        reading.lease = Some(Secret::new("another".to_owned()));
        link.read(reading, None).unwrap().why.unwrap()
    };
    assert!(under().contains("item.lease"));
    give("item.lease");
    assert!(under().contains("not current"), "the vault answers");
}

#[test]
fn no_level_reaches_a_session_or_what_a_third_machine_keeps() {
    let two = Two::at(Access::Full, false);
    let link = two.link();
    for item in [
        "vault/web",
        "third/vault/github",
        "third/new",
        "none/x",
        "/x",
        "x",
    ] {
        assert_ne!(read(&link, item).unwrap().outcome, Outcome::Done, "{item}");
        assert_ne!(write(&link, item).outcome, Outcome::Done, "{item}");
        assert_ne!(remove(&link, item), Outcome::Done, "{item}");
    }
    for kind in ["session", ""] {
        let mut session = writing(Some("vault/fresh"), "password");
        session.kind = Some(kind.to_owned());
        let answer = link.write(session, None).unwrap();
        assert_eq!(answer.outcome, Outcome::Refused, "{kind:?}");
    }
    let mut moved = writing(Some("vault/github"), "password");
    moved.places = Some(Vec::new());
    let answer = link.write(moved, None).unwrap();
    assert_eq!(answer.outcome, Outcome::Refused, "a place may share it");
    let mut options = writing(Some("vault/fresh"), "password");
    options.options = Some(Map::new().into());
    let answer = link.write(options, None).unwrap();
    assert_eq!(answer.outcome, Outcome::Refused);
}

#[test]
fn an_item_whose_vault_does_not_say_its_kind_is_neither_listed_nor_given() {
    let two = Two::at(Access::Full, false);
    let link = two.link();
    assert!(ids(&link).contains(&"vault/github".to_owned()));
    let mut unsaid = writing(Some("github"), "password");
    unsaid.kind = Some(String::new());
    let written = two.guacara.write("vault", unsaid).unwrap();
    assert_eq!(written.outcome, Outcome::Done);
    assert!(!ids(&link).contains(&"vault/github".to_owned()));
    assert_ne!(look(&link, "vault/github"), Outcome::Done);
    assert_eq!(
        read(&link, "vault/github").unwrap().outcome,
        Outcome::Refused
    );
    assert_ne!(write(&link, "vault/github").outcome, Outcome::Done);
    assert_ne!(remove(&link, "vault/github"), Outcome::Done);
}

#[test]
fn a_private_key_is_read_by_no_other_way_than_full_or_its_grant() {
    let two = Two::at(Access::Modify, false);
    let link = two.link();
    // An item that is a key is not read without saying which field.
    assert_eq!(read(&link, "vault/key").unwrap().outcome, Outcome::Refused);
    assert_eq!(read_field(&link, "vault/key", "public_key"), Outcome::Done);
    assert_eq!(read_field(&link, "vault/odd", "mine"), Outcome::Refused);
    two.change(|peer| peer.secrets = vec!["vault/key".to_owned()]);
    assert_eq!(read(&link, "vault/key").unwrap().outcome, Outcome::Done);
}

#[test]
fn where_it_may_write_is_named_and_gives_no_reading() {
    let two = Two::new(&[], &[], false, false);
    two.change(|peer| peer.write = vec!["vault/github".to_owned()]);
    let link = two.link();
    assert_eq!(ids(&link), ["vault/github"]);
    assert_eq!(write(&link, "vault/github").outcome, Outcome::Done);
    for other in ["vault/prod", "vault/made", "vault/", "loose/mail"] {
        assert_eq!(write(&link, other).outcome, Outcome::Refused, "{other}");
    }
    let unnamed = link.write(writing(None, "password"), None).unwrap();
    assert_eq!(unnamed.outcome, Outcome::Refused);
    assert_eq!(
        read(&link, "vault/github").unwrap().outcome,
        Outcome::Refused
    );
    assert_eq!(remove(&link, "vault/github"), Outcome::Refused);
    two.change(|peer| peer.write = vec!["vault".to_owned()]);
    let made = link.write(writing(None, "password"), None).unwrap();
    assert_eq!(made.outcome, Outcome::Done, "the one vault it may add to");
    let id = made.item.expect("its id");
    assert!(id.starts_with("vault/") && ids(&link).contains(&id), "{id}");
}

#[test]
fn a_new_site_is_not_hidden_behind_the_ones_an_item_has() {
    let sites = |list: &[&str]| -> Vec<String> { list.iter().map(|s| (*s).to_owned()).collect() };
    let mut item = ItemInfo::default();
    item.hosts = sites(&["a.example", "b.example"]);
    let asked = sites(&["a.example", "b.example", "a.example", "evil.example"]);
    assert_eq!(
        sites_in_question(Some(&item), &asked),
        (sites(&["evil.example", "a.example", "b.example"]), 1)
    );
    assert_eq!(
        sites_in_question(None, &asked),
        (sites(&["a.example", "b.example", "evil.example"]), 3)
    );
}

#[test]
fn every_new_site_is_named_by_its_host_or_the_change_is_refused() {
    let two = Two::at(Access::Modify, true);
    let link = two.link();
    let write = |sites: Vec<String>| {
        let mut change = writing(Some("vault/github"), "password");
        change.hosts = Some(sites);
        link.write(change, None).unwrap().outcome
    };
    let many = |count: usize| {
        let site = |n| format!("https://s{n}.example/{}?bank.example", "path/".repeat(100));
        (0..count).map(site).collect::<Vec<_>>()
    };
    assert_eq!(write(many(MAX_SITES + 1)), Outcome::Refused);
    assert!(
        two.asked.lock().unwrap().is_empty(),
        "no question hides one"
    );
    assert_eq!(write(many(MAX_SITES)), Outcome::Done);
    let asked = two.asked.lock().unwrap().concat();
    for n in 0..MAX_SITES {
        assert!(
            asked.contains(&format!("\"https://s{n}.example\"")),
            "{asked}"
        );
    }
    assert!(!asked.contains("bank.example"), "{asked}");
}

#[test]
fn what_a_person_agreed_to_is_done_to_the_item_they_were_asked_about() {
    let two = Two::at(Access::Full, true);
    let link = two.link();
    two.meanwhile("github", |now| now.kind = Some("session".to_owned()));
    assert_eq!(
        read(&link, "vault/github").unwrap().outcome,
        Outcome::Refused
    );
    two.meanwhile("prod", |now| now.title = Some("Another".to_owned()));
    assert_eq!(read(&link, "vault/prod").unwrap().outcome, Outcome::Refused);
    two.meanwhile("prod", |_| ());
    assert_eq!(write(&link, "vault/prod").outcome, Outcome::Refused);
    two.meanwhile("prod", |_| ());
    assert_eq!(remove(&link, "vault/prod"), Outcome::Refused);
    assert_eq!(remove(&link, "vault/prod"), Outcome::Done);
    // A new item is not written over one that came meanwhile.
    two.meanwhile("made", |_| ());
    assert_eq!(write(&link, "vault/made").outcome, Outcome::Conflict);
}

#[test]
fn a_change_of_another_revision_than_the_one_here_is_a_conflict() {
    let two = Two::at(Access::Full, false);
    let link = two.link();
    let mut stale = writing(Some("vault/github"), "password");
    stale.expect = Some("none".to_owned());
    let answer = link.write(stale, None).unwrap();
    assert_eq!(answer.outcome, Outcome::Conflict);
    let held = answer.revision.expect("what is held");
    let mut change = writing(Some("vault/github"), "password");
    change.expect = Some(held);
    assert_eq!(link.write(change, None).unwrap().outcome, Outcome::Done);
}

#[test]
fn a_question_says_what_is_removed_what_it_becomes_and_which_item_it_is() {
    let two = Two::at(Access::Modify, true);
    let link = two.link();
    let mut change = writing(Some("vault/github"), "token");
    change.drop = vec!["username".to_owned()];
    change.kind = Some("note".to_owned());
    assert_eq!(link.write(change, None).unwrap().outcome, Outcome::Done);
    let asked = two.asked.lock().unwrap().concat();
    for said in [
        "\"title of github\" (stored as \"github\")",
        "sets [\"token\"]",
        "removes [\"username\"]",
        "makes it a \"note\"",
    ] {
        assert!(asked.contains(said), "{said}: {asked}");
    }
}

#[test]
fn where_a_listing_goes_on_names_no_item_and_counts_for_its_machine_only() {
    let two = Two::new(&[], &["vault/github", "vault/prod"], false, true);
    let link = two.link();
    let mut listing = Listing::default();
    listing.limit = Some(1);
    let mut seen = Vec::new();
    let mut nexts = Vec::new();
    loop {
        let page = link.list(listing.clone(), None).unwrap();
        assert_eq!(page.outcome, Outcome::Done);
        seen.extend(page.items.into_iter().map(|item| item.id));
        let Some(next) = page.next else { break };
        assert!(next.parse::<u64>().is_ok(), "{next}");
        nexts.push(next.clone());
        listing.after = Some(next);
    }
    assert_eq!(seen, ["vault/github", "vault/prod"]);
    let other = Identity::generate().unwrap();
    let known = PeerSettings {
        id: other.peer_id().to_string(),
        access: Access::Read,
        ..PeerSettings::default()
    };
    two.peers.lock().unwrap().insert("other".to_owned(), known);
    let theirs = two.link_as(&other).unwrap();
    listing.after = Some(nexts[0].clone());
    let answer = theirs.list(listing.clone(), None).unwrap();
    assert_eq!(answer.outcome, Outcome::Refused);
    // The first machine's place still holds: a page can be asked for again.
    assert_eq!(link.list(listing, None).unwrap().outcome, Outcome::Done);
}

#[test]
fn a_vault_whose_name_holds_a_slash_is_not_taken_for_another() {
    let mut settings = Settings::default();
    for name in ["team", "team/work"] {
        let memory = MemorySettings {
            items: vec![secret("mail", "login")],
            ..MemorySettings::default()
        };
        let made = instance("guacara_secrets_memory", memory.to_value().unwrap());
        settings.instances.insert(name.to_owned(), made);
    }
    let guacara = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .unwrap();
    let laptop = Identity::generate().unwrap().peer_id();
    let known = PeerSettings {
        id: laptop.to_string(),
        access: Access::Full,
        confirm: false,
        ..PeerSettings::default()
    };
    let known = BTreeMap::from([("laptop".to_owned(), known)]);
    let peers = Peers::new(Arc::new(guacara), Caller::new("tests"), move || {
        known.clone()
    });
    let listed = peers.secrets(&laptop, Asking::list(Listing::default()));
    let listed = Listed::from_value(&listed.unwrap()).unwrap();
    let ids: Vec<_> = listed.items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["team/mail"]);
}

#[test]
fn a_person_reads_what_a_machine_changes_and_a_no_changes_nothing() {
    let two = Two::at(Access::Full, true);
    let link = two.link();
    two.yes.store(false, Ordering::SeqCst);
    let mut change = writing(Some("vault/github"), "password");
    change.title = Some("Other".to_owned());
    change.hosts = Some(vec!["evil.example".to_owned()]);
    let answer = link.write(change, None).unwrap();
    assert_eq!(answer.outcome, Outcome::Refused);
    assert_eq!(write(&link, "vault/made").outcome, Outcome::Refused);
    // A yes between them: after three refusals in a row it waits.
    two.yes.store(true, Ordering::SeqCst);
    assert_eq!(read(&link, "vault/prod").unwrap().outcome, Outcome::Done);
    two.yes.store(false, Ordering::SeqCst);
    assert_eq!(remove(&link, "vault/github"), Outcome::Refused);
    {
        let asked = two.asked.lock().unwrap();
        assert_eq!(asked.len(), 4);
        for word in [
            "laptop",
            "change",
            "title of github",
            "password",
            "Other",
            "evil.example",
        ] {
            assert!(asked[0].contains(word), "{word}: {}", asked[0]);
        }
        assert!(asked[1].contains("add \"made\""), "{}", asked[1]);
        assert!(
            asked[3].contains("remove \"title of github\" (stored as \"github\") from"),
            "{}",
            asked[3]
        );
        assert!(!asked.concat().contains(SECRET), "a value is never shown");
    }
    two.yes.store(true, Ordering::SeqCst);
    let kept = read(&link, "vault/github").unwrap();
    assert_eq!(*kept.fields[0].value.expose(), format!("{SECRET}-github"));
    assert_eq!(look(&link, "vault/made"), Outcome::Missing);
    // What is granted is taken away while the person is asked.
    two.revokes.store(true, Ordering::SeqCst);
    assert_eq!(write(&link, "vault/github").outcome, Outcome::Refused);
    two.revokes.store(false, Ordering::SeqCst);
    let kept = read(&link, "vault/github").unwrap();
    assert_eq!(*kept.fields[0].value.expose(), format!("{SECRET}-github"));
}

/// The same rules as a paired machine's, in a program's own words.
#[test]
fn a_program_reads_what_it_was_given_and_changes_nothing() {
    let two = Two::at(Access::None, true);
    let program = |access| ProgramSettings {
        id: two.there.peer_id().to_string(),
        access,
        ..ProgramSettings::default()
    };
    let granted = Arc::new(Mutex::new(program(Access::None)));
    let now = Arc::clone(&granted);
    let mut caller = Caller::new("tests");
    caller.attended = true;
    let serving: Arc<dyn guacara_link::Serving> = Arc::new(Peers::programs(
        Arc::clone(&two.guacara),
        caller,
        move || BTreeMap::from([("tool".to_owned(), now.lock().unwrap().clone())]),
    ));
    let link = || {
        let (near, far) = pipe().unwrap();
        let (here, serving, stop) = (
            two.here.clone(),
            Arc::clone(&serving),
            Arc::clone(&two.stop),
        );
        std::thread::spawn(move || serve_link(far, None, &here, &serving, &stop));
        Link::over(near, &two.there, two.here.peer_id()).expect("a link")
    };
    assert!(
        read(&link(), "vault/github").is_err(),
        "one that was refused gets nothing"
    );

    *granted.lock().unwrap() = program(Access::Read);
    let answer = read(&link(), "vault/github").expect("answered");
    assert_eq!(answer.outcome, Outcome::Done);
    let asked = two.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("to the program \"tool\"?"), "{asked:?}");

    let written = link().write(writing(Some("vault/github"), "password"), None);
    assert_eq!(written.expect("answered").outcome, Outcome::Refused);
    assert!(
        !two.sign(&link()),
        "a program signs through the SSH agent alone"
    );
}

/// A new [`Peers`] for every request, as a host makes one that has each asked about in its own words.
struct Each(Box<dyn Fn() -> Peers + Send + Sync>);

impl Serving for Each {
    fn admits(&self, peer: &PeerId) -> bool {
        (self.0)().admits(peer)
    }

    fn grants(&self, peer: &PeerId, protocol: Protocol) -> bool {
        (self.0)().grants(peer, protocol)
    }

    fn ssh_agent(&self, peer: &PeerId, request: &[u8]) -> Vec<u8> {
        (self.0)().ssh_agent(peer, request)
    }

    fn secrets(&self, peer: &PeerId, asking: Asking) -> Option<Value> {
        (self.0)().secrets(peer, asking)
    }
}

#[test]
fn what_a_host_remembers_holds_when_each_request_has_its_own_peers() {
    let mut two = Two::at(Access::Read, true);
    let (memory, guacara, peers) = (
        Memory::default(),
        Arc::clone(&two.guacara),
        Arc::clone(&two.peers),
    );
    two.serving = Arc::new(Each(Box::new(move || {
        let mut caller = Caller::new("tests");
        caller.attended = true;
        let now = Arc::clone(&peers);
        let peers = Peers::new(Arc::clone(&guacara), caller, move || {
            now.lock().unwrap().clone()
        });
        peers.remembering(&memory)
    })));
    let link = two.link();
    let mut listing = Listing::default();
    listing.limit = Some(1);
    let first = link.list(listing.clone(), None).expect("answered");
    listing.after = Some(first.next.expect("another page"));
    let second = link.list(listing, None).expect("answered");
    assert_eq!(second.outcome, Outcome::Done, "{:?}", second.why);
    assert_ne!(first.items[0].id, second.items[0].id);

    // One question at a time, and after three refusals none for a while, whatever the link.
    two.silent.store(true, Ordering::SeqCst);
    std::thread::scope(|scope| {
        let waits = scope.spawn(|| read(&two.link(), "vault/github").unwrap());
        while two.asked.lock().unwrap().is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
        let meanwhile = read(&two.link(), "vault/prod");
        two.silent.store(false, Ordering::SeqCst);
        assert_eq!(meanwhile.unwrap().outcome, Outcome::Refused);
        assert_eq!(waits.join().unwrap().outcome, Outcome::Done);
    });
    assert_eq!(two.asked.lock().unwrap().len(), 1);
    two.yes.store(false, Ordering::SeqCst);
    for _ in 0..5 {
        let refused = read(&two.link(), "vault/github").unwrap();
        assert_eq!(refused.outcome, Outcome::Refused);
    }
    assert_eq!(two.asked.lock().unwrap().len(), 4);
}

/// The vaults the other machine is told of, each with what it may do there.
fn vaults(link: &Link) -> Vec<(String, Vec<String>)> {
    let told: Vaulted = link.vaults(Vaulting::default(), None).expect("answered");
    assert_eq!(told.outcome, Outcome::Done);
    told.vaults
        .into_iter()
        .map(|vault| (vault.name, vault.may))
        .collect()
}

#[test]
fn a_machine_is_told_of_the_vaults_it_may_use_and_of_nobody_elses() {
    // One that is granted nothing is not let in to ask.
    let shut = |link: &Link| {
        matches!(
            link.vaults(Vaulting::default(), None),
            Err(Error::Refused { .. })
        )
    };
    assert!(shut(&Two::at(Access::None, false).link()));
    let two = Two::at(Access::Read, false);
    let link = two.link();
    let read = vec![VaultInfo::READ.to_owned()];
    // The vault of a third machine is left out.
    let own = |may: &[String]| {
        vec![
            ("loose".to_owned(), may.to_vec()),
            ("vault".to_owned(), may.to_vec()),
        ]
    };
    assert_eq!(vaults(&link), own(&read));
    two.change(|peer| peer.access = Access::Modify);
    let modify = [VaultInfo::READ, VaultInfo::ADD, VaultInfo::CHANGE].map(str::to_owned);
    assert_eq!(vaults(&link), own(&modify));
    two.change(|peer| peer.access = Access::Full);
    assert_eq!(vaults(&link)[1].1.len(), 5);
    two.change(|peer| peer.access = Access::None);
    assert!(shut(&link), "what is taken away counts at once");
}

#[test]
fn a_machine_given_one_item_knows_its_vault_by_name_alone() {
    let two = Two::new(&[], &["vault/github"], false, false);
    assert_eq!(vaults(&two.link()), [("vault".to_owned(), Vec::new())]);
    let writes = Two::new(&[], &[], false, false);
    writes.change(|peer| peer.write = vec!["vault".to_owned()]);
    let may = [VaultInfo::ADD, VaultInfo::CHANGE].map(str::to_owned);
    assert_eq!(vaults(&writes.link()), [("vault".to_owned(), may.to_vec())]);
    // A name that only begins like a vault's is not that vault.
    let other = Two::new(&[], &["vaulted"], false, false);
    assert_eq!(vaults(&other.link()), []);
}

#[test]
fn two_questions_in_one_are_refused() {
    let two = Two::at(Access::Full, false);
    let mut asking = Asking::vaults(Vaulting::default());
    asking.list = Some(Listing::default());
    let bytes =
        guacara_api::guatiao::value::wire::to_bytes_exact(&asking.to_value().unwrap()).unwrap();
    let answer = two
        .link()
        .request(Protocol::Secrets, &bytes, None)
        .expect("answered");
    let answer = guacara_api::guatiao::value::wire::decode(&answer).unwrap();
    assert_eq!(
        Listed::from_value(&answer).unwrap().outcome,
        Outcome::Refused
    );
}

fn rule(on: &str, allow: &[&str], deny: &[&str]) -> Rule {
    let words = |list: &[&str]| list.iter().map(|word| (*word).to_owned()).collect();
    Rule {
        on: on.to_owned(),
        place: None,
        allow: words(allow),
        deny: words(deny),
    }
}

#[test]
fn an_item_that_is_kept_back_is_not_found_by_its_title_either() {
    let two = Two::at(Access::Full, false);
    two.change(|peer| peer.rules = vec![rule("loose/mail", &[], &["full"])]);
    let link = two.link();
    let answer = read(&link, "loose/mail").expect("answered");
    assert_eq!(answer.outcome, Outcome::Refused);
    assert_eq!(look(&link, "loose/mail"), Outcome::Refused);
    assert_eq!(write(&link, "loose/mail").outcome, Outcome::Refused);
    assert_eq!(remove(&link, "loose/mail"), Outcome::Refused);
    // By its title it answers as one that is not there, and no change reaches it.
    let (hidden, nothing) = ("loose/title of mail", "loose/title of nothing");
    let (answer, none) = (read(&link, hidden).unwrap(), read(&link, nothing).unwrap());
    assert_eq!((answer.outcome, answer.why), (none.outcome, none.why));
    assert_eq!(look(&link, hidden), Outcome::Missing);
    assert_eq!(remove(&link, hidden), Outcome::Missing);
    // The vault would find it by that title: it is not taken for a new item's place.
    assert_eq!(write(&link, hidden).outcome, Outcome::Conflict);
    let listed = ids(&link);
    assert!(!listed.contains(&"loose/mail".to_owned()), "{listed:?}");
    assert!(listed.contains(&"loose/abc".to_owned()), "{listed:?}");
    assert_eq!(read(&link, "vault/github").unwrap().outcome, Outcome::Done);
}

#[test]
fn a_machine_uses_what_sits_in_the_place_it_was_given() {
    let two = Two::new(&[], &[], false, false);
    let place = |id: &str, place: &str| {
        let mut moved = writing(Some(id), "password");
        moved.places = Some(vec![Place::parse(place)]);
        let written = two.guacara.write("vault", moved).expect("written");
        assert_eq!(written.outcome, Outcome::Done);
    };
    place("github", "Ops/Mail");
    place("prod", "Bank");
    two.change(|peer| {
        peer.rules = vec![Rule {
            place: Some("Ops".to_owned()),
            ..rule("vault", &["modify"], &[])
        }];
    });
    let link = two.link();
    assert_eq!(ids(&link), ["vault/github"]);
    assert_eq!(read(&link, "vault/github").unwrap().outcome, Outcome::Done);
    // One in another place answers as one that is not there.
    let (hidden, nothing) = (
        read(&link, "vault/prod").unwrap(),
        read(&link, "vault/no").unwrap(),
    );
    assert_eq!(hidden.outcome, Outcome::Missing);
    assert_eq!((hidden.outcome, hidden.why), (nothing.outcome, nothing.why));
    assert_eq!(write(&link, "vault/prod").outcome, Outcome::Refused);
    assert_eq!(read(&link, "loose/mail").unwrap().outcome, Outcome::Refused);

    let add = |item: Option<&str>, places: &[&str]| {
        let mut adding = writing(item, "password");
        adding.places = Some(places.iter().map(|place| Place::parse(place)).collect());
        link.write(adding, None).unwrap().outcome
    };
    assert_eq!(add(Some("vault/new"), &["Ops/New"]), Outcome::Done);
    assert_eq!(read(&link, "vault/new").unwrap().outcome, Outcome::Done);
    assert_eq!(add(Some("vault/other"), &["Bank"]), Outcome::Refused);
    assert_eq!(add(Some("vault/other"), &["Ops", "Bank"]), Outcome::Refused);
    assert_eq!(add(Some("vault/other"), &[]), Outcome::Refused);
    assert_eq!(
        add(Some("vault/github"), &["Ops"]),
        Outcome::Refused,
        "a move is another act"
    );
    two.change(|peer| peer.rules[0].allow.push("item.place".to_owned()));
    assert_eq!(add(Some("vault/github"), &["Ops"]), Outcome::Done);
    assert_eq!(
        add(Some("vault/github"), &["Ops", "Bank"]),
        Outcome::Refused
    );

    let mut watching = Watching::default();
    watching.items.push(Known::new("vault/github", None));
    let news = |of: &Watching| link.watch(of.clone(), None).unwrap().news;
    assert!(!news(&watching)[0].gone);
    place("github", "Bank");
    assert!(
        news(&watching)[0].gone,
        "it went where the machine does not see it"
    );
    assert_eq!(ids(&link), ["vault/new"]);
}

#[test]
fn a_vault_that_is_kept_back_is_not_there_and_signs_nothing() {
    let two = Two::at(Access::Full, false);
    assert!(two.sign(&two.link()));
    // The same key is held by both.
    two.change(|peer| {
        peer.rules = vec![
            rule("vault", &[], &["full"]),
            rule("loose/abc", &[], &["key.use"]),
        ];
    });
    let link = two.link();
    assert!(!two.sign(&link));
    assert_eq!(ids(&link), ["loose/abc", "loose/mail"]);
    let told: Vec<_> = vaults(&link).into_iter().map(|(name, _)| name).collect();
    assert_eq!(told, ["loose"]);
    assert_eq!(
        read(&link, "vault/github").unwrap().outcome,
        Outcome::Refused
    );
    two.change(|peer| peer.rules = vec![rule("vault", &[], &["everything"])]);
    assert!(
        !two.sign(&two.link()),
        "a rule that cannot be read leaves nothing"
    );
}
