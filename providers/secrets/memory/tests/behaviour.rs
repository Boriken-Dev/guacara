//! What the memory provider does beyond the contract: its settings, its leases and its secrets.

use core::time::Duration;
use std::thread::sleep;

use guacara_api::guatiao::schema::{SchemaRef, inline_refs, redact, unredact};
use guacara_api::guatiao::{FromValue, Map, Schema as _, Secret, ToValue, Value};
use guacara_api::testing::NoHost;
use guacara_api::{
    Acted, Acting, Answer, Caller, Listing, LockState, Locking, Looking, Outcome, Place, Placing,
    Read, Reading, SecretProvider, Stating, Unlocked, Unlocking,
};
use guacara_secrets_memory::{
    CHECK_IN, CHECK_OUT, CHECKED_OUT, Memory, MemorySettings, SET_PASSWORD, SeedField, SeedItem,
};

fn lendable_item() -> SeedItem {
    SeedItem {
        id: "vault/admin".to_owned(),
        lendable: true,
        fields: vec![
            SeedField {
                name: "username".to_owned(),
                value: "root".to_owned().into(),
                public: true,
                ..SeedField::default()
            },
            SeedField {
                name: "password".to_owned(),
                value: "seed-secret".to_owned().into(),
                ..SeedField::default()
            },
        ],
        ..SeedItem::default()
    }
}

fn lent(seconds: u64) -> Memory {
    let settings = MemorySettings {
        items: vec![lendable_item()],
        lend_seconds: seconds,
        ..MemorySettings::default()
    };
    Memory::try_from(settings).expect("built")
}

fn locked(password: &str) -> Memory {
    let settings = MemorySettings {
        password: Some(password.to_owned().into()),
        ..MemorySettings::default()
    };
    Memory::try_from(settings).expect("built")
}

fn act_on(
    memory: &Memory,
    item: Option<&str>,
    who: &str,
    action: &str,
    lease: Option<&str>,
) -> Acted {
    let mut request = Acting::default();
    request.item = item.map(str::to_owned);
    request.action = action.to_owned();
    request.lease = lease.map(|lease| lease.to_owned().into());
    request.caller = Caller::new(who);
    Acted::from_answer(&memory.act(request, &NoHost).expect("answers")).expect("an Acted")
}

fn act(memory: &Memory, who: &str, action: &str) -> Acted {
    act_on(memory, Some("vault/admin"), who, action, None)
}

fn ask(memory: &Memory, who: &str, fields: &[&str], lease: Option<&str>) -> Read {
    let mut request = Reading::default();
    request.item = "vault/admin".to_owned();
    request.fields = fields.iter().map(|name| (*name).to_owned()).collect();
    request.lease = lease.map(|lease| lease.to_owned().into());
    request.caller = Caller::new(who);
    Read::from_answer(&memory.read(request, &NoHost).expect("answers")).expect("a Read")
}

fn unlock(memory: &Memory, secret: &str) -> Unlocked {
    let mut request = Unlocking::default();
    request.secret = Some(secret.to_owned().into());
    Unlocked::from_answer(&memory.unlock(request, &NoHost).expect("answers")).expect("Unlocked")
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
    assert!(second.lease.is_none(), "a caller that waits holds no lease");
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
fn a_lease_is_the_holders_and_checking_it_in_is_done_however_often() {
    let memory = lent(3600);
    let held = act(&memory, "alice", CHECK_OUT);
    let lease = held.lease.expect("a check out answers a lease");
    let again = act(&memory, "alice", CHECK_OUT).lease.expect("renewed");
    assert_eq!(
        again, lease,
        "a holder that checks out again keeps its lease"
    );

    let under = ask(&memory, "bob", &["password"], Some(lease.expose()));
    assert_eq!(
        under.outcome,
        Outcome::Done,
        "the lease, not the caller, is what reads under it"
    );
    assert_eq!(under.lease.as_ref(), Some(&lease));
    assert!(under.expires_in.is_some());
    assert_eq!(
        ask(&memory, "bob", &["password"], Some("lease-not-made")).outcome,
        Outcome::Refused,
        "a lease that is not current reads nothing"
    );

    let stranger = act_on(
        &memory,
        Some("vault/admin"),
        "bob",
        CHECK_IN,
        Some("lease-not-made"),
    );
    assert_eq!(
        stranger.outcome,
        Outcome::Done,
        "a lease already gone is done"
    );
    assert_eq!(
        stranger.item.expect("the item").status.as_deref(),
        Some(CHECKED_OUT),
        "and does not free what another holds"
    );
    for _ in 0..2 {
        let back = act_on(
            &memory,
            Some("vault/admin"),
            "carol",
            CHECK_IN,
            Some(lease.expose()),
        );
        assert_eq!(back.outcome, Outcome::Done);
    }
    assert_eq!(
        act(&memory, "bob", CHECK_OUT).outcome,
        Outcome::Done,
        "the lease freed the item"
    );
    assert_ne!(
        act(&memory, "bob", CHECK_OUT).lease.as_ref(),
        Some(&lease),
        "a new holder gets a lease of its own"
    );
}

#[test]
fn the_holder_of_a_check_out_is_told_when_the_values_stop_being_good() {
    let memory = lent(3600);
    act(&memory, "alice", CHECK_OUT);
    assert!(
        ask(&memory, "alice", &["password"], None)
            .expires_in
            .is_some()
    );
    assert!(
        ask(&memory, "bob", &["password"], None)
            .expires_in
            .is_none()
    );
}

#[test]
fn a_read_that_names_no_field_reads_the_password_and_says_it_is_main() {
    let memory = lent(3600);
    let read = ask(&memory, "alice", &[], None);
    assert_eq!(read.fields.len(), 1);
    assert_eq!(read.fields[0].name, "password");
    let mut request = Looking::default();
    request.item = "vault/admin".to_owned();
    let looked = memory.look(request, &NoHost).expect("answers");
    let item = looked.item.expect("the item");
    let main: Vec<&str> = item
        .fields
        .iter()
        .filter(|f| f.main)
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(main, ["password"]);
    let user = item
        .fields
        .iter()
        .find(|f| f.name == "username")
        .expect("username");
    assert!(user.public && !item.fields.iter().any(|f| f.name == "password" && f.public));
}

#[test]
fn an_action_an_item_does_not_have_is_a_bad_value_and_one_for_no_item_is_missing() {
    let memory = lent(3600);
    let mut request = Acting::default();
    request.item = Some("vault/admin".to_owned());
    request.action = "request".to_owned();
    assert!(
        memory
            .act(request, &NoHost)
            .expect_err("no such action")
            .is_bad_value()
    );
    assert_eq!(
        act_on(&memory, Some("vault/none"), "alice", CHECK_OUT, None).outcome,
        Outcome::Missing
    );
}

#[test]
fn a_wrong_password_is_refused_as_data_quotes_nothing_and_leaves_it_locked() {
    let memory = locked("open sesame");
    assert_eq!(
        memory
            .state(Stating::default(), &NoHost)
            .expect("state")
            .state,
        LockState::Locked
    );
    for wrong in ["open sesam", "open sesame!", ""] {
        let answer = unlock(&memory, wrong);
        assert_eq!(answer.outcome, Outcome::Refused);
        assert!(!answer.why.expect("why").contains("open sesame"));
    }
    assert_eq!(
        memory
            .state(Stating::default(), &NoHost)
            .expect("state")
            .state,
        LockState::Locked
    );
    assert_eq!(unlock(&memory, "open sesame").outcome, Outcome::Done);
}

#[test]
fn the_instance_changes_its_own_password_while_it_is_open() {
    let memory = locked("open sesame");
    assert!(
        memory
            .state(Stating::default(), &NoHost)
            .expect("state")
            .actions
            .is_empty(),
        "a locked instance offers none"
    );
    unlock(&memory, "open sesame");
    let state = memory.state(Stating::default(), &NoHost).expect("state");
    assert_eq!(state.actions[0].name, SET_PASSWORD);
    assert!(
        state.actions[0].form.is_some(),
        "the action says what it takes"
    );

    let mut map = Map::new();
    map.set("password", "close sesame");
    let mut request = Acting::default();
    request.action = SET_PASSWORD.to_owned();
    request.input = Some(Value::from(map));
    let acted = Acted::from_answer(&memory.act(request, &NoHost).expect("answers")).expect("Acted");
    assert_eq!(acted.outcome, Outcome::Done);

    memory.lock(Locking::default(), &NoHost).expect("locked");
    assert_eq!(unlock(&memory, "open sesame").outcome, Outcome::Refused);
    assert_eq!(unlock(&memory, "close sesame").outcome, Outcome::Done);

    let mut empty = Acting::default();
    empty.action = SET_PASSWORD.to_owned();
    assert!(
        memory
            .act(empty, &NoHost)
            .expect_err("takes a password")
            .is_bad_value()
    );
}

#[test]
fn an_instance_with_no_password_has_none_to_change() {
    let memory = lent(3600);
    let acted = act_on(&memory, None, "alice", SET_PASSWORD, None);
    assert_eq!(acted.outcome, Outcome::Refused);
}

#[test]
fn settings_refuse_a_key_they_do_not_know_and_an_item_without_an_id() {
    let map = MemorySettings::default().to_value().expect("a value");
    assert!(MemorySettings::from_value(&map).is_ok());
    let mut misspelt = Map::try_from(map).expect("a map");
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
    use guacara_api::guatiao::Schema;
    use guacara_api::guatiao::schema::{SchemaRef, inline_refs, redact};

    let settings = MemorySettings {
        password: Some("marker-pw-31".to_owned().into()),
        items: vec![SeedItem {
            id: "a".to_owned(),
            fields: vec![SeedField {
                name: "password".to_owned(),
                value: "marker-value-31".to_owned().into(),
                ..SeedField::default()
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

#[test]
fn a_check_out_says_when_its_lease_ends() {
    let memory = lent(3600);
    let acted = act(&memory, "alice", CHECK_OUT);
    assert!(
        acted
            .lease_ends_in
            .is_some_and(|seconds| (1..=3600).contains(&seconds))
    );
    let check_in = act(&memory, "alice", CHECK_IN);
    assert!(check_in.lease.is_none() && check_in.lease_ends_in.is_none());
}

#[test]
fn leases_that_are_not_exclusive_are_held_by_many_at_once() {
    let settings = MemorySettings {
        items: vec![lendable_item()],
        exclusive_leases: false,
        ..MemorySettings::default()
    };
    let memory = Memory::try_from(settings).expect("built");
    let first = act(&memory, "alice", CHECK_OUT);
    let second = act(&memory, "bob", CHECK_OUT);
    let third = act(&memory, "alice", CHECK_OUT);
    for acted in [&first, &second, &third] {
        assert_eq!(acted.outcome, Outcome::Done);
        assert!(
            acted.item.as_ref().expect("the item").status.is_none(),
            "a check out that is not exclusive sets no status"
        );
    }
    let leases: Vec<Secret<String>> = [first, second, third]
        .into_iter()
        .map(|acted| acted.lease.expect("a lease"))
        .collect();
    assert!(leases[0] != leases[1] && leases[0] != leases[2] && leases[1] != leases[2]);
    let given_back = act_on(
        &memory,
        Some("vault/admin"),
        "alice",
        CHECK_IN,
        Some(leases[0].expose()),
    );
    assert_eq!(given_back.outcome, Outcome::Done);
    assert_eq!(
        ask(&memory, "bob", &["password"], Some(leases[1].expose())).outcome,
        Outcome::Done
    );
    assert_eq!(
        ask(&memory, "bob", &["password"], Some(leases[0].expose())).outcome,
        Outcome::Refused
    );
}

#[test]
fn seeded_folders_are_kept_with_their_items_and_answered_as_places() {
    let seed = |id: &str, places: &[&str]| SeedItem {
        id: id.to_owned(),
        places: places.iter().map(|place| (*place).to_owned()).collect(),
        ..SeedItem::default()
    };
    let settings = MemorySettings {
        items: vec![
            seed("a", &["Work/Servers", "Shared"]),
            seed("b", &["Work"]),
            seed("c", &[]),
        ],
        ..MemorySettings::default()
    };
    let memory = Memory::try_from(settings).expect("built");
    let mut looking = Looking::default();
    looking.item = "a".to_owned();
    let item = memory
        .look(looking, &NoHost)
        .expect("answers")
        .item
        .expect("there");
    assert_eq!(
        item.places,
        [Place::parse("Work/Servers"), Place::parse("Shared")]
    );
    let mut placing = Placing::new(Caller::new("test"));
    placing.deep = true;
    let placed = memory.places(placing, &NoHost).expect("answers");
    let found: Vec<(String, Option<u64>)> = placed
        .places
        .iter()
        .map(|info| (info.place.to_string(), info.items))
        .collect();
    assert_eq!(
        found,
        [
            ("Shared".to_owned(), Some(1)),
            ("Work".to_owned(), Some(1)),
            ("Work/Servers".to_owned(), Some(1)),
        ]
    );
    assert!(
        placed
            .places
            .iter()
            .all(|info| info.writable && info.kind.as_deref() == Some("folder"))
    );
    let mut listing = Listing::default();
    listing.under = Some(Place::top());
    let top: Vec<String> = memory
        .list(listing, &NoHost)
        .expect("answers")
        .items
        .into_iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(top, ["c"], "only the item with no place is at the top");
}

#[test]
fn a_locked_instance_names_no_place() {
    let memory = locked("open sesame");
    let placed = memory
        .places(Placing::new(Caller::new("test")), &NoHost)
        .expect("answers");
    assert_eq!(placed.outcome, Outcome::Locked);
}

/// A form shows a placeholder for each secret; what is put back goes by an entry's name and not by its place.
#[test]
fn an_item_keeps_its_own_secret_when_the_one_before_it_is_removed() {
    let field = |name: &str, value: &str| SeedField {
        name: name.to_owned(),
        value: value.to_owned().into(),
        ..SeedField::default()
    };
    let item = |id: &str| SeedItem {
        id: id.to_owned(),
        fields: vec![
            field("password", &format!("{id}-password")),
            field("pin", &format!("{id}-pin")),
        ],
        ..SeedItem::default()
    };
    let stored = MemorySettings {
        items: vec![item("first"), item("second")],
        ..MemorySettings::default()
    };
    let schema = inline_refs(&MemorySettings::schema().expect("a schema")).expect("inlined");
    let schema = SchemaRef::new(&schema).expect("readable");
    let kept = stored.to_value().expect("a value");
    let shown = redact(schema, &kept, "(kept)").expect("redacted");
    let mut form = MemorySettings::from_value(&shown).expect("settings");
    form.items.remove(0);
    form.items[0].fields.remove(0);
    let form = form.to_value().expect("a value");
    let saved = unredact(schema, &form, &kept, "(kept)").expect("put back");
    let saved = MemorySettings::from_value(&saved).expect("settings");
    assert_eq!(saved.items.len(), 1);
    assert_eq!(saved.items[0].fields[0].value.expose(), "second-pin");
}
