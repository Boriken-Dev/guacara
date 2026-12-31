//! The same link over each carrier: what a person writes as an address is all that differs.
#![cfg(feature = "web")]

extern crate alloc;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use std::path::PathBuf;
use std::sync::mpsc;

use guacara_api::guatiao::Value;
use guacara_link::{
    Asking, Asks as _, Error, Identity, Link, Listener, Listening, PeerId, Protocol, Route,
    Serving, pair_answer, pair_join, serve,
};

struct Echo(PeerId);

impl Serving for Echo {
    fn admits(&self, peer: &PeerId) -> bool {
        *peer == self.0
    }

    fn grants(&self, _: &PeerId, protocol: Protocol) -> bool {
        protocol == Protocol::SshAgent
    }

    fn ssh_agent(&self, _: &PeerId, request: &[u8]) -> Vec<u8> {
        request.to_vec()
    }

    fn secrets(&self, _: &PeerId, _: Asking) -> Option<Value> {
        None
    }
}

/// Raises its flag when a test ends, however it ends, so that the listener's thread is not waited for forever.
struct Stops<'a>(&'a AtomicBool);

impl Drop for Stops<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("guacara-carriers-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    dir
}

/// Pairs over `address` and then asks over it, each time at the port the system picks.
fn pairs_and_answers(address: &str) {
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let route = |listener: &Listener| Route::new(listener.at()).certificate(listener.certificate());

    let listener = Listener::bind(address, &Listening::default()).expect(address);
    let stop = Arc::new(AtomicBool::new(false));
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        let (told, pin) = mpsc::channel();
        let (listener, here, stop) = (&listener, &here, &stop);
        let answer = scope.spawn(move || {
            pair_answer(listener, here, stop, |shown| {
                told.send(shown.pin.to_owned()).unwrap();
            })
        });
        let pin = pin.recv().expect("a PIN");
        let joined = pair_join(route(listener), &there, &pin);
        assert_eq!(joined.expect(address), here.peer_id());
        assert_eq!(answer.join().unwrap().expect(address), there.peer_id());
    });
    drop(listener);

    let listener = Listener::bind(address, &Listening::default()).expect(address);
    let serving: Arc<dyn Serving> = Arc::new(Echo(there.peer_id()));
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        scope.spawn(|| serve(&listener, &here, &serving, &stop));
        let link = Link::dial(route(&listener), &there, here.peer_id()).expect(address);
        let long = vec![5; 100_000];
        let answer = link.request(Protocol::SshAgent, &long, None);
        assert!(*answer.expect(address) == long, "it came back changed");
        let other = Identity::generate().unwrap().peer_id();
        let wrong = Link::dial(route(&listener), &there, other);
        assert!(matches!(wrong, Err(Error::NotProven { .. })), "{wrong:?}");
    });
}

#[test]
fn over_a_web_socket() {
    pairs_and_answers("ws://127.0.0.1:0/");
}

#[test]
fn over_web_transport_with_the_certificate_it_shows() {
    pairs_and_answers("webtransport://127.0.0.1:0/");
}

#[test]
fn the_certificate_made_for_web_transport_is_the_same_after_a_restart_where_a_file_keeps_it() {
    let dir = work("made");
    let hash = |made: Option<PathBuf>| {
        let listening = Listening {
            made,
            ..Listening::default()
        };
        let listener = Listener::bind("webtransport://127.0.0.1:0/", &listening).unwrap();
        listener.certificate().expect("a hash")
    };
    let file = dir.join("webtransport.pem");
    let first = hash(Some(file.clone()));
    assert_eq!(hash(Some(file)), first);
    assert_ne!(hash(None), first);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn over_a_pipe_named_as_an_address() {
    let name = format!("guacara-carriers-{}", std::process::id());
    let address = if cfg!(windows) {
        format!("pipe://{name}")
    } else {
        format!("unix:{}", work("pipe").join("s").display())
    };
    pairs_and_answers(&address);
}

#[test]
fn another_certificate_than_the_one_named_is_not_spoken_to() {
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let listening = || Listener::bind("webtransport://127.0.0.1:0/", &Listening::default());
    let (listener, other) = (listening().unwrap(), listening().unwrap());
    let serving: Arc<dyn Serving> = Arc::new(Echo(there.peer_id()));
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        scope.spawn(|| serve(&listener, &here, &serving, &stop));
        let route = Route::new(listener.at()).certificate(other.certificate());
        let link = Link::dial(route, &there, here.peer_id());
        assert!(matches!(link, Err(Error::Unreachable { .. })), "{link:?}");
    });
    let unread = Route::new(listener.at()).certificate(Some("sha256:no".to_owned()));
    assert!(matches!(unread.check(), Err(Error::Address { .. })));
}

#[test]
fn a_secure_web_socket_without_a_certificate_is_not_listened_on() {
    let listener = Listener::bind("wss://127.0.0.1:0/", &Listening::default());
    assert!(
        matches!(listener, Err(Error::Address { .. })),
        "{listener:?}"
    );
}
