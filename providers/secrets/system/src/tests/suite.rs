//! The contract suite every provider passes, run against the provider over an in-memory store.

use guacara_api::testing::{Setup, suite};

use super::Rig;

#[test]
fn a_store_that_lists_passes_the_suite() {
    let rig = Rig::new(true);
    suite::run_all(&rig.system, &Setup::new());
}

#[test]
fn a_store_that_cannot_list_passes_the_suite() {
    let rig = Rig::new(false);
    suite::run_all(&rig.system, &Setup::new());
}

#[test]
fn the_suite_leaves_no_item_behind() {
    let rig = Rig::new(true);
    suite::run_all(&rig.system, &Setup::new());
    let left: Vec<String> = rig
        .double
        .names()
        .into_iter()
        .filter(|name| name.starts_with("h/") || name.starts_with("c/"))
        .collect();
    assert!(left.is_empty(), "entries left behind: {left:?}");
}
