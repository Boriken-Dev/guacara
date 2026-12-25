//! The contract: each kind's table, each model's required keys and the committed description are what providers
//! already built were built against, and no model prints a value.

use std::path::PathBuf;

use guacara_api::guatiao::library::Kind;
use guacara_api::guatiao::library::kind::{kind_document, undescribed_kinds};
use guacara_api::guatiao::{Alloc, Map, Schema, Value};
use guacara_api::{
    Acted, Acting, ActionInfo, Caller, EnvVar, Field, FieldInfo, Host, ItemInfo, KINDS, Listed,
    Listing, Lock, ProviderInfo, Ran, Read, Reading, Removing, Run, SecretProvider, Unlocking,
    Writing, Written,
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
    ("guacara_secrets", false, 422_400_643),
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
        ("Field", required::<Field>()),
        ("FieldInfo", required::<FieldInfo>()),
        ("ActionInfo", required::<ActionInfo>()),
        ("ItemInfo", required::<ItemInfo>()),
        ("Listing", required::<Listing>()),
        ("Listed", required::<Listed>()),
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
        ("Lock", keys(&[])),
        ("Unlocking", keys(&[])),
        ("Field", keys(&["name", "value"])),
        ("FieldInfo", keys(&[])),
        ("ActionInfo", keys(&[])),
        ("ItemInfo", keys(&[])),
        ("Listing", keys(&[])),
        ("Listed", keys(&[])),
        ("Reading", keys(&[])),
        ("Read", keys(&[])),
        ("Writing", keys(&[])),
        ("Removing", keys(&[])),
        ("Written", keys(&[])),
        ("Acting", keys(&[])),
        ("Acted", keys(&[])),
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
    let mut unlocking = Unlocking::default();
    unlocking.secret = Some(MARKER.to_owned().into());
    let mut acting = Acting::default();
    acting.input = Some(Value::from(MARKER));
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
        &run,
        &run.env[0],
        &ran,
    ]);
    shown(&[&acting]);
}
