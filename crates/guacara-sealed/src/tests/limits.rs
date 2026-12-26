//! What opening and unlocking may cost, and how a writer waits for another.

use super::{CHEAP, KEY, PASSWORD, Scratch, open_cheap, two_slots};
use crate::error::Error;
use crate::file::Lock;
use crate::format::{self, Body, Cost, Header, Payload, Slot};
use crate::sealed::{CEILING, DEFAULT_COST, NewSlot, SlotKind, create_within};
use std::fs;
use std::time::{Duration, Instant};

/// The file at `path` with `count` password slots of `cost`, ids from 1, none of them opening.
fn planted(path: &std::path::Path, made: &(Header, Payload), count: u16, cost: Cost) {
    let (mut header, payload) = made.clone();
    header.slots = (1..=count)
        .map(|id| Slot {
            id,
            label: format!("planted {id}"),
            body: Body::Password {
                cost,
                salt: [id as u8; 16],
                nonce: [0; 24],
                wrapped: [0; format::WRAPPED_LEN],
            },
        })
        .collect();
    fs::write(path, format::encode(&header, &payload).expect("encoded")).expect("written");
}

#[test]
fn password_slots_that_together_cost_more_than_an_unlock_may_are_refused_before_any_derivation() {
    let scratch = Scratch::new("work");
    let path = scratch.file("store.sealed");
    drop(two_slots(&path, b"payload"));
    let made = format::parse(&fs::read(&path).expect("read"), CHEAP, CEILING).expect("parsed");

    planted(&path, &made, 3, CEILING);
    assert!(
        matches!(open_cheap(&path), Err(Error::Malformed { .. })),
        "three slots at the ceiling"
    );
    planted(&path, &made, 32, CEILING);
    assert!(matches!(open_cheap(&path), Err(Error::Malformed { .. })));

    planted(&path, &made, 1, CEILING);
    assert!(
        open_cheap(&path).is_ok(),
        "one slot at the ceiling is the most"
    );
    planted(&path, &made, 32, DEFAULT_COST);
    assert_eq!(
        open_cheap(&path)
            .expect("every slot at the default cost")
            .slots()
            .len(),
        32
    );
}

#[test]
fn one_password_slot_is_tried_by_its_id_and_no_other() {
    let scratch = Scratch::new("by-id");
    let path = scratch.file("store.sealed");
    let mut sealed = two_slots(&path, b"payload");
    let second = sealed.add_password("second", b"another").expect("added");
    drop(sealed);
    let locked = open_cheap(&path).expect("opened");
    assert_eq!(locked.slots()[1].kind, SlotKind::Key);

    let mut opened = locked
        .unlock_password_slot(second, b"another")
        .expect("the second slot opens with its password");
    assert_eq!(opened.opened_by(), Some(second));
    assert_eq!(opened.read().expect("read").as_slice(), b"payload");
    assert!(matches!(
        locked.unlock_password_slot(1, b"another"),
        Err(Error::Refused)
    ));
    assert!(matches!(
        locked.unlock_password_slot(second, PASSWORD),
        Err(Error::Refused)
    ));
    assert!(locked.unlock_password_slot(1, PASSWORD).is_ok());
    assert!(matches!(
        locked.unlock_password_slot(2, &KEY),
        Err(Error::NoSlot)
    ));
    assert!(matches!(
        locked.unlock_password_slot(99, PASSWORD),
        Err(Error::NoSlot)
    ));
}

#[test]
fn a_change_waits_for_a_held_lock_up_to_its_limit_and_then_answers_busy() {
    let scratch = Scratch::new("busy");
    let path = scratch.file("store.sealed");
    let mut sealed = two_slots(&path, b"before");
    let before = fs::read(&path).expect("read");
    let held = Lock::acquire(&path, Duration::ZERO).expect("the lock is free");

    let limit = Duration::from_millis(150);
    sealed.set_lock_timeout(limit);
    let started = Instant::now();
    assert!(matches!(sealed.write(b"after"), Err(Error::Busy)));
    assert!(started.elapsed() >= limit, "it waited for the whole limit");
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "and not for ever"
    );
    assert!(matches!(sealed.add_password("p", b"q"), Err(Error::Busy)));
    assert_eq!(
        fs::read(&path).expect("read"),
        before,
        "nothing was written"
    );

    drop(held);
    sealed
        .write(b"after")
        .expect("written once the lock is free");
    assert_eq!(sealed.read().expect("read").as_slice(), b"after");
}

#[test]
fn a_lock_let_go_while_a_writer_waits_lets_it_through() {
    let scratch = Scratch::new("wait");
    let path = scratch.file("store.sealed");
    let mut sealed = two_slots(&path, b"before");
    let held = Lock::acquire(&path, Duration::ZERO).expect("the lock is free");
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(100));
            drop(held);
        });
        sealed.set_lock_timeout(Duration::from_secs(20));
        sealed
            .write(b"after")
            .expect("written when the lock is let go");
    });
}

#[test]
fn making_a_file_waits_for_the_lock_too_and_makes_nothing_when_it_gives_up() {
    let scratch = Scratch::new("create-busy");
    let path = scratch.file("store.sealed");
    let held = Lock::acquire(&path, Duration::ZERO).expect("the lock is free");
    let made = create_within(
        &path,
        NewSlot::password("passphrase", PASSWORD),
        Duration::from_millis(50),
    );
    assert!(matches!(made, Err(Error::Busy)));
    assert!(!path.exists());
    drop(held);
}
