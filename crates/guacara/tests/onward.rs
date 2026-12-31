//! A machine that passes on what another shares with it: only where its settings say so, by both machines' grants, and
//! with who asked first told.
#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread::JoinHandle;

use common::instance;
use common::keys::{item, made};
use guacara::peers::Peers;
use guacara::{Access, Ask, Asked, Asker, Guacara, PeerSettings, Rule, Settings};
use guacara_api::guatiao::{FromValue, Map, ToValue, Value, value::wire};
use guacara_api::{
    Caller, Field, Listing, LockState, Looked, Looking, Outcome, Reading, Removing, VaultInfo,
    Vaulting, Writing,
};
use guacara_link::{
    Asking, Asks as _, Error, Identity, Link, Listener, Listening, Protocol, Serving, pipe, serve,
    serve_link,
};
use guacara_secrets_memory::{MemorySettings, SeedField, SeedItem};
use signature::Verifier;
use ssh_agent_lib::proto::{Request, Response, SignRequest};
use ssh_encoding::{Decode, Decoder, Encode};
use ssh_key::Algorithm;

mod remote {
    guacara_api::guatiao::local_providers!(
        id = "guacara-test-remote",
        version = "0",
        providers = [guacara_secrets_remote::Remote]
    );
}

fn registry() -> guacara_api::guatiao::library::Registry {
    let mut registry = common::registry();
    registry
        .register_local("remote", remote::library)
        .expect("the remote provider registers");
    registry
}

type Granted = Arc<Mutex<PeerSettings>>;

/// Says yes, and keeps what it was asked.
struct Yes(Arc<Mutex<Vec<String>>>);

impl Asker for Yes {
    fn ask(&self, ask: Ask) -> Asked {
        self.0.lock().unwrap().push(ask.title);
        Asked::Answered(Value::from(true))
    }
}

fn vault(ids: &[&str]) -> guacara::InstanceSettings {
    let mut held = MemorySettings::default();
    held.items = ids
        .iter()
        .map(|id| SeedItem {
            id: (*id).to_owned(),
            title: Some(format!("title of {id}")),
            kind: "login".to_owned(),
            fields: vec![SeedField {
                name: "password".to_owned(),
                value: format!("secret of {id}").into(),
                ..SeedField::default()
            }],
            ..SeedItem::default()
        })
        .collect();
    instance("guacara_secrets_memory", held.to_value().expect("a value"))
}

fn grant(peer: &Identity, access: Access) -> Granted {
    Arc::new(Mutex::new(PeerSettings {
        id: peer.peer_id().to_string(),
        access,
        confirm: false,
        ..PeerSettings::default()
    }))
}

fn serving(guacara: Guacara, granted: &Granted) -> Arc<dyn Serving> {
    Arc::new(peers(guacara, granted))
}

fn peers(guacara: Guacara, granted: &Granted) -> Peers {
    let mut caller = Caller::new("tests");
    caller.attended = true;
    let now = Arc::clone(granted);
    Peers::new(Arc::new(guacara), caller, move || {
        BTreeMap::from([("peer".to_owned(), now.lock().unwrap().clone())])
    })
}

/// `laptop` is let in by `desk`, whose instance `far` is what `server` lets it use of its vaults `lab` and `safe`.
struct Three {
    laptop: Identity,
    desk: Identity,
    /// What `desk` gives `laptop`.
    here: Granted,
    /// What `server` gives `desk`.
    there: Granted,
    asked: Arc<Mutex<Vec<String>>>,
    passed: Arc<dyn Serving>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    folder: PathBuf,
}

impl Three {
    fn new(name: &str, passes_on: bool) -> Self {
        Self::with(name, passes_on, false, None)
    }

    fn with(name: &str, passes_on: bool, keys: bool, most: Option<usize>) -> Self {
        let folder = std::env::temp_dir().join(format!("go-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let identity = folder.join("desk.pem");
        let desk = Identity::open_or_create(&identity).expect("an identity");
        let [laptop, server] = [(); 2].map(|()| Identity::generate().expect("an identity"));

        let mut settings = Settings::default();
        settings
            .instances
            .insert("lab".to_owned(), vault(&["mail", "wifi"]));
        settings
            .instances
            .insert("safe".to_owned(), vault(&["bank"]));
        let mut held = MemorySettings::default();
        held.items = vec![item("key", &made(Algorithm::Ed25519), true)];
        let held = held.to_value().expect("a value");
        if keys {
            settings
                .instances
                .insert("keys".to_owned(), instance("guacara_secrets_memory", held));
        }
        let asked = Arc::<Mutex<Vec<String>>>::default();
        let far = Guacara::builder()
            .registry(registry())
            .settings(settings)
            .asker(Yes(Arc::clone(&asked)))
            .build()
            .expect("the library");
        let there = grant(&desk, Access::Modify);
        let answers = serving(far, &there);
        let listener = Listener::bind("127.0.0.1:0", &Listening::default()).expect("it listens");
        let address = listener.at();
        let stop = Arc::<AtomicBool>::default();
        let (raised, own) = (Arc::clone(&stop), server.clone());
        let thread = std::thread::spawn(move || serve(&listener, &own, &answers, &raised));

        let mut remote = Map::new();
        remote.set("address", format!("tcp://{address}"));
        remote.set("peer", server.peer_id().to_string());
        remote.set("identity", identity.display().to_string());
        let mut settings = Settings::default();
        let mut passed = instance("remote", remote.into());
        passed.passes_on = passes_on;
        passed.passes_on_keys = keys;
        settings.instances.insert("far".to_owned(), passed);
        settings
            .instances
            .insert("own".to_owned(), vault(&["note"]));
        let near = Guacara::builder()
            .registry(registry())
            .settings(settings)
            .build()
            .expect("the library");
        let here = grant(&laptop, Access::Modify);
        Self {
            passed: Arc::new(
                peers(near, &here).through_at_most(most.unwrap_or(guacara_link::MOST_THROUGH)),
            ),
            laptop,
            desk,
            here,
            there,
            asked,
            stop,
            thread: Some(thread),
            folder,
        }
    }

    fn link(&self) -> Link {
        let (near, far) = pipe().expect("a pipe");
        let (desk, passed, stop) = (
            self.desk.clone(),
            Arc::clone(&self.passed),
            Arc::clone(&self.stop),
        );
        std::thread::spawn(move || serve_link(far, None, &desk, &passed, &stop));
        Link::over(near, &self.laptop, self.desk.peer_id()).expect("a link")
    }
}

impl Drop for Three {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn read(link: &Link, item: &str) -> (Outcome, String) {
    let mut reading = Reading::default();
    reading.item = item.to_owned();
    let read = link.read(reading, None).expect("an answer");
    let value = read.fields.first();
    let value = value.map(|field| field.value.expose().to_string());
    (read.outcome, value.unwrap_or_default())
}

fn listed(link: &Link) -> Vec<String> {
    let mut listing = Listing::default();
    let mut ids = Vec::new();
    loop {
        let page = link.list(listing.clone(), None).expect("an answer");
        ids.extend(page.items.into_iter().map(|item| item.id));
        listing.after = page.next;
        if listing.after.is_none() {
            ids.sort();
            return ids;
        }
    }
}

fn told(link: &Link) -> Vec<(String, LockState)> {
    let told = link.vaults(Vaulting::default(), None).expect("an answer");
    let vaults = told.vaults.into_iter();
    let mut vaults: Vec<_> = vaults.map(|vault| (vault.name, vault.state)).collect();
    vaults.sort_by(|a, b| a.0.cmp(&b.0));
    vaults
}

fn done(outcome: &Outcome) -> bool {
    *outcome == Outcome::Done
}

#[test]
fn nothing_is_passed_on_unless_the_settings_say_so() {
    let three = Three::new("off", false);
    let link = three.link();
    assert_eq!(read(&link, "far/lab/mail").0, Outcome::Refused);
    assert_eq!(listed(&link), ["own/note"]);
    assert_eq!(told(&link), [("own".to_owned(), LockState::Unlocked)]);
}

#[test]
fn what_another_machine_shares_is_used_through_this_one() {
    let three = Three::new("uses", true);
    let link = three.link();
    let mail = (Outcome::Done, "secret of mail".to_owned());
    assert_eq!(read(&link, "far/lab/mail"), mail);
    assert_eq!(
        listed(&link),
        ["far/lab/mail", "far/lab/wifi", "far/safe/bank", "own/note"]
    );
    let vaults = ["far/lab", "far/safe", "own"];
    assert_eq!(
        told(&link),
        vaults.map(|name| (name.to_owned(), LockState::Unlocked))
    );

    let mut writing = Writing::default();
    writing.item = Some("far/lab/".to_owned());
    writing.title = Some("New".to_owned());
    writing.kind = Some("login".to_owned());
    writing.fields = vec![Field::new("password", "fresh")];
    let written = link.write(writing.clone(), None).expect("an answer");
    assert!(done(&written.outcome), "{written:?}");
    let new = written.item.expect("its id");
    assert!(new.starts_with("far/lab/"), "{new}");
    assert_eq!(read(&link, &new), (Outcome::Done, "fresh".to_owned()));
    writing.item = Some("far/lab/mail".to_owned());
    let written = link.write(writing, None).expect("an answer");
    assert!(done(&written.outcome), "{written:?}");
    assert_eq!(read(&link, "far/lab/mail").1, "fresh");

    let mut removing = Removing::default();
    removing.item = "far/lab/mail".to_owned();
    let removed = link.remove(removing, None).expect("an answer");
    assert_eq!(removed.outcome, Outcome::Refused, "neither gives that");
}

#[test]
fn one_vault_of_another_machine_is_given_without_its_others() {
    let three = Three::new("one", true);
    {
        let mut here = three.here.lock().unwrap();
        here.access = Access::None;
        here.secrets = vec!["far/lab/".to_owned()];
        here.write = vec!["far/lab/".to_owned()];
    }
    let link = three.link();
    assert!(done(&read(&link, "far/lab/mail").0));
    assert_eq!(read(&link, "far/safe/bank").0, Outcome::Refused);
    assert_eq!(read(&link, "own/note").0, Outcome::Refused);
    assert_eq!(listed(&link), ["far/lab/mail", "far/lab/wifi"]);
    assert_eq!(told(&link), [("far/lab".to_owned(), LockState::Unlocked)]);
    for (vault, outcome) in [("far/lab/", Outcome::Done), ("far/safe/", Outcome::Refused)] {
        let mut writing = Writing::default();
        writing.item = Some(vault.to_owned());
        writing.title = Some("New".to_owned());
        writing.kind = Some("login".to_owned());
        writing.fields = vec![Field::new("password", "fresh")];
        let written = link.write(writing, None).expect("an answer");
        assert_eq!(written.outcome, outcome, "{vault}: {written:?}");
    }
}

#[test]
fn both_machines_decide() {
    let three = Three::new("both", true);
    let link = three.link();
    let mut rule = Rule::default();
    rule.on = "far/safe".to_owned();
    rule.deny = vec!["full".to_owned()];
    three.here.lock().unwrap().rules = vec![rule.clone()];
    assert_ne!(read(&link, "far/safe/bank").0, Outcome::Done);
    assert!(done(&read(&link, "far/lab/wifi").0));
    assert_eq!(listed(&link), ["far/lab/mail", "far/lab/wifi", "own/note"]);
    assert!(told(&link).iter().all(|(name, _)| name != "far/safe"));

    rule.on = "lab/wifi".to_owned();
    three.there.lock().unwrap().rules = vec![rule];
    assert_ne!(read(&link, "far/lab/wifi").0, Outcome::Done);
    assert_eq!(listed(&link), ["far/lab/mail", "own/note"]);
    three.there.lock().unwrap().access = Access::None;
    assert_ne!(read(&link, "far/lab/mail").0, Outcome::Done);
    assert!(done(&read(&link, "own/note").0));
}

#[test]
fn the_person_at_the_other_end_is_told_who_asked_first() {
    let three = Three::new("told", true);
    three.there.lock().unwrap().confirm = true;
    let link = three.link();
    assert!(done(&read(&link, "far/lab/mail").0));
    let first = three.laptop.peer_id().to_string();
    let asked = three.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert!(
        asked[0].contains(&format!("passes on what {first} asks")),
        "{asked:?}"
    );
}

#[test]
fn a_request_does_not_go_round() {
    let three = Three::new("round", true);
    let ids = |many: usize| -> Vec<String> {
        let new = || Identity::generate().unwrap().peer_id().to_string();
        core::iter::repeat_with(new).take(many).collect()
    };
    let ask = |through: Vec<String>| -> Result<Looked, Error> {
        let mut looking = Looking::default();
        looking.item = "own/note".to_owned();
        looking.caller.through = through;
        three.link().look(looking, None)
    };
    assert!(done(&ask(ids(3)).expect("an answer").outcome));
    for through in [
        ids(4),
        vec![three.desk.peer_id().to_string()],
        vec![three.laptop.peer_id().to_string()],
        vec!["anything".to_owned()],
    ] {
        assert!(matches!(ask(through), Err(Error::Refused { .. })));
    }
    // A request of a build that names nobody is one of the peer's own.
    let mut looking = Looking::default();
    looking.item = "own/note".to_owned();
    let asking = Asking::look(looking).to_value().expect("a value");
    let mut asking = Map::from_value(&asking).expect("a map");
    asking.remove("through");
    let bytes = wire::to_bytes_exact(&Value::from(asking)).expect("bytes");
    let answer = three.link().request(Protocol::Secrets, &bytes, None);
    let answer = wire::decode(&answer.expect("an answer")).expect("a value");
    assert!(done(&Looked::from_value(&answer).expect("looked").outcome));
}

#[test]
fn the_settings_say_through_how_many_it_may_come() {
    for (most, through, answered) in [(0, 0, true), (0, 1, false), (5, 5, true), (5, 6, false)] {
        let three = Three::with(&format!("most{most}-{through}"), true, false, Some(most));
        let new = || Identity::generate().unwrap().peer_id().to_string();
        let mut looking = Looking::default();
        looking.item = "own/note".to_owned();
        looking.caller.through = core::iter::repeat_with(new).take(through).collect();
        let looked = three.link().look(looking, None);
        assert_eq!(looked.is_ok(), answered, "{through} of {most}");
    }
}

#[test]
fn a_key_of_another_machine_signs_where_both_give_it_and_the_settings_pass_keys_on() {
    let agent = |link: &Link, request: Request| -> Option<Response> {
        let mut bytes = Vec::new();
        request.encode(&mut bytes).expect("bytes");
        let answer = link.request(Protocol::SshAgent, &bytes, None).ok()?;
        Response::decode(&mut Decoder::from_bytes(&answer).expect("bytes")).ok()
    };
    let three = Three::with("keys", true, true, None);
    three.here.lock().unwrap().access = Access::Full;
    let offered = |three: &Three| match agent(&three.link(), Request::RequestIdentities) {
        Some(Response::IdentitiesAnswer(keys)) => keys,
        other => panic!("{other:?}"),
    };
    // It is seen from here, but the other machine gives no private key to this one yet.
    let keys = offered(&three);
    assert_eq!(keys.len(), 1);
    let sign = || {
        let request = SignRequest {
            credential: keys[0].credential.clone(),
            data: b"data".to_vec(),
            flags: 0,
        };
        agent(&three.link(), Request::SignRequest(request))
    };
    assert!(matches!(sign(), Some(Response::Failure)));
    three.there.lock().unwrap().access = Access::Full;
    let Some(Response::SignResponse(signature)) = sign() else {
        panic!("it signs");
    };
    let key = keys[0].credential.key_data();
    key.verify(b"data", &signature).expect("it verifies");
}

#[test]
fn what_may_be_done_is_what_both_give() {
    let three = Three::new("acts", true);
    three.there.lock().unwrap().access = Access::Read;
    let told = three.link().vaults(Vaulting::default(), None);
    let told = told.expect("an answer").vaults;
    let of = |name: &str| {
        let vault = told.iter().find(|vault| vault.name == name);
        vault.expect("it is told").may.clone()
    };
    assert_eq!(of("far/lab"), [VaultInfo::READ]);
    assert_eq!(
        of("own"),
        [VaultInfo::READ, VaultInfo::ADD, VaultInfo::CHANGE]
    );
}
