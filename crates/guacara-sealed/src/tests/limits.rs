//! What opening and unlocking may cost, and how a writer waits for another.

use super::{CHEAP, KEY, PASSWORD, Scratch, open_cheap, two_slots};
use crate::error::Error;
use crate::format::{self, Body, Cost, Header, Payload, Slot};
use crate::sealed::{CEILING, DEFAULT_COST, SlotKind};
use std::fs;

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
