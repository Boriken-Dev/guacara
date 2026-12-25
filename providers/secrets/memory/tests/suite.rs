//! The contract suite every provider passes, run against the library itself.

use guacara_api::testing::{Setup, suite};
use guacara_secrets_memory::{Memory, MemorySettings, SeedField, SeedItem};

fn lendable() -> SeedItem {
    SeedItem {
        id: "vault/admin".to_owned(),
        title: Some("Admin account".to_owned()),
        lendable: true,
        fields: vec![SeedField {
            name: "password".to_owned(),
            value: "seed-secret".to_owned().into(),
            secret: true,
        }],
        ..SeedItem::default()
    }
}

#[test]
fn an_open_instance_passes_the_suite() {
    suite::run_all(&Memory::new(), &Setup::new());
}

#[test]
fn an_open_instance_with_a_lendable_item_passes_the_suite() {
    let settings = MemorySettings {
        items: vec![lendable()],
        ..MemorySettings::default()
    };
    let memory = Memory::try_from(settings).expect("built");
    suite::run_all(&memory, &Setup::new().with_lendable("vault/admin"));
}

#[test]
fn a_locked_instance_passes_the_suite() {
    let settings = MemorySettings {
        password: Some("open sesame".to_owned().into()),
        items: vec![lendable()],
        ..MemorySettings::default()
    };
    let memory = Memory::try_from(settings).expect("built");
    suite::run_all(
        &memory,
        &Setup::new()
            .with_password("open sesame")
            .with_lendable("vault/admin"),
    );
}
