//! A credential the host's own environment holds is never the one `bw` runs with.
#![allow(
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

mod support;

use guacara_api::Outcome;
use guacara_api::guatiao::Secret;
use support::*;

const AMBIENT: &str = "ambient-session-0451";

#[test]
fn an_inherited_session_is_removed_from_every_call() {
    let (p, bw) = locked();
    state(&p, &bw);
    assert_eq!(read(&p, &bw, FORGE, &["password"]).outcome, Outcome::Locked);
    assert!(bw.sessions().iter().all(|session| session != AMBIENT));
    for names in bw.names() {
        assert!(
            !names.iter().any(|name| name == "BW_SESSION"),
            "no session reaches a call that has none: {names:?}"
        );
        assert!(
            !names
                .iter()
                .any(|name| name == "BW_PASSWORD" || name == "BW_CLIENTID")
        );
    }
}

#[test]
fn a_call_carries_only_the_credentials_it_names() {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    let p = build(s);
    let bw = FakeBw::new(None, true);
    assert_eq!(read(&p, &bw, FORGE, &["password"]).outcome, Outcome::Done);
    assert!(!bw.carried().iter().any(|value| value == AMBIENT));
    assert!(
        bw.sessions()
            .iter()
            .all(|session| session.starts_with("issued-session"))
    );
}
