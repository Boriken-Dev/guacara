//! What the memory provider does beyond the contract: its settings, its lending and its secrets.

use core::time::Duration;
use std::thread::sleep;

use guacara_api::guatiao::{FromValue, ToValue, Value};
use guacara_api::testing::NoHost;
use guacara_api::{
    Acted, Acting, Answer, Caller, LockState, Outcome, Read, Reading, SecretProvider, Unlocking,
};
use guacara_secrets_memory::{
    CHECK_IN, CHECK_OUT, CHECKED_OUT, Memory, MemorySettings, SeedField, SeedItem,
};

fn lent(seconds: u64) -> Memory {
    let item = SeedItem {
        id: "vault/admin".to_owned(),
        lendable: true,
        fields: vec![SeedField {
            name: "password".to_owned(),
            value: "seed-secret".to_owned().into(),
            secret: true,
        }],
        ..SeedItem::default()
    };
    let settings = MemorySettings {
        items: vec![item],
        lend_seconds: seconds,
        ..MemorySettings::default()
    };
    Memory::try_from(settings).expect("built")
}

fn act(memory: &Memory, who: &str, action: &str) -> Acted {
    let mut request = Acting::default();
    request.item = "vault/admin".to_owned();
    request.action = action.to_owned();
    request.caller = Caller::new(who);
    Acted::from_answer(&memory.act(request, &NoHost).expect("answers")).expect("an Acted")
}

#[test]
fn a_second_check_out_by_another_caller_waits() {
    let memory = lent(3600);
    let first = act(&memory, "alice", CHECK_OUT);
    assert_eq!(first.outcome, Outcome::Done);
    let item = first.item.expect("the item");
    assert_eq!(item.status.as_deref(), Some(CHECKED_OUT));
    assert!(
        item.status_ends_in
            .is_some_and(|seconds| (1..=3600).contains(&seconds))
    );
    assert_eq!(item.actions[0].name, CHECK_IN);

    let second = act(&memory, "bob", CHECK_OUT);
    assert_eq!(second.outcome, Outcome::Waiting);
    assert_eq!(
        second.item.expect("the item").status.as_deref(),
        Some(CHECKED_OUT)
    );
    assert_eq!(act(&memory, "bob", CHECK_IN).outcome, Outcome::Refused);
    assert_eq!(act(&memory, "alice", CHECK_IN).outcome, Outcome::Done);
    assert_eq!(act(&memory, "bob", CHECK_OUT).outcome, Outcome::Done);
}

#[test]
fn a_check_out_ends_by_itself() {
    let memory = lent(1);
    assert_eq!(act(&memory, "alice", CHECK_OUT).outcome, Outcome::Done);
    sleep(Duration::from_millis(1300));
    assert_eq!(act(&memory, "bob", CHECK_OUT).outcome, Outcome::Done);
}

#[test]
fn the_holder_of_a_check_out_is_told_when_the_values_stop_being_good() {
    let memory = lent(3600);
    act(&memory, "alice", CHECK_OUT);
    let ask = |who: &str| {
        let mut request = Reading::default();
        request.item = "vault/admin".to_owned();
        request.caller = Caller::new(who);
        Read::from_answer(&memory.read(request, &NoHost).expect("answers")).expect("a Read")
    };
    assert!(ask("alice").expires_in.is_some());
    assert!(ask("bob").expires_in.is_none());
}

#[test]
fn an_action_an_item_does_not_have_is_refused_not_a_fault_of_the_item() {
    let memory = lent(3600);
    let mut request = Acting::default();
    request.item = "vault/admin".to_owned();
    request.action = "request".to_owned();
    assert!(
        memory
            .act(request, &NoHost)
            .expect_err("no such action")
            .is_bad_value()
    );
    let mut request = Acting::default();
    request.item = "vault/none".to_owned();
    request.action = CHECK_OUT.to_owned();
    let missing =
        Acted::from_answer(&memory.act(request, &NoHost).expect("answers")).expect("Acted");
    assert_eq!(missing.outcome, Outcome::Missing);
}

#[test]
fn a_wrong_password_is_a_bad_value_that_quotes_nothing_and_leaves_it_locked() {
    let settings = MemorySettings {
        password: Some("open sesame".to_owned().into()),
        ..MemorySettings::default()
    };
    let memory = Memory::try_from(settings).expect("built");
    assert_eq!(
        memory.state(&NoHost).expect("state").state,
        LockState::Locked
    );
    for wrong in ["open sesam", "open sesame!", ""] {
        let mut request = Unlocking::default();
        request.secret = Some(wrong.to_owned().into());
        let refused = memory.unlock(request, &NoHost).expect_err("refused");
        assert!(refused.is_bad_value());
        assert!(!refused.message().contains("open sesame"));
    }
    assert_eq!(
        memory.state(&NoHost).expect("state").state,
        LockState::Locked
    );
}

#[test]
fn settings_refuse_a_key_they_do_not_know_and_an_item_without_an_id() {
    let map = MemorySettings::default().to_value().expect("a value");
    assert!(MemorySettings::from_value(&map).is_ok());
    let mut misspelt = guacara_api::guatiao::Map::try_from(map).expect("a map");
    misspelt.set("pasword", "x");
    assert!(MemorySettings::from_value(&Value::from(misspelt)).is_err());

    let nameless = MemorySettings {
        items: vec![SeedItem::default()],
        ..MemorySettings::default()
    };
    assert!(
        Memory::try_from(nameless)
            .expect_err("no id")
            .is_bad_value()
    );
    let twice = MemorySettings {
        items: vec![
            SeedItem {
                id: "a".to_owned(),
                ..SeedItem::default()
            },
            SeedItem {
                id: "a".to_owned(),
                ..SeedItem::default()
            },
        ],
        ..MemorySettings::default()
    };
    assert!(Memory::try_from(twice).expect_err("same id").is_bad_value());
}

#[test]
fn the_settings_schema_hides_the_password_and_every_seed_value_and_nothing_prints_one() {
    use guacara_api::guatiao::schema::{SchemaRef, inline_refs, redact};
    use guacara_api::guatiao::{Map, Schema};

    let settings = MemorySettings {
        password: Some("marker-pw-31".to_owned().into()),
        items: vec![SeedItem {
            id: "a".to_owned(),
            fields: vec![SeedField {
                name: "password".to_owned(),
                value: "marker-value-31".to_owned().into(),
                secret: true,
            }],
            ..SeedItem::default()
        }],
        ..MemorySettings::default()
    };
    let schema = inline_refs(&MemorySettings::schema().expect("a schema")).expect("inlined");
    let value = settings.to_value().expect("a value");
    let hidden =
        redact(SchemaRef::new(&schema).expect("a schema"), &value, "***").expect("redacted");
    let hidden = Map::try_from(hidden).expect("a map");
    assert_eq!(
        <&str>::try_from(hidden.get("password").expect("password")),
        Ok("***")
    );
    let items: &[Value] = hidden
        .get("items")
        .expect("items")
        .try_into()
        .expect("a list");
    let item: &Map = (&items[0]).try_into().expect("a map");
    let fields: &[Value] = item
        .get("fields")
        .expect("fields")
        .try_into()
        .expect("a list");
    let field: &Map = (&fields[0]).try_into().expect("a map");
    assert_eq!(
        <&str>::try_from(field.get("value").expect("value")),
        Ok("***")
    );

    assert!(!format!("{settings:?}").contains("marker-"));
    let memory = Memory::try_from(settings).expect("built");
    assert!(!format!("{memory:?}").contains("marker-"));
}
