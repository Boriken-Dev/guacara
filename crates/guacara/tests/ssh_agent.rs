//! The SSH agent: what it offers, what it refuses, and the messages it takes, over the protocol and over its endpoint.

extern crate alloc;

mod common;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::io::{Read as _, Write as _};
use std::sync::Mutex;

use common::keys::{item, made};
use common::{exchange, instance, registry};
use coqui_transport_pipe::Stream;
use guacara::ssh_agent::{MAX_MESSAGE, SshAgent, listen, serve};
use guacara::{Ask, Asked, Asker, Guacara, Settings, SshAgentSettings};
use guacara_api::Caller;
use guacara_api::guatiao::{ToValue, Value};
use guacara_secrets_memory::{MemorySettings, SeedItem};
use signature::Verifier;
use ssh_agent_lib::proto::{Identity, PublicCredential, Request, Response, SignRequest};
use ssh_encoding::{Decode, Decoder, Encode};
use ssh_key::{Algorithm, PrivateKey, PublicKey};

const DATA: &[u8] = b"a challenge";
const FAILURE: [u8; 1] = [5];

/// Answers every question with `says`, and remembers it.
struct Person {
    says: fn() -> Asked,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Asker for Person {
    fn ask(&self, ask: Ask) -> Asked {
        self.asked
            .lock()
            .unwrap()
            .push(format!("{} ({})", ask.title, ask.why.unwrap_or_default()));
        (self.says)()
    }
}

fn library(items: Vec<SeedItem>, asker: Option<Person>) -> Guacara {
    library_with(items, Vec::new(), asker)
}

/// `vault`, a strict instance over `items`, and `loose`, one that finds `loosely` by any spelling.
fn library_with(items: Vec<SeedItem>, loosely: Vec<SeedItem>, asker: Option<Person>) -> Guacara {
    built(items, loosely, asker, false)
}

fn built(
    items: Vec<SeedItem>,
    loosely: Vec<SeedItem>,
    asker: Option<Person>,
    signs_sha1: bool,
) -> Guacara {
    let memory = MemorySettings {
        items,
        ..MemorySettings::default()
    };
    let mut settings = Settings::default();
    let mut vault = instance(
        "guacara_secrets_memory",
        memory.to_value().expect("a value"),
    );
    vault.signs_sha1 = signs_sha1;
    settings.instances.insert("vault".to_owned(), vault);
    settings
        .instances
        .insert("loose".to_owned(), common::loose("ssh-agent", loosely));
    let mut builder = Guacara::builder().registry(registry()).settings(settings);
    if let Some(asker) = asker {
        builder = builder.asker(asker);
    }
    builder.build().expect("built")
}

fn offering(keys: &[&str], confirm: &[&str]) -> SshAgentSettings {
    SshAgentSettings {
        keys: keys.iter().map(|key| (*key).to_owned()).collect(),
        confirm: confirm.iter().map(|key| (*key).to_owned()).collect(),
        ..SshAgentSettings::default()
    }
}

fn bytes(request: &Request) -> Vec<u8> {
    let mut bytes = Vec::new();
    request.encode(&mut bytes).expect("encoded");
    bytes
}

fn sign_request(public: &PublicKey, flags: u32) -> Vec<u8> {
    bytes(&Request::SignRequest(SignRequest {
        credential: PublicCredential::Key(public.key_data().clone()),
        data: DATA.to_vec(),
        flags,
    }))
}

fn response(bytes: &[u8]) -> Response {
    Response::decode(&mut Decoder::from_bytes(bytes).expect("bytes")).expect("a response")
}

fn listed(answer: &[u8]) -> Vec<Identity> {
    match response(answer) {
        Response::IdentitiesAnswer(identities) => identities,
        other => panic!("not a listing: {other:?}"),
    }
}

/// The name of the algorithm a signature was made with, once it verifies under `public`.
fn verified(answer: &[u8], public: &PublicKey) -> String {
    let Response::SignResponse(signature) = response(answer) else {
        panic!("not a signature")
    };
    public
        .key_data()
        .verify(DATA, &signature)
        .expect("the signature verifies");
    signature.algorithm().as_str().to_owned()
}

fn attended() -> Caller {
    let mut caller = Caller::new("tests");
    caller.attended = true;
    caller
}

#[test]
fn it_offers_the_keys_the_settings_name_and_no_other() {
    let keys: Vec<PrivateKey> = (0..3).map(|_| made(Algorithm::Ed25519)).collect();
    let items = vec![
        item("git", &keys[0], true),
        item("git-old", &keys[1], true),
        item("prod", &keys[2], false),
    ];
    let guacara = library(items, None);
    let names = |settings: SshAgentSettings| {
        let agent = SshAgent::new(&guacara, settings, Caller::new("tests"));
        let answer = agent.answer("a test", &bytes(&Request::RequestIdentities));
        let mut names: Vec<String> = listed(&answer).into_iter().map(|key| key.comment).collect();
        names.sort();
        names
    };
    assert!(names(SshAgentSettings::default()).is_empty());
    assert_eq!(names(offering(&["vault/git"], &[])), ["vault/git"]);
    assert_eq!(
        names(offering(&["vault"], &[])),
        ["vault/git", "vault/git-old", "vault/prod"]
    );
    assert_eq!(
        names(offering(&["vault/git", "vault"], &[])).len(),
        3,
        "a key named twice is offered once"
    );
    for nothing in ["", "/", "vault/", "/git", "other/git", "vault/gi", "other"] {
        assert!(names(offering(&[nothing], &[])).is_empty(), "{nothing:?}");
    }

    // A key that is not offered does not sign, whatever its name begins with.
    let agent = SshAgent::new(
        &guacara,
        offering(&["vault/git"], &[]),
        Caller::new("tests"),
    );
    let answer = agent.answer("a test", &sign_request(keys[0].public_key(), 0));
    assert_eq!(verified(&answer, keys[0].public_key()), "ssh-ed25519");
    for other in &keys[1..] {
        assert_eq!(
            agent.answer("a test", &sign_request(other.public_key(), 0)),
            FAILURE
        );
    }
    let stranger = made(Algorithm::Ed25519);
    assert_eq!(
        agent.answer("a test", &sign_request(stranger.public_key(), 0)),
        FAILURE
    );
}

#[test]
fn an_rsa_key_signs_with_the_hash_the_flags_ask_and_with_sha1_only_where_the_instance_says_so() {
    let key = made(Algorithm::Rsa { hash: None });
    let guacara = library(vec![item("rsa", &key, true)], None);
    let agent = SshAgent::new(&guacara, offering(&["vault"], &[]), Caller::new("tests"));
    let signed = |flags| agent.answer("a test", &sign_request(key.public_key(), flags));
    assert_eq!(verified(&signed(2), key.public_key()), "rsa-sha2-256");
    assert_eq!(verified(&signed(4), key.public_key()), "rsa-sha2-512");
    assert_eq!(signed(0), FAILURE, "no flag asks for SHA-1");
    assert_eq!(signed(1), FAILURE);
    assert_eq!(signed(8 | 4), FAILURE, "a flag nobody knows");

    let guacara = built(vec![item("rsa", &key, true)], Vec::new(), None, true);
    let agent = SshAgent::new(&guacara, offering(&["vault"], &[]), Caller::new("tests"));
    let signed = |flags| agent.answer("a test", &sign_request(key.public_key(), flags));
    assert_eq!(verified(&signed(0), key.public_key()), "ssh-rsa");
    assert_eq!(verified(&signed(2), key.public_key()), "rsa-sha2-256");
    assert_eq!(signed(8 | 4), FAILURE);
}

#[test]
fn a_key_marked_for_confirmation_needs_a_yes() {
    let key = made(Algorithm::Ed25519);
    let request = sign_request(key.public_key(), 0);
    let settings = || offering(&["vault"], &["vault/k"]);

    let nobody = library(vec![item("k", &key, true)], None);
    for caller in [Caller::new("tests"), attended()] {
        let agent = SshAgent::new(&nobody, settings(), caller);
        assert_eq!(agent.answer("a test", &request), FAILURE);
    }

    let answers: [(fn() -> Asked, bool); 6] = [
        (|| Asked::Answered(Value::from(true)), true),
        (|| Asked::Answered(Value::from(false)), false),
        (|| Asked::Answered(Value::from("yes")), false),
        (|| Asked::Declined, false),
        (|| Asked::TimedOut, false),
        (|| Asked::Nobody, false),
    ];
    for (says, allowed) in answers {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let person = Person {
            says,
            asked: Arc::clone(&asked),
        };
        let guacara = library(vec![item("k", &key, true)], Some(person));
        let unattended = SshAgent::new(&guacara, settings(), Caller::new("tests"));
        assert_eq!(unattended.answer("a test", &request), FAILURE);
        assert!(asked.lock().unwrap().is_empty(), "nobody is there to ask");

        let agent = SshAgent::new(&guacara, settings(), attended());
        for uses in 1..=2 {
            let answer = agent.answer("a test", &request);
            assert_eq!(answer != FAILURE, allowed);
            let asked = asked.lock().unwrap();
            assert_eq!(asked.len(), uses, "every use is asked about");
            assert!(asked[0].contains("\"k\"") && asked[0].contains("asked by a test"));
        }
    }
}

/// An agent's answer to a signature with `key`, and what the person was asked, over a loosely matching instance `loose`
/// and a strict one `vault` that both hold it.
fn signed_beside(key: &PrivateKey, settings: SshAgentSettings) -> (bool, usize) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let person = Person {
        says: || Asked::Answered(Value::from(true)),
        asked: Arc::clone(&asked),
    };
    let mut held = item("abc", key, true);
    held.title = Some("My key".to_owned());
    let library = library_with(vec![item("k", key, true)], vec![held], Some(person));
    let agent = SshAgent::new(&library, settings, attended());
    let answer = agent.answer("a test", &sign_request(key.public_key(), 0));
    let asked = asked.lock().unwrap().len();
    (answer != FAILURE, asked)
}

#[test]
fn a_key_named_by_another_spelling_of_its_id_is_not_offered() {
    let key = made(Algorithm::Ed25519);
    let exact = offering(&["loose/abc"], &["loose/abc"]);
    assert_eq!(signed_beside(&key, exact), (true, 1));
    for other in ["loose/ABC", "loose/Abc", "loose/My key"] {
        let settings = offering(&[other], &[other]);
        assert_eq!(signed_beside(&key, settings), (false, 0), "{other}");
    }
}

#[test]
fn a_title_stays_one_short_line_in_the_question() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let person = Person {
        says: || Asked::Declined,
        asked: Arc::clone(&asked),
    };
    let key = made(Algorithm::Ed25519);
    let mut held = item("k", &key, true);
    held.title = Some(format!("a\u{2028}key\u{61c}\u{202e}\n{}", "?".repeat(9000)));
    let library = library(vec![held], Some(person));
    let agent = SshAgent::new(&library, offering(&["vault"], &["vault"]), attended());
    let from = "a program\u{2029} of\r\nmine";
    assert_eq!(
        agent.answer(from, &sign_request(key.public_key(), 0)),
        FAILURE
    );
    let question = asked.lock().unwrap().remove(0);
    assert!(question.contains("\"akey?"), "{question:?}");
    assert!(question.contains("a program ofmine"), "{question:?}");
    assert!(
        question.contains("vault") && question.chars().count() < 400,
        "{question:?}"
    );
    assert!(
        !question.contains(['\u{2028}', '\u{2029}', '\n', '\\']),
        "{question:?}"
    );
}

#[test]
fn a_confirmation_that_names_no_stored_id_is_asked_about_every_key_of_its_instance() {
    let key = made(Algorithm::Ed25519);
    for (instance, confirm) in [
        ("loose", "loose/ABC"),
        ("loose", "loose/My key"),
        ("vault", "vault/K"),
        ("vault", "vault/gone"),
    ] {
        let settings = offering(&[instance], &[confirm]);
        assert_eq!(signed_beside(&key, settings), (true, 1), "{confirm}");
    }
}

#[test]
fn a_key_two_instances_hold_is_confirmed_when_either_says_so() {
    let key = made(Algorithm::Ed25519);
    for confirm in ["vault/k", "loose/abc"] {
        for keys in [["vault", "loose"], ["loose", "vault"]] {
            let settings = offering(&keys, &[confirm]);
            assert_eq!(signed_beside(&key, settings), (true, 1), "{confirm}");
        }
    }
}

#[test]
fn every_other_request_and_every_malformed_one_is_refused() {
    let key = made(Algorithm::Ed25519);
    let guacara = library(vec![item("k", &key, true)], None);
    let agent = SshAgent::new(&guacara, offering(&["vault"], &[]), Caller::new("tests"));
    // Every number but the two answered: add, remove, lock, unlock, extensions, version 1 and unknown ones.
    for number in (0..=255).filter(|number| ![11, 13].contains(number)) {
        for body in [&[][..], &[0; 4][..], &[0xff; 32][..]] {
            let mut message = vec![number];
            message.extend_from_slice(body);
            assert_eq!(agent.answer("a test", &message), FAILURE, "{number}");
        }
    }
    assert_eq!(agent.answer("a test", &[]), FAILURE);
    assert_eq!(agent.answer("a test", &[11, 0]), FAILURE, "bytes left over");
    let whole = sign_request(key.public_key(), 0);
    for cut in 1..whole.len() {
        assert_eq!(agent.answer("a test", &whole[..cut]), FAILURE, "{cut}");
    }
    let mut longer = whole.clone();
    longer.push(0);
    assert_eq!(agent.answer("a test", &longer), FAILURE);
    let mut lying = whole;
    lying[1..5].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(agent.answer("a test", &lying), FAILURE);
}

/// Tells a listener to stop when a test ends, however it ends: a scope waits for the listener's thread, so a failed assertion
/// would otherwise never be seen.
struct Stops<'a>(&'a AtomicBool);

impl Drop for Stops<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn the_endpoint_serves_many_and_drops_a_message_that_is_too_long() {
    let endpoint = common::Endpoint::new("serve");
    let listener = listen(Some(endpoint.path())).expect("listening");
    let taken = listen(Some(endpoint.path())).expect_err("one agent at an endpoint");
    assert!(
        taken
            .to_string()
            .contains("another program already answers at"),
        "{taken}"
    );
    let (stop, calls) = (AtomicBool::new(false), AtomicUsize::new(0));
    let answer = |from: &str, request: &[u8]| {
        assert!(from.contains("process"), "{from}");
        calls.fetch_add(1, Ordering::SeqCst);
        request.to_vec()
    };
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        scope.spawn(|| serve(&listener, &stop, &answer));
        let name = listener.name();
        let first = Stream::connect(name).expect("connected");
        let second = Stream::connect(name).expect("connected while the first is open");
        assert_eq!(exchange(&first, b"one"), Some(b"one".to_vec()));
        assert_eq!(exchange(&second, b"two"), Some(b"two".to_vec()));
        assert_eq!(exchange(&first, b"three"), Some(b"three".to_vec()));

        let whole = vec![7; MAX_MESSAGE];
        assert_eq!(exchange(&second, &whole), Some(whole));
        for length in [0, u32::try_from(MAX_MESSAGE).unwrap() + 1, u32::MAX] {
            let odd = Stream::connect(name).expect("connected");
            (&odd).write_all(&length.to_be_bytes()).expect("sent");
            let mut end = [0; 1];
            assert!(matches!((&odd).read(&mut end), Ok(0) | Err(_)), "{length}");
        }
        assert_eq!(exchange(&first, b"still"), Some(b"still".to_vec()));
    });
    assert_eq!(calls.load(Ordering::SeqCst), 5);
}

#[test]
fn a_key_is_asked_about_while_the_vault_that_says_so_is_locked() {
    const PASSWORD: &str = "opens-it";
    let key = made(Algorithm::Ed25519);
    let mut settings = Settings::default();
    for (name, password, id) in [("vault", Some(PASSWORD), "k"), ("lab", None, "copy")] {
        let memory = MemorySettings {
            password: password.map(|text| text.to_owned().into()),
            items: vec![item(id, &key, true)],
            ..MemorySettings::default()
        };
        settings.instances.insert(
            name.to_owned(),
            instance("guacara_secrets_memory", memory.to_value().unwrap()),
        );
    }
    let asked = Arc::new(Mutex::new(Vec::new()));
    let library = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .asker(Person {
            says: || Asked::Answered(Value::from(true)),
            asked: Arc::clone(&asked),
        })
        .build()
        .unwrap();
    // As the desktop app serves it: nothing that is served opens a vault.
    let served = library.clone().without_unlocking();
    let request = sign_request(key.public_key(), 0);
    for confirm in ["vault/k", "vault"] {
        for keys in [&["vault", "lab"][..], &["lab"]] {
            let mut unlocking = guacara_api::Unlocking::default();
            unlocking.secret = Some(PASSWORD.to_owned().into());
            unlocking.caller = attended();
            library.unlock("vault", unlocking).unwrap();
            for locked in [false, true] {
                if locked {
                    library.lock("vault", &attended()).unwrap();
                }
                asked.lock().unwrap().clear();
                let agent = SshAgent::new(&served, offering(keys, &[confirm]), attended());
                assert_ne!(agent.answer("a test", &request), FAILURE);
                // Open, the entry is known to name the key of `vault` alone.
                let wanted = usize::from(locked || keys.contains(&"vault"));
                let said = asked.lock().unwrap().len();
                assert_eq!(said, wanted, "{confirm} {keys:?} locked: {locked}");
            }
        }
    }
}
