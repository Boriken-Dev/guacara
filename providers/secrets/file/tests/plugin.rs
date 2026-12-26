//! The plugin library, loaded as a host loads it and run through the kind's table.

mod support;

use std::path::PathBuf;

use guacara_api::guatiao::library::Registry;
use guacara_api::guatiao::{Map, ToValue};
use guacara_api::testing::{NoHost, Setup, suite};
use guacara_api::{Acted, Acting, Answer, Outcome, SecretProvider};
use guacara_secrets_file::{FileSettings, SET_UP};

use support::{PASSWORD, SAFE_ACTION, Scratch, map, same_password};

/// The library cargo built for the plugin crate, found as `guacara_api::testing::plugin_library` does.
fn library() -> PathBuf {
    guacara_api::testing::plugin_library("guacara-secrets-file-plugin")
}

#[test]
fn the_library_loaded_from_a_file_passes_the_suite_through_the_kinds_table() {
    let mut registry = Registry::new("guacara-secrets-file-tests", "0");
    registry.load_file(&library()).expect("the library loads");
    let offer = registry
        .offers::<dyn SecretProvider>()
        .into_iter()
        .find(|offer| offer.id() == "file")
        .expect("the provider is offered");

    let scratch = Scratch::new("plugin");
    let mut settings = FileSettings::new(scratch.file());
    settings.create = true;
    let instance = offer
        .instantiate(&settings.to_value().expect("a value"))
        .expect("the settings fit the schema");
    let mut set_up = Acting::default();
    set_up.action = SET_UP.to_owned();
    set_up.input = Some(map(&[("password", PASSWORD)]));
    let acted =
        Acted::from_answer(&instance.act(set_up, &NoHost).expect("answers")).expect("an Acted");
    assert_eq!(acted.outcome, Outcome::Done);

    let setup = Setup::new()
        .with_places(true)
        .with_password(PASSWORD)
        .with_provider_action(SAFE_ACTION, Some(same_password()));
    suite::run_all(&*instance, &setup);
}

#[test]
fn settings_that_the_schema_refuses_never_reach_the_provider() {
    let mut registry = Registry::new("guacara-secrets-file-tests", "0");
    registry.load_file(&library()).expect("the library loads");
    let offer = registry
        .offer::<dyn SecretProvider>("file")
        .expect("offered")
        .expect("the table fits");
    let mut misspelt = Map::new();
    misspelt.set("path", "x.sealed");
    misspelt.set("crate", true);
    assert!(offer.instantiate(&misspelt.into()).is_err());
    assert!(
        offer.instantiate(&Map::new().into()).is_err(),
        "path is required"
    );
}
