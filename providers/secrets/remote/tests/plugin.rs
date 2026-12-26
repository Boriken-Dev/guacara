//! The plugin library, loaded as a host loads it.

use std::path::PathBuf;

use guacara_api::guatiao::library::Registry;
use guacara_api::guatiao::{Map, Value};
use guacara_api::{Outcome, SecretProvider, Stating, testing::NoHost};

/// The library cargo built for the plugin crate, beside the test binary.
fn library() -> PathBuf {
    let file = format!(
        "{}guacara_secrets_remote_plugin{}",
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

fn settings(key: &str) -> Value {
    let mut map = Map::new();
    map.set(key, "127.0.0.1:1");
    map.set("peer", format!("sha256:{}", "0".repeat(64)));
    let own = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("remote-plugin-identity.pem");
    map.set("identity", own.display().to_string());
    map.into()
}

#[test]
fn the_library_loaded_from_a_file_offers_the_provider_which_says_who_is_not_there() {
    let mut registry = Registry::new("guacara-secrets-remote-tests", "0");
    registry.load_file(&library()).expect("the library loads");
    let offer = registry
        .offer::<dyn SecretProvider>("remote")
        .expect("offered")
        .expect("the table fits");
    assert!(offer.instantiate(&settings("adress")).is_err());
    let remote = offer.instantiate(&settings("address")).expect("built");
    assert!(remote.describe().unwrap().relays);
    assert!(
        remote
            .state(Stating::default(), &NoHost)
            .unwrap()
            .state
            .is_unlocked()
    );
    let looked = remote.look(Default::default(), &NoHost).unwrap();
    assert_eq!(looked.outcome, Outcome::Unreachable);
}
