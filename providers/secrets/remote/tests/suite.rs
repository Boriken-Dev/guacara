//! The contract suite, over links in memory to a stand-in for the other machine: a memory provider behind the protocol.

extern crate alloc;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use guacara_api::guatiao::{Alloc, ToValue, Value};
use guacara_api::testing::{NoHost, Setup, suite};
use guacara_api::{
    Answer, Looked, Looking, News, Outcome, Read, Reading, SecretProvider, Watched, Writing,
    Written,
};
use guacara_link::{
    Asking, Dialer, Error, Identity, Link, PeerId, Protocol, Serving, door, pipe, serve_door,
    serve_link,
};
use guacara_secrets_memory::{Memory, MemorySettings, SeedField, SeedItem};
use guacara_secrets_remote::{Remote, RemoteSettings};

/// Answers from a memory provider, with nothing decided: what a peer may use is the serving library's, tested there.
struct Far {
    memory: Memory,
    granted: AtomicBool,
    writes: AtomicUsize,
}

impl Serving for Far {
    fn admits(&self, _: &PeerId) -> bool {
        true
    }

    fn grants(&self, _: &PeerId, protocol: Protocol) -> bool {
        protocol == Protocol::Secrets && self.granted.load(Ordering::SeqCst)
    }

    fn ssh_agent(&self, _: &PeerId, _: &[u8]) -> Vec<u8> {
        Vec::new()
    }

    fn secrets(&self, _: &PeerId, asking: Asking) -> Option<Value> {
        if let Some(listing) = asking.list {
            let listed = self.memory.list(listing, &NoHost).ok()?;
            return listed.to_value_in(Alloc::wiping()).ok();
        }
        if let Some(looking) = asking.look {
            let looked = self.memory.look(looking, &NoHost).ok()?;
            return looked.to_value_in(Alloc::wiping()).ok();
        }
        if let Some(writing) = asking.write {
            self.writes.fetch_add(1, Ordering::SeqCst);
            let written = self.memory.write(writing, &NoHost).ok()?;
            return written.to_value_in(Alloc::wiping()).ok();
        }
        if let Some(removing) = asking.remove {
            let removed = self.memory.remove(removing, &NoHost).ok()?;
            return removed.to_value_in(Alloc::wiping()).ok();
        }
        if let Some(holding) = asking.hold {
            return self.memory.hold(holding, &NoHost).ok();
        }
        if let Some(watching) = asking.watch {
            // The memory provider hears of no change, so it is looked at once.
            let news = watching.items.iter().filter_map(|known| {
                let mut looking = Looking::default();
                looking.item.clone_from(&known.item);
                match self.memory.look(looking, &NoHost).ok()?.item {
                    Some(now) if now.revision == known.revision => None,
                    Some(now) => Some(News::new(now.id, now.revision, now.expires_at)),
                    None => Some(News::gone(&known.item)),
                }
            });
            return Watched::of(news.collect()).to_value().ok();
        }
        self.memory.read(asking.read?, &NoHost).ok()
    }
}

fn seeded(id: &str) -> SeedItem {
    SeedItem {
        id: id.to_owned(),
        title: Some(format!("Title of {id}")),
        hosts: vec!["example.org".to_owned()],
        fields: vec![SeedField {
            name: "password".to_owned(),
            value: "seed-secret".to_owned().into(),
            ..SeedField::default()
        }],
        ..SeedItem::default()
    }
}

fn far(settings: MemorySettings) -> Arc<Far> {
    Arc::new(Far {
        memory: Memory::try_from(settings).expect("built"),
        granted: AtomicBool::new(true),
        writes: AtomicUsize::new(0),
    })
}

/// A provider whose every link ends at `far`, and the flag that ends those links.
fn remote(far: &Arc<Far>) -> (Remote, Arc<AtomicBool>) {
    let (here, there) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let (serving, ended): (Arc<dyn Serving>, _) = (Arc::clone(far) as _, Arc::clone(&stop));
    let dialer = Dialer::new(move || {
        let (near, end) = pipe()?;
        let (there_too, serving, ended) = (there.clone(), Arc::clone(&serving), Arc::clone(&ended));
        std::thread::spawn(move || serve_link(end, None, &there_too, &serving, &ended));
        Link::over(near, &here, there.peer_id())
    });
    (Remote::over(dialer), stop)
}

fn read(remote: &Remote, item: &str) -> Read {
    let mut reading = Reading::default();
    reading.item = item.to_owned();
    let answer = remote.read(reading, &NoHost).expect("no fault");
    Read::from_answer(&answer).expect("a read")
}

#[test]
fn it_passes_the_suite() {
    let settings = MemorySettings {
        items: ["vault/a", "vault/b", "work/c"].map(seeded).to_vec(),
        ..MemorySettings::default()
    };
    let (remote, _) = remote(&far(settings));
    suite::run_all(&remote, &Setup::new());
    let info = remote.describe().unwrap();
    assert!(info.relays && info.can_write && !info.can_sign);
    assert_eq!(
        *read(&remote, "vault/a").fields[0].value.expose(),
        "seed-secret"
    );
}

#[test]
fn a_link_that_ended_is_made_again() {
    let settings = MemorySettings {
        items: vec![seeded("vault/a")],
        ..MemorySettings::default()
    };
    let (remote, stop) = remote(&far(settings));
    assert_eq!(read(&remote, "vault/a").outcome, Outcome::Done);
    stop.store(true, Ordering::SeqCst);
    std::thread::sleep(core::time::Duration::from_millis(2500));
    stop.store(false, Ordering::SeqCst);
    assert_eq!(read(&remote, "vault/a").outcome, Outcome::Done);
}

#[test]
fn a_change_is_asked_for_once_and_says_when_it_may_have_been_done() {
    let far = far(MemorySettings::default());
    let (remote, stop) = remote(&far);
    let write = |remote: &Remote| {
        let mut writing = Writing::default();
        writing.item = Some("vault/new".to_owned());
        writing.title = Some("New".to_owned());
        let answer = remote.write(writing, &NoHost).expect("no fault");
        Written::from_answer(&answer).expect("a Written")
    };
    assert_eq!(write(&remote).outcome, Outcome::Done);
    assert_eq!(far.writes.load(Ordering::SeqCst), 1);
    stop.store(true, Ordering::SeqCst);
    std::thread::sleep(core::time::Duration::from_millis(2500));
    stop.store(false, Ordering::SeqCst);
    let _ = write(&remote);
    assert!(
        far.writes.load(Ordering::SeqCst) <= 2,
        "never twice for one"
    );

    let nobody = Remote::over(Dialer::new(|| {
        Err(Error::Unreachable {
            why: "nobody is there".to_owned(),
        })
    }));
    let written = write(&nobody);
    assert_eq!(written.outcome, Outcome::Unreachable);
}

#[test]
fn what_the_other_machine_does_not_give_is_told_apart() {
    let locked = MemorySettings {
        password: Some("open sesame".to_owned().into()),
        items: vec![seeded("vault/a")],
        ..MemorySettings::default()
    };
    let machine = far(locked);
    let (remote, _) = remote(&machine);
    let answer = read(&remote, "vault/a");
    assert_eq!(
        answer.outcome,
        Outcome::Unavailable,
        "not this side's to unlock"
    );
    assert!(answer.why.unwrap().contains("the other machine"));
    machine.granted.store(false, Ordering::SeqCst);
    assert_eq!(read(&remote, "vault/a").outcome, Outcome::Refused);

    let nobody = Remote::over(Dialer::new(|| {
        Err(Error::Unreachable {
            why: "nobody is there".to_owned(),
        })
    }));
    assert_eq!(read(&nobody, "vault/a").outcome, Outcome::Unreachable);
    let looked: Looked = nobody.look(Default::default(), &NoHost).unwrap();
    assert_eq!(looked.outcome, Outcome::Unreachable);
}

#[test]
fn settings_name_an_address_and_an_id() {
    let id = Identity::generate().unwrap().peer_id().to_string();
    let settings = |address: &str, peer: &str| RemoteSettings {
        address: address.to_owned(),
        peer: peer.to_owned(),
        ..RemoteSettings::default()
    };
    assert!(Remote::try_from(settings("host.example:7722", &id)).is_ok());
    assert!(Remote::try_from(settings("host.example:7722", "")).is_err());
    assert!(Remote::try_from(settings("tcp://host.example:7722", &id)).is_ok());
    assert!(Remote::try_from(settings("tcp://host.example:7722", "")).is_err());
    assert!(Remote::try_from(settings("pipe://guacara-suite", "")).is_ok());
    assert!(Remote::try_from(settings("pipe:guacara-suite", &id)).is_ok());
    assert!(Remote::try_from(settings("pipe:no/door", "")).is_err());
    assert!(Remote::try_from(settings("host.example", &id)).is_err());
    assert!(Remote::try_from(settings("gopher://host.example:70", &id)).is_err());
    let web = Remote::try_from(settings("wss://host.example/guacara", &id));
    assert_eq!(web.is_ok(), cfg!(feature = "web"));
    let line = Remote::try_from(settings("serial://COM3", &id));
    assert_eq!(line.is_ok(), cfg!(feature = "serial"));
    assert!(Remote::try_from(settings("wss://host.example/guacara", "")).is_err());
    assert!(Remote::try_from(settings("", "laptop")).is_err());
    assert!(Remote::try_from(settings("host.example:7722", "laptop")).is_err());
}

/// Raised when the test ends, also by a failure.
struct Stops<'a>(&'a AtomicBool);

impl Drop for Stops<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn what_is_shared_on_this_computer_is_asked_for_at_its_door_with_no_id() {
    // Short: the path of a socket has little room.
    let folder = std::env::temp_dir().join(format!("gr-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let address = if cfg!(windows) {
        format!("pipe:guacara-remote-{}", std::process::id())
    } else {
        format!("unix:{}", folder.join("d").display())
    };
    let listener = door::listen(&door::named(&address).expect("a door")).expect("it listens");
    let locked = MemorySettings {
        password: Some("open sesame".to_owned().into()),
        items: vec![seeded("vault/a")],
        ..MemorySettings::default()
    };
    let settings = |peer: String| RemoteSettings {
        address: address.clone(),
        peer,
        identity: Some(folder.join("program.pem")),
        certificate: None,
    };
    let here = Identity::generate().unwrap();
    let another = Identity::generate().unwrap().peer_id().to_string();
    let memory = MemorySettings {
        items: vec![seeded("vault/a")],
        ..MemorySettings::default()
    };
    let (open, shut) = (far(memory), far(locked));
    let is_shut = AtomicBool::new(false);
    let serving = |_: Option<u32>| -> Arc<dyn Serving> {
        let shut_now = is_shut.load(Ordering::SeqCst);
        Arc::clone(if shut_now { &shut } else { &open }) as _
    };
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stops = Stops(&stop);
        scope.spawn(|| serve_door(&listener, &here, &serving, &stop));
        let shared = Remote::try_from(settings(String::new())).expect("built");
        assert_eq!(
            *read(&shared, "vault/a").fields[0].value.expose(),
            "seed-secret"
        );
        let other = Remote::try_from(settings(another)).expect("built");
        assert_eq!(read(&other, "vault/a").outcome, Outcome::Refused);
        is_shut.store(true, Ordering::SeqCst);
        let shared = Remote::try_from(settings(String::new())).expect("built");
        let answer = read(&shared, "vault/a");
        assert_eq!(answer.outcome, Outcome::Unavailable);
        assert!(answer.why.unwrap().contains("where it is shared from"));
    });
    drop(listener);
    std::fs::remove_dir_all(&folder).expect("removed");
}
