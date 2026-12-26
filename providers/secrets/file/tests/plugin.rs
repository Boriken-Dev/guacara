//! The plugin library, loaded as a host loads it and run through the kind's table.

mod support;

use std::path::PathBuf;

use guacara_api::guatiao::library::Registry;
use guacara_api::guatiao::{Map, ToValue};
use guacara_api::testing::{NoHost, Setup, suite};
use guacara_api::{Acted, Acting, Answer, Outcome, SecretProvider};
use guacara_secrets_file::{FileSettings, SET_UP};

use support::{PASSWORD, SAFE_ACTION, Scratch, map, same_password};

/// The library cargo built for the plugin crate: beside the test binary, or, where cargo keeps each package's output
/// in its own `build/<package>/<hash>/out` directory, the newest one there.
fn library() -> PathBuf {
    let file = format!(
        "{}guacara_secrets_file_plugin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    let exe = std::env::current_exe().expect("the test binary");
    let mut found: Vec<PathBuf> = Vec::new();
    for dir in exe.ancestors().skip(1) {
        found.extend([dir.join(&file), dir.join("deps").join(&file)]);
        if let Ok(hashes) = std::fs::read_dir(dir.join("build").join("guacara-secrets-file-plugin"))
        {
            found.extend(
                hashes
                    .flatten()
                    .map(|hash| hash.path().join("out").join(&file)),
            );
        }
    }
    found
        .into_iter()
        .filter(|path| path.is_file())
        .max_by_key(|path| path.metadata().and_then(|meta| meta.modified()).ok())
        .expect("the plugin library is built: build the workspace in this profile")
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
