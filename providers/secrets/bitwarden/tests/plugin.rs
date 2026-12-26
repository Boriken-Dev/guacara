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

/// The library cargo built for the plugin crate: beside the test binary, or where cargo keeps a dependency's own
/// build (`build/<package>/<hash>/out/`) when only this package is tested. The newest one is taken.
fn library() -> PathBuf {
    let file = format!(
        "{}guacara_secrets_bitwarden_plugin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    let exe = std::env::current_exe().expect("the test binary");
    let mut found: Vec<PathBuf> = Vec::new();
    for dir in exe.ancestors().skip(1) {
        found.push(dir.join(&file));
        found.push(dir.join("deps").join(&file));
        let own = dir.join("build").join("guacara-secrets-bitwarden-plugin");
        for hash in std::fs::read_dir(own).into_iter().flatten().flatten() {
            found.push(hash.path().join("out").join(&file));
        }
    }
    found
        .into_iter()
        .filter(|path| path.is_file())
        .max_by_key(|path| {
            std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .ok()
        })
        .expect("the plugin library is built: build the workspace in this profile")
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
