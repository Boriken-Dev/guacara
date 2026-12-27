//! The plugin library, loaded as a host loads it.
#![allow(
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

use std::path::PathBuf;

mod support;

use guacara_api::SecretProvider;
use guacara_api::guatiao::Map;
use guacara_api::guatiao::library::{Instance, Registry};

/// The library cargo built for the plugin crate, found as `guacara_api::testing::plugin_library` does.
fn library() -> PathBuf {
    guacara_api::testing::plugin_library("guacara-secrets-bitwarden-plugin")
}

/// The instance the settings build through the loaded library, with the registry that keeps the library mapped.
fn instance(settings: &Map) -> Result<(Registry, Instance<dyn SecretProvider>), ()> {
    let mut registry = Registry::new("guacara-secrets-bitwarden-tests", "0");
    registry.load_file(&library()).expect("the library loads");
    let built = {
        let offer = registry
            .offers::<dyn SecretProvider>()
            .into_iter()
            .find(|offer| offer.id() == "bitwarden")
            .expect("the provider is offered");
        offer
            .instantiate(&settings.clone().into())
            .map_err(|_| ())?
    };
    Ok((registry, built))
}

#[test]
fn the_library_loaded_from_a_file_describes_its_provider_through_the_kinds_table() {
    let mut map = Map::new();
    map.set("server", "https://vault.example.test");
    map.set("email", "alice@example.test");
    let (_registry, instance) = instance(&map).expect("the settings fit the schema");
    let info = instance.describe().expect("describes");
    assert_eq!(info.title, "Bitwarden");
    assert!(info.can_look && info.can_list && info.can_lock && !info.can_write && !info.can_act);
}

#[test]
fn settings_that_the_schema_refuses_never_reach_the_provider() {
    for key in ["progam", "program", "session", "data_dir"] {
        let mut map = Map::new();
        map.set(key, "x");
        assert!(instance(&map).is_err(), "{key}");
    }
}

#[test]
fn a_provider_loaded_from_the_library_unlocks_and_reads_through_the_hosts_fetch() {
    use guacara_api::guatiao::Secret;
    use guacara_api::{Answer, Caller, Read, Reading, Unlocked, Unlocking};
    use support::{DEVICE, EMAIL, FORGE, ITEM_PASSWORD, MASTER, SERVER, Server};

    let mut map = Map::new();
    map.set("server", SERVER);
    map.set("email", EMAIL);
    map.set("device_id", DEVICE);
    let (_registry, instance) = instance(&map).expect("the settings fit");
    let server = Server::new();
    let mut unlock = Unlocking::default();
    unlock.secret = Some(Secret::new(MASTER.to_owned()));
    unlock.caller = Caller::new("plugin-test");
    let done = Unlocked::from_answer(&instance.unlock(unlock, &server).expect("answers"))
        .expect("Unlocked");
    assert!(done.outcome.is_done());
    let mut request = Reading::default();
    request.item = FORGE.to_owned();
    request.fields = vec!["password".to_owned()];
    let read = Read::from_answer(&instance.read(request, &server).expect("answers")).expect("Read");
    assert_eq!(read.fields[0].value.expose(), ITEM_PASSWORD);
}

#[test]
fn a_kept_password_is_bound_to_where_it_is_sent() {
    use guacara_api::guatiao::schema::{SchemaRef, UnredactError, inline_refs, unredact};
    use guacara_api::guatiao::{Schema, Value};

    let schema =
        inline_refs(&guacara_secrets_bitwarden::BitwardenSettings::schema().expect("a schema"))
            .expect("a schema");
    let reader = SchemaRef::new(&schema).expect("a schema");
    let mut kept = Map::new();
    kept.set("server", "https://vault.example.test");
    kept.set("password", "kept-marker");
    for (key, value) in [
        ("server", Value::from("https://other.example.test")),
        ("identity_url", Value::from("https://other.example.test")),
        ("api_url", Value::from("https://other.example.test")),
        ("allow_http", Value::from(true)),
    ] {
        let mut form = kept.clone();
        form.set("password", "held");
        form.set(key, value);
        let refused = unredact(reader, &form.into(), &kept.clone().into(), "held");
        let Err(UnredactError::Refused(bound)) = refused else {
            panic!("{key} takes the password along");
        };
        assert_eq!(bound[0].by.as_deref(), Some(key));
    }
}
