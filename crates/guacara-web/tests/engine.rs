//! The engine asked in JSON, with a page that reaches nothing.
#![cfg(not(target_family = "wasm"))]
#![allow(clippy::std_instead_of_alloc)]

use guacara_api::testing::NoHost;
use guacara_browser::{Outcome, Person, Refusal, Subject, Verdict};
use guacara_web::Engine;

struct Nobody;

impl Person for Nobody {
    fn ask(&self, _: Subject) -> Result<Verdict, Refusal> {
        Err(Refusal::new(Outcome::Refused, "nobody is there"))
    }
}

#[test]
fn what_is_asked_and_answered_is_json() {
    let mut engine = Engine::new(NoHost, Nobody);
    let providers = engine.ask(br#"{"op":"providers"}"#);
    assert!(
        providers.contains(r#""providers":[{"id":"#),
        "{}",
        *providers
    );
    println!("{}", *providers);
    assert!(
        engine
            .ask(br#"{"op":"state"}"#)
            .contains("no vault is set up")
    );
}

#[test]
fn a_question_that_cannot_be_read_is_not_quoted() {
    let mut engine = Engine::new(NoHost, Nobody);
    let answer = engine.ask(br#"{"op":"unlock","secret":["planted"]}"#);
    assert!(answer.contains("error"), "{}", *answer);
    assert!(!answer.contains("planted"), "{}", *answer);
}
