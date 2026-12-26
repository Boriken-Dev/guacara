//! The Bitwarden provider against a real server, through the default host's network. Ignored unless asked for:
//!
//! ```text
//! GUACARA_TEST_BW_SERVER=https://vault.bitwarden.com GUACARA_TEST_BW_EMAIL=... GUACARA_TEST_BW_PASSWORD=... \
//! GUACARA_TEST_BW_CLIENT_ID=user.... GUACARA_TEST_BW_CLIENT_SECRET=... GUACARA_TEST_BW_ITEM=<id> \
//! cargo test -p guacara --features bitwarden --test bitwarden_live -- --ignored
//! ```
//!
//! The API key logs in (so two-step login does not stop the test); the master password unlocks. Nothing is printed.
#![allow(clippy::field_reassign_with_default)]

use guacara::ProcessHost;
use guacara::guacara_api::guatiao::Secret;
use guacara::guacara_api::{
    Answer, Caller, LockState, Outcome, Read, Reading, SecretProvider, Stating, Unlocked, Unlocking,
};
use guacara_secrets_bitwarden::{Bitwarden, BitwardenSettings};

fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

#[test]
#[ignore = "needs a real Bitwarden account; see the module documentation"]
fn a_real_vault_logs_in_unlocks_and_reads_an_item() {
    let mut settings = BitwardenSettings::default();
    settings.server = Some(var("GUACARA_TEST_BW_SERVER"));
    settings.email = Some(var("GUACARA_TEST_BW_EMAIL"));
    settings.client_id = Some(var("GUACARA_TEST_BW_CLIENT_ID"));
    settings.client_secret = Some(Secret::new(var("GUACARA_TEST_BW_CLIENT_SECRET")));
    let provider = Bitwarden::try_from(settings).expect("settings");
    let caller = Caller::new("live-test");

    let mut unlock = Unlocking::default();
    unlock.secret = Some(Secret::new(var("GUACARA_TEST_BW_PASSWORD")));
    unlock.caller = caller.clone();
    let done = Unlocked::from_answer(&provider.unlock(unlock, &ProcessHost).expect("answers"))
        .expect("Unlocked");
    assert_eq!(done.outcome, Outcome::Done, "{:?}", done.why);
    let lock = provider
        .state(Stating::new(caller.clone()), &ProcessHost)
        .expect("state");
    assert_eq!(lock.state, LockState::Unlocked);

    let mut request = Reading::default();
    request.item = var("GUACARA_TEST_BW_ITEM");
    request.caller = caller;
    let read =
        Read::from_answer(&provider.read(request, &ProcessHost).expect("answers")).expect("Read");
    assert_eq!(read.outcome, Outcome::Done, "{:?}", read.why);
    assert!(!read.fields.is_empty());
}
