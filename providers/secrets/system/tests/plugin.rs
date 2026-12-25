//! The plugin library, loaded as a host loads it, and the variable a host's test harness sets to keep the real store
//! closed.

use std::path::PathBuf;
use std::process::Command;

use guacara_api::Answer;
use guacara_api::guatiao::Map;
use guacara_api::guatiao::library::{Instance, Registry};
use guacara_api::testing::NoHost;
use guacara_api::{LockState, Outcome, Read, Reading, SecretProvider, Stating};
use guacara_secrets_system::NO_REAL_STORE;

/// The library cargo built for the plugin crate: beside the test binary, or where cargo keeps a dependency's own
/// build (`build/<package>/<hash>/out/`) when only this package is tested. The newest one is taken.
fn library() -> PathBuf {
    let file = format!(
        "{}guacara_secrets_system_plugin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    let exe = std::env::current_exe().expect("the test binary");
    let mut found: Vec<PathBuf> = Vec::new();
    for dir in exe.ancestors().skip(1) {
        found.push(dir.join(&file));
        found.push(dir.join("deps").join(&file));
        let own = dir.join("build").join("guacara-secrets-system-plugin");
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
    let mut registry = Registry::new("guacara-secrets-system-tests", "0");
    registry.load_file(&library()).expect("the library loads");
    let built = {
        let offer = registry
            .offers::<dyn SecretProvider>()
            .into_iter()
            .find(|offer| offer.id() == "system")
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
    map.set("service", "guacara-plugin-test");
    let (_registry, instance) = instance(&map).expect("the settings fit the schema");
    let info = instance.describe().expect("describes");
    assert_eq!(info.title, "System store");
    assert!(info.can_look && info.can_write && !info.can_lock && !info.can_act);
}

#[test]
fn settings_that_the_schema_refuses_never_reach_the_provider() {
    let mut map = Map::new();
    map.set("servise", "x");
    assert!(instance(&map).is_err());
}

/// What the child process runs with the variable set: it does nothing when the variable is not.
#[test]
fn refused_when_the_variable_is_set() {
    if std::env::var(NO_REAL_STORE).as_deref() != Ok("1") {
        return;
    }
    let mut map = Map::new();
    map.set("service", "guacara-plugin-refused");
    let (_registry, instance) = instance(&map).expect("built");
    let state = instance
        .state(Stating::default(), &NoHost)
        .expect("state answers");
    assert_eq!(state.state, LockState::Unavailable);
    assert!(state.why.as_deref().unwrap_or("").contains(NO_REAL_STORE));
    let mut request = Reading::default();
    request.item = "anything".to_owned();
    let read = Read::from_answer(&instance.read(request, &NoHost).expect("answers")).expect("Read");
    assert_eq!(read.outcome, Outcome::Unavailable);
    assert!(read.why.as_deref().unwrap_or("").contains(NO_REAL_STORE));
}

#[test]
fn a_host_that_sets_the_variable_keeps_the_real_store_closed() {
    let exe = std::env::current_exe().expect("the test binary");
    let output = Command::new(exe)
        .args([
            "--exact",
            "refused_when_the_variable_is_set",
            "--test-threads=1",
        ])
        .env(NO_REAL_STORE, "1")
        .output()
        .expect("the test binary runs");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("1 passed"), "the child ran the test: {said}");
}
