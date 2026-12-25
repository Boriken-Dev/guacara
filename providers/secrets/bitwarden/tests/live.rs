//! Against a real `bw` and a real vault. Ignored unless asked for:
//! `GUACARA_TEST_BW_PASSWORD=... GUACARA_TEST_BW_ITEM=<id> cargo test -p guacara-secrets-bitwarden --test live -- --ignored`.
//!
//! The CLI must be logged in already. The master password and the item are read from the environment; nothing is
//! printed. Give the test its own state directory with `GUACARA_TEST_BW_DATA_DIR` to leave a person's CLI alone.
#![allow(
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

use std::process::Command;

use guacara_api::error::internal;
use guacara_api::guatiao::Secret;
use guacara_api::guatiao::Value;
use guacara_api::guatiao::library::ProviderError;
use guacara_api::{
    Answer, Caller, Host, LockState, Outcome, Ran, Read, Reading, Run, SecretProvider, Stating,
    Unlocked, Unlocking,
};
use guacara_secrets_bitwarden::{Bitwarden, BitwardenSettings};

/// Runs a program to its end, with no time limit: enough for one test a person starts by hand.
struct Plain;

impl Host for Plain {
    fn run(&self, run: Run) -> Result<Value, ProviderError> {
        let mut command = Command::new(&run.program);
        command.args(&run.args);
        for var in &run.env {
            command.env(&var.name, var.value.expose());
        }
        for name in &run.remove_env {
            command.env_remove(name);
        }
        let output = command
            .output()
            .map_err(|_| internal("the program did not start"))?;
        let mut ran = Ran::default();
        ran.status = output.status.code();
        ran.output = Secret::new(String::from_utf8_lossy(&output.stdout).into_owned());
        ran.error = Secret::new(String::from_utf8_lossy(&output.stderr).into_owned());
        ran.to_answer()
    }
}

#[test]
#[ignore = "needs a logged-in bw and a vault; see the module documentation"]
fn a_real_vault_unlocks_and_reads_an_item() {
    let (Ok(password), Ok(item)) = (
        std::env::var("GUACARA_TEST_BW_PASSWORD"),
        std::env::var("GUACARA_TEST_BW_ITEM"),
    ) else {
        panic!("set GUACARA_TEST_BW_PASSWORD and GUACARA_TEST_BW_ITEM");
    };
    let mut settings = BitwardenSettings::default();
    settings.data_dir = std::env::var("GUACARA_TEST_BW_DATA_DIR").ok();
    let provider = Bitwarden::try_from(settings).expect("settings");
    let caller = Caller::new("live-test");

    let mut unlock = Unlocking::default();
    unlock.secret = Some(Secret::new(password));
    unlock.caller = caller.clone();
    let done = Unlocked::from_answer(&provider.unlock(unlock, &Plain).expect("answers"))
        .expect("Unlocked");
    assert_eq!(done.outcome, Outcome::Done);
    let lock = provider
        .state(Stating::new(caller.clone()), &Plain)
        .expect("state");
    assert_eq!(lock.state, LockState::Unlocked);

    let mut request = Reading::default();
    request.item = item;
    request.caller = caller;
    let read = Read::from_answer(&provider.read(request, &Plain).expect("answers")).expect("Read");
    assert_eq!(read.outcome, Outcome::Done);
}
