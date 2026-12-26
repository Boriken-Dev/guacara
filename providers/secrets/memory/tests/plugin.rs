//! The plugin library, loaded as a host loads it and run through the kind's table.

use std::path::PathBuf;

use guacara_api::SecretProvider;
use guacara_api::guatiao::ToValue;
use guacara_api::guatiao::library::Registry;
use guacara_api::testing::{Setup, suite};
use guacara_secrets_memory::{MemorySettings, SeedField, SeedItem};

/// The library cargo built for the plugin crate, beside the test binary.
fn library() -> PathBuf {
    let file = format!(
        "{}guacara_secrets_memory_plugin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    let exe = std::env::current_exe().expect("the test binary");
    exe.ancestors()
        .skip(1)
        .flat_map(|dir| [dir.join(&file), dir.join("deps").join(&file)])
        .find(|path| path.is_file())
        .expect("the plugin library is built: build the workspace in this profile")
}

#[test]
fn the_library_loaded_from_a_file_passes_the_suite_through_the_kinds_table() {
    let mut registry = Registry::new("guacara-secrets-memory-tests", "0");
    registry.load_file(&library()).expect("the library loads");
    let offer = registry
        .offers::<dyn SecretProvider>()
        .into_iter()
        .find(|offer| offer.id() == "guacara_secrets_memory")
        .expect("the provider is offered");

    let settings = MemorySettings {
        password: Some("open sesame".to_owned().into()),
        items: vec![SeedItem {
            id: "vault/admin".to_owned(),
            lendable: true,
            fields: vec![SeedField {
                name: "password".to_owned(),
                value: "seed-secret".to_owned().into(),
                ..SeedField::default()
            }],
            ..SeedItem::default()
        }],
        ..MemorySettings::default()
    };
    let instance = offer
        .instantiate(&settings.to_value().expect("a value"))
        .expect("the settings fit the schema");
    let setup = Setup::new()
        .with_places(true)
        .with_password("open sesame")
        .with_lendable("vault/admin")
        .with_provider_action(
            guacara_secrets_memory::SET_PASSWORD,
            Some(guacara_api::guatiao::Value::from({
                let mut map = guacara_api::guatiao::Map::new();
                map.set("password", "open sesame");
                map
            })),
        );
    suite::run_all(&*instance, &setup);
}

#[test]
fn settings_that_the_schema_refuses_never_reach_the_provider() {
    let mut registry = Registry::new("guacara-secrets-memory-tests", "0");
    registry.load_file(&library()).expect("the library loads");
    let offer = registry
        .offer::<dyn SecretProvider>("guacara_secrets_memory")
        .expect("offered")
        .expect("the table fits");
    let mut map = guacara_api::guatiao::Map::new();
    map.set("pasword", "x");
    assert!(offer.instantiate(&map.into()).is_err());
}
