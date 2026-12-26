//! The contract suite every provider passes, against the stand-in server.
#![allow(
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

mod support;

use std::sync::Arc;

use guacara_api::guatiao::Secret;
use guacara_api::testing::{Setup, suite};
use support::*;

#[test]
fn the_provider_passes_the_suite_over_a_locked_vault() {
    let (p, server) = locked();
    suite::run_all(
        &p,
        &Setup::new()
            .with_password(MASTER)
            .with_places(false)
            .with_host(Arc::new(server)),
    );
}

#[test]
fn the_provider_passes_the_suite_with_a_configured_password() {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    let p = build(s);
    suite::run_all(
        &p,
        &Setup::new()
            .with_password(MASTER)
            .with_places(false)
            .with_host(Arc::new(Server::new())),
    );
}

#[test]
fn the_provider_passes_the_suite_with_an_api_key() {
    let mut s = settings();
    s.client_id = Some(CLIENT_ID.to_owned());
    s.client_secret = Some(Secret::new(CLIENT_SECRET.to_owned()));
    let p = build(s);
    suite::run_all(
        &p,
        &Setup::new()
            .with_password(MASTER)
            .with_places(false)
            .with_host(Arc::new(Server::new())),
    );
}
