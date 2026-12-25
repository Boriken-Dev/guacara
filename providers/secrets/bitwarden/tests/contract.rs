//! The contract suite every provider passes, against the stand-in for `bw`.
#![allow(
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

mod support;

use guacara_api::guatiao::Secret;
use guacara_api::testing::{Setup, suite};
use support::*;

#[test]
fn the_provider_passes_the_suite_over_a_locked_vault() {
    let (p, bw) = locked();
    let hosted = Hosted { inner: &p, bw: &bw };
    suite::run_all(&hosted, &Setup::new().with_password(MASTER));
}

#[test]
fn the_provider_passes_the_suite_with_a_configured_password() {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    let p = build(s);
    let bw = FakeBw::new(None, true);
    let hosted = Hosted { inner: &p, bw: &bw };
    suite::run_all(&hosted, &Setup::new().with_password(MASTER));
}
