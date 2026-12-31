//! Pairing and the listener over localhost: who gets a link, and how many.

extern crate alloc;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::Instant;

use guacara_api::guatiao::Value;
use guacara_link::{
    Asking, Asks as _, Error, Identity, Link, Listener, Listening, MAX_ANSWER, MAX_LINKS,
    MAX_LINKS_OF_A_PEER, MAX_LINKS_OF_A_PROGRAM, MAX_REQUEST, MAX_STRANGERS, MAX_UNPROVEN, PeerId,
    Protocol, Serving, door, pair_answer, pair_answer_over, pair_join, pair_join_over, pipe, serve,
    serve_door,
};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("guacara-link-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    dir
}

/// A listener of this computer alone, at a port the system picks.
fn listener() -> Listener {
    Listener::bind("127.0.0.1:0", &Listening::default()).unwrap()
}

/// Held by a test that fills a listener: a system may let a program open 256 files, which two of them together pass.
static FILLS: Mutex<()> = Mutex::new(());

/// Tells a listener to stop when a test ends, however it ends: a scope waits for the listener's thread, so a failed assertion
/// would otherwise never be seen.
struct Stops<'a>(&'a AtomicBool);

impl Drop for Stops<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Asks an [`Echo`] for the longest answer there is.
const LONGEST: &[u8] = b"the longest";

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
        if request == LONGEST {
            return vec![7; MAX_ANSWER];
        }
        request.to_vec()
    }

    fn secrets(&self, _: &PeerId, _: Asking) -> Option<Value> {
        None
    }
}

#[test]
fn a_pin_pairs_one_machine_and_a_wrong_one_pairs_none() {
    for right in [true, false] {
        let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let listener = listener();
        let at = listener.at();
        let (told, pin) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (answer, joined) = std::thread::scope(|scope| {
            let answer = scope.spawn(|| {
                pair_answer(&listener, &here, &stop, |shown| {
                    assert!(!format!("{shown:?}").contains(shown.pin));
                    told.send(shown.pin.to_owned()).unwrap();
                })
            });
            let mut pin = pin.recv().unwrap();
            assert!(matches!(
                pair_join(at.as_str(), &there, "not a pin"),
                Err(Error::Pairing { .. })
            ));
            if !right {
                let first = if pin.starts_with('0') { "1" } else { "0" };
                pin.replace_range(..1, first);
            }
            let joined = pair_join(at.as_str(), &there, &pin);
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
}

/// Another PIN than `pin`.
fn wrong(pin: &str) -> String {
    let first = if pin.starts_with('0') { "1" } else { "0" };
    format!("{first}{}", &pin[1..])
}

#[test]
fn a_strangers_wrong_pin_does_not_end_the_pairing() {
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let listener = listener();
    let at = listener.socket().unwrap();
    let (told, pins) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let (answer, joined) = std::thread::scope(|scope| {
        let answer = scope.spawn(|| {
            let told = told;
            pair_answer(&listener, &here, &stop, |shown| {
                told.send((shown.pin.to_owned(), shown.wrong)).unwrap();
            })
        });
        let (first, none) = pins.recv().unwrap();
        assert_eq!(none, 0);
        // Connections that say nothing take nobody's place.
        let _silent: Vec<TcpStream> = (0..40).map(|_| TcpStream::connect(at).unwrap()).collect();
        let stranger = Identity::generate().unwrap();
        assert!(pair_join(at.to_string(), &stranger, &wrong(&first)).is_err());
        let joined = pins
            .recv_timeout(Duration::from_secs(30))
            .map(|(second, wrong)| {
                assert_eq!(wrong, 1);
                pair_join(at.to_string(), &there, &second)
            });
        (answer.join().unwrap(), joined)
    });
    assert_eq!(answer.unwrap(), there.peer_id());
    assert_eq!(joined.unwrap().unwrap(), here.peer_id());
}

#[test]
fn two_machines_pair_over_a_connection_their_programs_made() {
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let (told, pins) = mpsc::channel();
    let (hand, wires) = mpsc::channel();
    let (answer, joined) = std::thread::scope(|scope| {
        let answer = scope.spawn(|| {
            let (told, wires) = (told, wires);
            pair_answer_over(&wires, &here, &stop, |shown| {
                told.send((shown.pin.to_owned(), shown.wrong)).unwrap();
            })
        });
        let join = |identity: &Identity, pin: &str| {
            let (near, far) = pipe().unwrap();
            hand.send((far, None)).unwrap();
            pair_join_over(near, identity, pin)
        };
        let (first, _) = pins.recv().unwrap();
        assert!(join(&Identity::generate().unwrap(), &wrong(&first)).is_err());
        let second = pins.recv_timeout(Duration::from_secs(30));
        let joined = second.map(|(pin, _)| join(&there, &pin));
        (answer.join().unwrap(), joined)
    });
    assert_eq!(answer.unwrap(), there.peer_id());
    assert_eq!(joined.unwrap().unwrap(), here.peer_id());
}

#[test]
fn a_pairing_ends_when_no_connection_can_come_any_more() {
    let (hand, wires) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let here = Identity::generate().unwrap();
    let mut hand = Some(hand);
    let answer = pair_answer_over(&wires, &here, &stop, |_| drop(hand.take()));
    assert!(matches!(answer, Err(Error::Pairing { .. })), "{answer:?}");
}

#[test]
fn a_pairing_ends_with_a_word_after_a_few_wrong_pins() {
    let here = Identity::generate().unwrap();
    let listener = listener();
    let at = listener.at();
    let (told, pins) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let (answer, tries) = std::thread::scope(|scope| {
        let answer = scope.spawn(|| {
            let told = told;
            pair_answer(&listener, &here, &stop, |shown| {
                told.send(shown.pin.to_owned()).unwrap();
            })
        });
        let mut tries = 0;
        while let Ok(pin) = pins.recv() {
            let stranger = Identity::generate().unwrap();
            assert!(pair_join(at.as_str(), &stranger, &wrong(&pin)).is_err());
            tries += 1;
        }
        (answer.join().unwrap(), tries)
    });
    let Err(Error::Pairing { why }) = answer else {
        panic!("paired: {answer:?}");
    };
    assert_eq!(tries, 3);
    assert!(
        why.contains("wrong PIN") && why.contains("127.0.0.1"),
        "{why}"
    );
}

#[test]
fn connections_that_prove_nothing_keep_no_peer_out() {
    let _alone = FILLS.lock().unwrap_or_else(PoisonError::into_inner);
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let listener = listener();
    let address = listener.socket().unwrap();
    let serving: Arc<dyn Serving> = Arc::new(Echo(there.peer_id()));
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        scope.spawn(|| serve(&listener, &here, &serving, &stop));
        let dial = || Link::dial(address.to_string(), &there, here.peer_id());
        let ask = |link: &Link| link.request(Protocol::SshAgent, b"hello", None);
        let before = dial().expect("a link");
        let started = Instant::now();
        // More than there are places of either kind.
        let mut silent: Vec<TcpStream> = (0..MAX_LINKS + 8)
            .map(|_| TcpStream::connect(address).unwrap())
            .collect();
        let after = dial();
        // None is waited for long.
        let last = silent.last_mut().unwrap();
        last.set_read_timeout(Some(Duration::from_secs(12)))
            .unwrap();
        let closed = last.read(&mut [0]);
        let waited = started.elapsed();
        let stands = ask(&before).is_ok();
        let answered = after.as_ref().is_ok_and(|link| ask(link).is_ok());
        assert!(stands, "the link that stood goes on");
        assert!(answered, "a peer gets its link: {after:?}");
        assert!(!matches!(&closed, Ok(1..)), "{closed:?}");
        assert!(
            waited < Duration::from_secs(12),
            "{closed:?} after {waited:?}"
        );
    });
}

#[test]
fn a_listener_answers_its_peer_beside_strangers_and_ends_when_told() {
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let listener = listener();
    let address = listener.socket().unwrap();
    let at = address.to_string();
    let serving: Arc<dyn Serving> = Arc::new(Echo(there.peer_id()));
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        scope.spawn(|| serve(&listener, &here, &serving, &stop));
        let _silent = TcpStream::connect(address).unwrap();
        let mut noise = TcpStream::connect(address).unwrap();
        noise.write_all(&[0xff; 64]).unwrap();
        let ask = |link: &Link| link.request(Protocol::SshAgent, b"hello", None);
        if let Ok(link) = Link::dial(at.as_str(), &Identity::generate().unwrap(), here.peer_id()) {
            assert!(ask(&link).is_err(), "a stranger is answered");
        }
        let wrong = Link::dial(at.as_str(), &there, there.peer_id());
        assert!(matches!(wrong, Err(Error::NotProven { .. })));
        let links: Vec<Link> = (0..MAX_LINKS_OF_A_PEER)
            .map(|_| {
                let link = Link::dial(at.as_str(), &there, here.peer_id()).expect("a link");
                assert_eq!(**ask(&link).expect("an answer"), *b"hello");
                link
            })
            .collect();
        if let Ok(more) = Link::dial(at.as_str(), &there, here.peer_id()) {
            assert!(ask(&more).is_err(), "a peer holds only so many links");
        }
        assert_eq!(**ask(&links[0]).expect("the others stand"), *b"hello");
        assert!(matches!(
            links[0].request(Protocol::Secrets, b"x", None),
            Err(Error::Refused { .. })
        ));
    });
}

#[test]
fn a_listener_holds_as_many_links_as_it_is_told() {
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let listening = Listening {
        links_of_a_peer: 1,
        ..Listening::default()
    };
    let listener = Listener::bind("127.0.0.1:0", &listening).unwrap();
    let serving: Arc<dyn Serving> = Arc::new(Echo(there.peer_id()));
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        scope.spawn(|| serve(&listener, &here, &serving, &stop));
        let ask = |link: &Link| link.request(Protocol::SshAgent, b"hello", None);
        let one = Link::dial(listener.at(), &there, here.peer_id()).expect("a link");
        assert!(ask(&one).is_ok());
        if let Ok(more) = Link::dial(listener.at(), &there, here.peer_id()) {
            assert!(ask(&more).is_err(), "it was told one");
        }
        assert!(ask(&one).is_ok());
    });
}

#[test]
fn the_longest_request_and_the_longest_answer_go_over_a_link() {
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let listener = listener();
    let at = listener.at();
    let serving: Arc<dyn Serving> = Arc::new(Echo(there.peer_id()));
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        scope.spawn(|| serve(&listener, &here, &serving, &stop));
        let link = Link::dial(at.as_str(), &there, here.peer_id()).expect("a link");
        let request: Vec<u8> = (0..MAX_REQUEST).map(|at| (at % 251) as u8).collect();
        let answer = link.request(Protocol::SshAgent, &request, None);
        assert!(
            *answer.expect("a long request is answered") == request,
            "it came back changed"
        );
        let answer = link.request(Protocol::SshAgent, LONGEST, None);
        assert!(
            *answer.expect("a long answer arrives") == vec![7; MAX_ANSWER],
            "it is not the answer given"
        );
        assert!(link.is_up());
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

#[test]
fn an_end_that_frames_its_messages_in_another_way_is_said_to_be_another_version() {
    use std::io::{Read as _, Write as _};
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = other.local_addr().unwrap().to_string();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..2 {
                let (mut stream, _) = other.accept().unwrap();
                let _ = stream.read(&mut [0; 64]);
                // A length with its least significant byte first.
                let _ = stream.write_all(&[32, 0, 0, 0]);
                let _ = stream.write_all(&[7; 32]);
            }
        });
        let paired = pair_join(at.as_str(), &there, "123456").unwrap_err();
        let dialed = Link::dial(at.as_str(), &there, here.peer_id()).unwrap_err();
        for error in [paired, dialed] {
            assert!(error.to_string().contains("another version"), "{error}");
        }
    });
}

#[test]
fn a_program_keeps_its_identity_in_records_of_its_own() {
    let records = coqui_peer::storage::Memory::default();
    let made = Identity::kept_in(&records, "vaults/identity").unwrap();
    let again = Identity::kept_in(&records, "vaults/identity").unwrap();
    assert_eq!(made.peer_id(), again.peer_id());
    let other = Identity::kept_in(&records, "vaults/other").unwrap();
    assert_ne!(made.peer_id(), other.peer_id());
}

#[test]
fn a_door_answers_an_admitted_program_of_this_user_and_no_other_key() {
    let name = door::named(&format!("pipe:guacara-link-door-{}", std::process::id())).unwrap();
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let stranger = Identity::generate().unwrap();
    assert!(matches!(
        Link::knock(&name, &there, here.peer_id()),
        Err(Error::Unreachable { .. })
    ));
    let listener = door::listen(&name).unwrap();
    assert!(matches!(door::listen(&name), Err(door::DoorError::Taken)));
    let admitted = there.peer_id();
    let knocked = Mutex::new(Vec::new());
    let serving = |process: Option<u32>| -> Arc<dyn Serving> {
        knocked.lock().unwrap().push(process);
        Arc::new(Echo(admitted))
    };
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        scope.spawn(|| serve_door(&listener, &here, &serving, &stop));
        let said = Link::knock(&name, &there, here.peer_id())
            .and_then(|link| link.request(Protocol::SshAgent, b"hello", None));
        let refused = Link::knock(&name, &stranger, here.peer_id())
            .and_then(|link| link.request(Protocol::SshAgent, b"hello", None));
        let other = Link::knock(&name, &there, stranger.peer_id());
        let whoever = Link::knock(&name, &there, None).unwrap();
        assert_eq!(whoever.peer(), here.peer_id());
        assert_eq!(said.unwrap().as_slice(), b"hello");
        assert!(refused.is_err());
        assert!(matches!(other, Err(Error::NotProven { .. })));
    });
    let knocked = knocked.into_inner().unwrap();
    assert_eq!(knocked, [Some(std::process::id()); 4]);
}

/// Lets every key in and knows one, as a host does that asks a person about the others.
struct Asks(PeerId);

impl Serving for Asks {
    fn admits(&self, _: &PeerId) -> bool {
        true
    }

    fn knows(&self, peer: &PeerId) -> bool {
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
fn a_program_that_fills_a_door_keeps_nobody_out() {
    let _alone = FILLS.lock().unwrap_or_else(PoisonError::into_inner);
    let name = door::named(&format!("pipe:guacara-link-full-{}", std::process::id())).unwrap();
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let listener = door::listen(&name).unwrap();
    let known = there.peer_id();
    let serving = |_: Option<u32>| -> Arc<dyn Serving> { Arc::new(Asks(known)) };
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        scope.spawn(|| serve_door(&listener, &here, &serving, &stop));
        let ask = |link: Link| {
            let answer = link.request(Protocol::SshAgent, b"hello", None);
            answer.map(|answer| (link, answer))
        };
        // More than there are places of either kind: connections that prove nothing, and links of keys made for it.
        let silent: Vec<_> = (0..MAX_UNPROVEN + 8).map(|_| door::knock(&name)).collect();
        let strangers: Vec<_> = (0..MAX_STRANGERS + 4)
            .map(|_| Link::knock(&name, &Identity::generate().unwrap(), here.peer_id()))
            .collect();
        // Twice what one program may hold: the ones it does not use make room.
        let own: Vec<_> = (0..2 * MAX_LINKS_OF_A_PROGRAM)
            .map(|_| Link::knock(&name, &there, here.peer_id()).and_then(ask))
            .collect();
        for answered in own {
            assert_eq!(answered.expect("a place").1.as_slice(), b"hello");
        }
        drop((silent, strangers));
    });
}
