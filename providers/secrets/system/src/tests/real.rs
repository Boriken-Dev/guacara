//! The system's real store, only when asked for: `GUACARA_TEST_REAL_STORE=1` and `--ignored`. It uses a service name
//! of its own, made at random, and takes every entry it made away, also when it fails.

use alloc::sync::Arc;
use core::hash::BuildHasher;
use std::collections::hash_map::RandomState;

use guacara_api::testing::NoHost;
use guacara_api::{
    Answer, Field, Listing, LockState, Looking, Outcome, Read, Reading, Removing, SecretProvider,
    Stating, Writing, Written,
};

use crate::System;
use crate::keep::{Keep, SAFE};
use crate::real::Real;
use crate::vault::Vault;

/// Takes what the test made out of the store when it drops.
struct Cleanup {
    keep: Keep,
    ids: Vec<String>,
    dir: std::path::PathBuf,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for id in &self.ids {
            if let Ok(Some(head)) = self.keep.head(id) {
                let _ = self.keep.erase(id, head);
            }
        }
        let _ = self.keep.forget_counter();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
#[ignore = "uses the system's real credential store: set GUACARA_TEST_REAL_STORE=1 and pass --ignored"]
fn the_real_store_writes_reads_lists_and_removes_an_item_across_chunks() {
    assert_eq!(
        std::env::var("GUACARA_TEST_REAL_STORE").as_deref(),
        Ok("1"),
        "GUACARA_TEST_REAL_STORE=1 says this may use the system's real store"
    );
    let service = format!(
        "guacara-test-{:016x}",
        RandomState::new().hash_one(std::process::id())
    );
    let escaped = percent_encoding::utf8_percent_encode(&service, SAFE).to_string();
    let dir = std::env::temp_dir().join(format!("guacara-real-test-{escaped}"));
    let real = Arc::new(Real::new(&escaped));
    let keep = Keep::new(real.clone(), &dir, &service);
    let id = "real/one";
    let _cleanup = Cleanup {
        keep: keep.clone(),
        ids: vec![id.to_owned()],
        dir: dir.clone(),
    };
    let system = System { keep };

    let state = system.state(Stating::default(), &NoHost).expect("state");
    assert_eq!(state.state, LockState::Unlocked, "the store answers");

    // More than Credential Manager holds in one entry, so the item is in several.
    let blob = "z".repeat(7000);
    let mut request = Writing::default();
    request.item = Some(id.to_owned());
    request.title = Some("Real store test".to_owned());
    request.fields = vec![
        Field::new("password", "real-store-secret"),
        Field::new("blob", blob.as_str()),
    ];
    let written =
        Written::from_answer(&system.write(request, &NoHost).expect("write")).expect("Written");
    assert_eq!(written.outcome, Outcome::Done);
    let revision = written.revision.expect("a revision");

    let mut ask = Reading::default();
    ask.item = id.to_owned();
    ask.fields = vec!["password".to_owned(), "blob".to_owned()];
    let read = Read::from_answer(&system.read(ask, &NoHost).expect("read")).expect("Read");
    assert_eq!(read.outcome, Outcome::Done);
    assert_eq!(read.fields[0].value.expose(), "real-store-secret");
    assert_eq!(read.fields[1].value.expose(), blob.as_str());
    assert_eq!(read.revision.as_deref(), Some(revision.as_str()));

    let mut looking = Looking::default();
    looking.item = id.to_owned();
    let looked = system.look(looking, &NoHost).expect("look");
    assert_eq!(
        looked.item.expect("the item").title.as_deref(),
        Some("Real store test")
    );

    if system.describe().expect("describes").can_list {
        assert!(!real.users().expect("the store lists").is_empty());
        let listed = system.list(Listing::default(), &NoHost).expect("list");
        let ids: Vec<_> = listed.items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(
            ids,
            [id],
            "only the entry this test made is under its service"
        );
    }

    let mut again = Writing::default();
    again.item = Some(id.to_owned());
    again.expect = Some(revision.clone());
    again.fields = vec![Field::new("password", "changed")];
    let rewritten =
        Written::from_answer(&system.write(again, &NoHost).expect("write")).expect("Written");
    assert_eq!(rewritten.outcome, Outcome::Done);

    let mut stale = Removing::default();
    stale.item = id.to_owned();
    stale.expect = Some(revision);
    assert_eq!(
        system.remove(stale, &NoHost).expect("remove").outcome,
        Outcome::Conflict
    );

    let mut remove = Removing::default();
    remove.item = id.to_owned();
    assert_eq!(
        system.remove(remove, &NoHost).expect("remove").outcome,
        Outcome::Done
    );
    let mut ask = Reading::default();
    ask.item = id.to_owned();
    let gone = Read::from_answer(&system.read(ask, &NoHost).expect("read")).expect("Read");
    assert_eq!(gone.outcome, Outcome::Missing);

    // The last item is gone, so nothing is left under the service, the revision counter included.
    if real.can_list() {
        let left = real.users().expect("the store lists");
        assert!(left.is_empty(), "entries left under the service: {left:?}");
    }
    let counter = real.get("n/revision").expect("the store answers");
    assert!(counter.is_none(), "the revision counter is left behind");
}
