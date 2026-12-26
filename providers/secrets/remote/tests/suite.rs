//! The contract suite, over links in memory to a stand-in for the other machine: a memory provider behind the protocol.

extern crate alloc;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use guacara_api::guatiao::{Alloc, ToValue, Value};
use guacara_api::testing::{NoHost, Setup, suite};
use guacara_api::{Answer, Looked, Outcome, Read, Reading, SecretProvider, Writing, Written};
use guacara_link::{
    Asking, Dialer, Error, Identity, Link, PeerId, Protocol, Serving, pipe, serve_link,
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
        identity: None,
    };
    assert!(Remote::try_from(settings("host.example:7722", &id)).is_ok());
    assert!(Remote::try_from(settings("", &id)).is_err());
    assert!(Remote::try_from(settings("host.example:7722", "laptop")).is_err());
}
