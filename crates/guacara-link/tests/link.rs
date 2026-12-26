//! Pairing and the listener over localhost: who gets a link, and how many.

extern crate alloc;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use std::io::Write as _;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc;

use guacara_api::guatiao::Value;
use guacara_link::{
    Asking, Error, Identity, Link, MAX_LINKS_OF_A_PEER, PeerId, Protocol, Serving, pair_answer,
    pair_join, serve,
};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("guacara-link-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    dir
}

/// Repeats what it is sent, to one peer.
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

#[test]
fn a_pin_pairs_one_machine_and_a_wrong_one_pairs_none() {
    let dir = work("pair");
    for right in [true, false] {
        let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap().to_string();
        let (told, pin) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (answer, joined) = std::thread::scope(|scope| {
            let answer = scope.spawn(|| {
                pair_answer(&listener, &here, &dir, &stop, |shown| {
                    assert!(!format!("{shown:?}").contains(shown.pin));
                    told.send(shown.pin.to_owned()).unwrap();
                })
            });
            let mut pin = pin.recv().unwrap();
            assert!(matches!(
                pair_join(&at, &there, "not a pin", &dir),
                Err(Error::Pairing { .. })
            ));
            if !right {
                let first = if pin.starts_with('0') { "1" } else { "0" };
                pin.replace_range(..1, first);
            }
            let joined = pair_join(&at, &there, &pin, &dir);
            stop.store(!right, Ordering::SeqCst);
            (answer.join().unwrap(), joined)
        });
        if right {
            assert_eq!(answer.unwrap(), there.peer_id());
            assert_eq!(joined.unwrap(), here.peer_id());
        } else {
            assert!(matches!(answer, Err(Error::Pairing { .. })));
            assert!(matches!(joined, Err(Error::Pairing { .. })));
        }
    }
    let left = std::fs::read_dir(&dir).unwrap().count();
    assert_eq!(left, 0, "a pairing leaves no key behind");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_listener_answers_its_peer_beside_strangers_and_ends_when_told() {
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let at = address.to_string();
    let serving: Arc<dyn Serving> = Arc::new(Echo(there.peer_id()));
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| serve(&listener, &here, &serving, &stop));
        let _silent = TcpStream::connect(address).unwrap();
        let mut noise = TcpStream::connect(address).unwrap();
        noise.write_all(&[0xff; 64]).unwrap();
        let ask = |link: &Link| link.request(Protocol::SshAgent, b"hello", None);
        if let Ok(link) = Link::dial(&at, &Identity::generate().unwrap(), here.peer_id()) {
            assert!(ask(&link).is_err(), "a stranger is answered");
        }
        let wrong = Link::dial(&at, &there, there.peer_id());
        assert!(matches!(wrong, Err(Error::NotProven { .. })));
        let links: Vec<Link> = (0..MAX_LINKS_OF_A_PEER)
            .map(|_| {
                let link = Link::dial(&at, &there, here.peer_id()).expect("a link");
                assert_eq!(**ask(&link).expect("an answer"), *b"hello");
                link
            })
            .collect();
        if let Ok(more) = Link::dial(&at, &there, here.peer_id()) {
            assert!(ask(&more).is_err(), "a peer holds only so many links");
        }
        assert_eq!(**ask(&links[0]).expect("the others stand"), *b"hello");
        assert!(matches!(
            links[0].request(Protocol::Secrets, b"x", None),
            Err(Error::Refused { .. })
        ));
        stop.store(true, Ordering::SeqCst);
    });
}

#[test]
fn an_identity_is_kept_and_nothing_prints_its_key() {
    let dir = work("identity");
    let path = dir.join("own").join("identity.pem");
    let made = Identity::open_or_create(&path).unwrap();
    let again = Identity::open_or_create(&path).unwrap();
    assert_eq!(made.peer_id(), again.peer_id());
    let held = std::fs::read_to_string(&path).unwrap();
    let body = held.lines().nth(1).expect("a key");
    assert!(!format!("{made:?}").contains(body));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode(&path) & 0o777, 0o600);
        assert_eq!(mode(path.parent().unwrap()) & 0o777, 0o700);
    }
    std::fs::write(&path, "something else").unwrap();
    assert!(matches!(
        Identity::open_or_create(&path),
        Err(Error::Identity { .. })
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}
