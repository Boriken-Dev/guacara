//! The contract: each kind's table, each model's required keys and the committed description are what providers
//! already built were built against; no answer defaults how it ended; no model prints a value.

use std::path::PathBuf;

use guacara_api::guatiao::library::Kind;
use guacara_api::guatiao::library::kind::{kind_document, undescribed_kinds};
use guacara_api::guatiao::{Alloc, FromValue, Map, Schema, ToValue, Value};
use guacara_api::{
    Acted, Acting, ActionInfo, Caller, EnvVar, Field, FieldInfo, Host, ItemInfo, KINDS, Listed,
    Listing, Lock, Looked, Looking, Outcome, ProviderInfo, Ran, Read, Reading, Removing, Run,
    SecretProvider, Unlocked, Unlocking, Writing, Written,
};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn table<K: ?Sized + Kind>() -> (&'static str, bool, u32) {
    (K::NAME, K::OBJECT, K::FLOOR_HASH)
}

const PINNED: [(&str, bool, u32); 2] = [
    ("guacara_secrets", false, 1_045_373_819),
    ("guacara_host", true, 557_659_212),
];

#[test]
fn every_kind_has_the_table_built_providers_were_built_against() {
    let tables = [table::<dyn SecretProvider>(), table::<dyn Host>()];
    assert_eq!(
        tables, PINNED,
        "a slot of a kind was added, removed or changed: every provider built before this change is now refused at load"
    );
}

fn required<T: Schema>() -> Vec<String> {
    let schema = T::schema().expect("a model has a schema");
    let map: &Map = (&schema).try_into().expect("a model's schema is a map");
    let mut keys: Vec<String> = match map.get("required") {
        None => Vec::new(),
        Some(list) => {
            let list: &[Value] = list.try_into().expect("required is a list");
            list.iter()
                .map(|key| <&str>::try_from(key).expect("text").to_string())
                .collect()
        }
    };
    keys.sort();
    keys
}

#[test]
fn every_model_requires_the_keys_providers_send() {
    let found: Vec<(&str, Vec<String>)> = vec![
        ("Caller", required::<Caller>()),
        ("ProviderInfo", required::<ProviderInfo>()),
        ("Lock", required::<Lock>()),
        ("Unlocking", required::<Unlocking>()),
        ("Unlocked", required::<Unlocked>()),
        ("Field", required::<Field>()),
        ("FieldInfo", required::<FieldInfo>()),
        ("ActionInfo", required::<ActionInfo>()),
        ("ItemInfo", required::<ItemInfo>()),
        ("Listing", required::<Listing>()),
        ("Listed", required::<Listed>()),
        ("Looking", required::<Looking>()),
        ("Looked", required::<Looked>()),
        ("Reading", required::<Reading>()),
        ("Read", required::<Read>()),
        ("Writing", required::<Writing>()),
        ("Removing", required::<Removing>()),
        ("Written", required::<Written>()),
        ("Acting", required::<Acting>()),
        ("Acted", required::<Acted>()),
        ("EnvVar", required::<EnvVar>()),
        ("Run", required::<Run>()),
        ("Ran", required::<Ran>()),
    ];
    let keys = |list: &[&str]| {
        list.iter()
            .map(|key| key.to_string())
            .collect::<Vec<String>>()
    };
    let pinned: Vec<(&str, Vec<String>)> = vec![
        ("Caller", keys(&[])),
        ("ProviderInfo", keys(&[])),
        ("Lock", keys(&["state"])),
        ("Unlocking", keys(&[])),
        ("Unlocked", keys(&["outcome"])),
        ("Field", keys(&["name", "value"])),
        ("FieldInfo", keys(&[])),
        ("ActionInfo", keys(&[])),
        ("ItemInfo", keys(&[])),
        ("Listing", keys(&[])),
        ("Listed", keys(&["outcome"])),
        ("Looking", keys(&[])),
        ("Looked", keys(&["outcome"])),
        ("Reading", keys(&[])),
        ("Read", keys(&["outcome"])),
        ("Writing", keys(&[])),
        ("Removing", keys(&[])),
        ("Written", keys(&["outcome"])),
        ("Acting", keys(&[])),
        ("Acted", keys(&["outcome"])),
        ("EnvVar", keys(&["name", "value"])),
        ("Run", keys(&[])),
        ("Ran", keys(&[])),
    ];
    assert_eq!(
        found, pinned,
        "a model's required keys changed: providers already built send the old ones"
    );
}

fn rendered() -> String {
    let document = kind_document(KINDS);
    let value: Value = json::from_str(&document, Alloc::rust(), Presentation::new()).expect("JSON");
    let mut text = json::to_string_pretty(&value, Presentation::new()).expect("written");
    text.push('\n');
    text
}

/// The committed description, `include/guacara.kinds.json`: what Guatiao's generators read to write the kinds for
/// other languages. Regenerate it with `GUACARA_WRITE_KINDS=1 cargo test -p guacara-api --test contract`.
#[test]
fn the_committed_description_is_what_this_build_describes() {
    let path = root().join("include").join("guacara.kinds.json");
    let fresh = rendered();
    if std::env::var_os("GUACARA_WRITE_KINDS").is_some() {
        std::fs::create_dir_all(root().join("include")).expect("made");
        std::fs::write(&path, &fresh).expect("written");
    }
    let committed = std::fs::read_to_string(&path).expect("committed");
    assert!(
        committed == fresh,
        "regenerate: GUACARA_WRITE_KINDS=1 cargo test -p guacara-api --test contract"
    );
    let names = ["guacara_secrets", "guacara_host"];
    assert_eq!(
        undescribed_kinds(&kind_document(KINDS), names).expect("a document"),
        Vec::<&str>::new()
    );
}

fn map_of(pairs: &[(&str, &str)]) -> Value {
    let mut map = Map::new();
    for (key, value) in pairs {
        map.set(key, *value);
    }
    Value::from(map)
}

#[test]
fn an_answer_without_its_outcome_fails_to_decode() {
    let without = map_of(&[("why", "it was not asked")]);
    assert!(Read::from_value(&without).is_err());
    assert!(Listed::from_value(&without).is_err());
    assert!(Written::from_value(&without).is_err());
    assert!(Acted::from_value(&without).is_err());
    assert!(Unlocked::from_value(&without).is_err());
    assert!(Looked::from_value(&without).is_err());
    assert!(
        Lock::from_value(&without).is_err(),
        "a lock without its state fails to decode"
    );
    let with = map_of(&[("outcome", "done")]);
    assert!(Read::from_value(&with).is_ok());
    assert!(Lock::from_value(&map_of(&[("state", "unlocked")])).is_ok());
}

#[test]
fn a_field_that_does_not_say_it_is_public_is_secret() {
    let info = FieldInfo::from_value(&map_of(&[("name", "password")])).expect("decoded");
    assert!(!info.public);
    let field =
        Field::from_value(&map_of(&[("name", "password"), ("value", "x")])).expect("decoded");
    assert!(!field.public);
    assert!(!FieldInfo::new("a", "text").public);
    assert!(!Field::new("a", "x").public);
}

#[test]
fn an_outcome_word_this_build_does_not_know_reads_as_not_done_and_is_written_back() {
    let answer = map_of(&[("outcome", "quantum_entangled")]);
    let listed = Listed::from_value(&answer).expect("an unknown word still decodes");
    assert_eq!(
        listed.outcome,
        Outcome::Unknown("quantum_entangled".to_owned())
    );
    assert!(!listed.outcome.is_done());
    let again = listed.to_value().expect("written");
    let map: &Map = (&again).try_into().expect("a map");
    assert_eq!(
        <&str>::try_from(map.get("outcome").expect("outcome")),
        Ok("quantum_entangled")
    );
    for word in [
        "done",
        "missing",
        "locked",
        "unavailable",
        "unreachable",
        "waiting",
        "refused",
        "conflict",
        "needs_input",
        "ambiguous",
    ] {
        let outcome = Outcome::from_value(&Value::from(word)).expect("a word");
        assert!(
            !matches!(outcome, Outcome::Unknown(_)),
            "{word} is a word this build knows"
        );
        assert_eq!(outcome.is_done(), word == "done");
    }
}

const MARKER: &str = "marker-value-9d3e71";

fn shown(models: &[&dyn core::fmt::Debug]) {
    for model in models {
        for text in [format!("{model:?}"), format!("{model:#?}")] {
            assert!(!text.contains(MARKER), "a model printed a value");
        }
    }
}

#[test]
fn no_model_that_holds_a_secret_prints_it() {
    let mut read = Read::of(vec![Field::new("password", MARKER)]);
    read.why = Some("a reason".to_owned());
    let mut writing = Writing::default();
    writing.fields = vec![Field::new("password", MARKER)];
    writing.options = Some(Value::from(MARKER));
    let mut unlocking = Unlocking::default();
    unlocking.secret = Some(MARKER.to_owned().into());
    unlocking.token = Some(MARKER.to_owned().into());
    unlocking.input = Some(Value::from(MARKER));
    let mut unlocked = Unlocked::not(Outcome::NeedsInput, "a second step");
    unlocked.token = Some(MARKER.to_owned().into());
    let mut acting = Acting::default();
    acting.input = Some(Value::from(MARKER));
    acting.token = Some(MARKER.to_owned().into());
    let mut acted = Acted::not(Outcome::NeedsInput, "a second step", None);
    acted.token = Some(MARKER.to_owned().into());
    let mut run = Run::new("program", vec!["arg".to_owned()]);
    run.env = vec![EnvVar::new("KEY", MARKER)];
    run.input = Some(MARKER.to_owned().into());
    let mut ran = Ran::default();
    ran.output = MARKER.to_owned().into();
    ran.error = MARKER.to_owned().into();
    shown(&[
        &read,
        &read.fields[0],
        &writing,
        &unlocking,
        &unlocked,
        &acting,
        &acted,
        &run,
        &run.env[0],
        &ran,
    ]);
}
