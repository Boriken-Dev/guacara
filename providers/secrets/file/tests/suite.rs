//! The contract suite every provider passes, run against the library itself.

mod support;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use guacara_api::testing::{Setup, suite};
use guacara_secrets_file::{FileSettings, FileStore};

use support::{PASSWORD, SAFE_ACTION, Scratch, made, same_password};

fn setup() -> Setup {
    Setup::new()
        .with_places(true)
        .with_password(PASSWORD)
        .with_provider_action(SAFE_ACTION, Some(same_password()))
}

#[test]
fn an_instance_over_a_file_it_made_passes_the_suite() {
    let scratch = Scratch::new("suite");
    let store = made(&scratch.file());
    suite::run_all(&store, &setup());
}

#[test]
fn an_instance_that_opens_with_its_key_passes_the_suite() {
    let scratch = Scratch::new("suite-key");
    let path = scratch.file();
    drop(made(&path));
    let key = [0x5a; 32];
    let mut sealed = guacara_sealed::open(&path)
        .expect("opened")
        .unlock_password(PASSWORD.as_bytes())
        .expect("unlocked");
    sealed.add_key("another store", &key).expect("a key slot");
    drop(sealed);

    let mut settings = FileSettings::new(&path);
    settings.key = Some(STANDARD.encode(key).into());
    let store = FileStore::try_from(settings).expect("built");
    suite::run_all(&store, &setup());
}
