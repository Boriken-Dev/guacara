//! Writers at once: one at a time through the lock, and a write over a file another changed answers `Changed`.

use std::sync::Barrier;
use std::thread;

use super::{KEY, Scratch, open_cheap, two_slots};
use crate::error::Error;
use crate::sealed::Sealed;

fn holder(path: &std::path::Path) -> Sealed {
    open_cheap(path)
        .expect("opened")
        .unlock_key(&KEY)
        .expect("unlocked")
}

#[test]
fn a_write_over_a_file_another_wrote_answers_changed_until_it_is_read_again() {
    let scratch = Scratch::new("changed");
    let path = scratch.file("store.sealed");
    drop(two_slots(&path, b"start"));
    let (mut a, mut b) = (holder(&path), holder(&path));
    a.write(b"from a").expect("written");
    assert!(matches!(b.write(b"from b"), Err(Error::Changed)));
    assert!(
        matches!(b.add_password("p", b"q"), Err(Error::Changed)),
        "a header change is checked too"
    );
    assert_eq!(b.read().expect("read").as_slice(), b"from a");
    b.write(b"from b").expect("written after reading");
    assert!(matches!(a.remove_slot(1), Err(Error::Changed)));
}

#[test]
fn writers_at_once_leave_one_done_and_the_rest_changed() {
    let scratch = Scratch::new("at-once");
    let path = scratch.file("store.sealed");
    drop(two_slots(&path, b"start"));
    const WRITERS: usize = 8;
    let barrier = Barrier::new(WRITERS);
    let results: Vec<Result<(), Error>> = thread::scope(|scope| {
        let handles: Vec<_> = (0..WRITERS)
            .map(|n| {
                let mut sealed = holder(&path);
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    sealed.write(format!("writer {n}").as_bytes())
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("joined"))
            .collect()
    });
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert!(
        results
            .iter()
            .all(|result| matches!(result, Ok(()) | Err(Error::Changed)))
    );
    let read = holder(&path).read().expect("read");
    assert!(read.starts_with(b"writer "));
}

#[test]
fn writers_that_read_again_on_changed_lose_no_update() {
    let scratch = Scratch::new("no-loss");
    let path = scratch.file("store.sealed");
    drop(two_slots(&path, b""));
    const WRITERS: usize = 4;
    const EACH: usize = 10;
    thread::scope(|scope| {
        for n in 0..WRITERS {
            let path = &path;
            scope.spawn(move || {
                let mut sealed = holder(path);
                for at in 0..EACH {
                    loop {
                        let mut next = sealed.read().expect("read").to_vec();
                        next.extend_from_slice(format!("[{n}.{at}]").as_bytes());
                        match sealed.write(&next) {
                            Ok(()) => break,
                            Err(Error::Changed) => {}
                            Err(other) => panic!("a write failed: {other}"),
                        }
                    }
                }
            });
        }
    });
    let mut sealed = holder(&path);
    let all = String::from_utf8(sealed.read().expect("read").to_vec()).expect("text");
    for n in 0..WRITERS {
        for at in 0..EACH {
            assert!(
                all.contains(&format!("[{n}.{at}]")),
                "update {n}.{at} was lost"
            );
        }
    }
    assert_eq!(
        sealed.counter(),
        2 + u64::try_from(WRITERS * EACH).expect("fits")
    );
}
