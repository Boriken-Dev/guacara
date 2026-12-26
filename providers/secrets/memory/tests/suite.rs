//! The contract suite every provider passes, run against the library itself.

use guacara_api::guatiao::{Map, Value};
use guacara_api::testing::{Setup, suite};
use guacara_secrets_memory::{Memory, MemorySettings, SET_PASSWORD, SeedField, SeedItem};

fn lendable() -> SeedItem {
    SeedItem {
        id: "vault/admin".to_owned(),
        title: Some("Admin account".to_owned()),
        lendable: true,
        fields: vec![SeedField {
            name: "password".to_owned(),
            value: "seed-secret".to_owned().into(),
            ..SeedField::default()
        }],
        ..SeedItem::default()
    }
}

fn new_password(password: &str) -> Value {
    let mut map = Map::new();
    map.set("password", password);
    Value::from(map)
}

#[test]
fn an_open_instance_passes_the_suite() {
    suite::run_all(&Memory::new(), &Setup::new().with_places(true));
}

#[test]
fn an_open_instance_with_a_lendable_item_passes_the_suite() {
    let settings = MemorySettings {
        items: vec![lendable()],
        ..MemorySettings::default()
    };
    let memory = Memory::try_from(settings).expect("built");
    suite::run_all(
        &memory,
        &Setup::new().with_places(true).with_lendable("vault/admin"),
    );
}

#[test]
fn an_instance_whose_leases_are_not_exclusive_passes_the_suite() {
    let settings = MemorySettings {
        items: vec![lendable()],
        exclusive_leases: false,
        ..MemorySettings::default()
    };
    let memory = Memory::try_from(settings).expect("built");
    suite::run_all(
        &memory,
        &Setup::new()
            .with_places(true)
            .with_lendable("vault/admin")
            .with_exclusive_leases(false),
    );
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
            .with_places(true)
            .with_password("open sesame")
            .with_lendable("vault/admin")
            .with_provider_action(SET_PASSWORD, Some(new_password("open sesame"))),
    );
}

#[test]
fn a_locked_instance_with_no_lendable_item_passes_the_suite() {
    let settings = MemorySettings {
        password: Some("open sesame".to_owned().into()),
        ..MemorySettings::default()
    };
    let memory = Memory::try_from(settings).expect("built");
    suite::run_all(
        &memory,
        &Setup::new().with_places(true).with_password("open sesame"),
    );
}
