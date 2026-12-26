//! Making fields from other secrets and generated values, and resolving what a program is handed, against the
//! memory provider.

// The models are `#[non_exhaustive]`: assigning their fields is how a test builds one.
#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use common::{item, registry, unattended};
use guacara::inject::{
    Binding, FieldSpec, ResolveError, Source, Target, build_fields, charset, resolve,
};
use guacara::{Guacara, InstanceSettings, Settings};
use guacara_api::guatiao::{FromValue, Map, Secret, ToValue};
use guacara_api::{Outcome, Reading, Reference, Writing};
use guacara_secrets_memory::MemorySettings;

fn build() -> Guacara {
    let mut settings = Settings::default();
    for (name, items, password) in [
        (
            "vault",
            vec![item("src", "password", "source-value-1")],
            None,
        ),
        (
            "locked",
            vec![item("x", "password", "inside")],
            Some("open sesame"),
        ),
    ] {
        let memory = MemorySettings {
            items,
            password: password.map(|p: &str| p.to_owned().into()),
            ..MemorySettings::default()
        };
        let mut config = InstanceSettings::default();
        config.provider = "guacara_secrets_memory".to_owned();
        config.settings = Map::from_value(&memory.to_value().unwrap()).unwrap();
        settings.instances.insert(name.to_owned(), config);
    }
    Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .expect("builds")
}

fn reference(text: &str) -> Reference {
    text.parse().expect("a reference")
}

fn spec(name: &str, source: Source) -> FieldSpec {
    FieldSpec {
        name: name.to_owned(),
        source,
    }
}

fn read(guacara: &Guacara, item: &str, field: &str) -> Option<(String, bool)> {
    let mut reading = Reading::default();
    reading.item = item.to_owned();
    reading.fields = vec![field.to_owned()];
    let read = guacara.read("vault", reading).unwrap();
    read.fields
        .iter()
        .find(|f| f.name == field)
        .map(|f| (f.value.expose().clone(), f.public))
}

#[test]
fn fields_made_from_every_source_are_kept_and_read_back() {
    let guacara = build();
    let specs = [
        spec("copy", Source::Reference(reference("secret:vault/src"))),
        spec(
            "made",
            Source::Generate {
                length: Some(20),
                charset: Some("hex".to_owned()),
            },
        ),
        spec("user", Source::Public("octo".to_owned())),
        spec("given", Source::Value(Secret::new("held".to_owned()))),
    ];
    let built = build_fields(&guacara, &specs, &unattended()).unwrap();
    assert_eq!(built.fields.len(), 4);
    assert_eq!(built.generated.len(), 1);
    let mut writing = Writing::default();
    writing.item = Some("new".to_owned());
    writing.fields = built.fields;
    assert!(guacara.write("vault", writing).unwrap().outcome.is_done());

    assert_eq!(
        read(&guacara, "new", "copy"),
        Some(("source-value-1".to_owned(), false))
    );
    assert_eq!(
        read(&guacara, "new", "user"),
        Some(("octo".to_owned(), true))
    );
    assert_eq!(
        read(&guacara, "new", "given"),
        Some(("held".to_owned(), false))
    );
    let (made, public) = read(&guacara, "new", "made").unwrap();
    assert!(!public && made.len() == 20 && made.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(made, *built.generated[0].1.expose());
}

#[test]
fn a_reference_that_is_not_done_stops_the_build_and_names_itself() {
    let guacara = build();
    for (text, outcome) in [
        ("secret:vault/none", Outcome::Missing),
        ("secret:locked/x", Outcome::Locked),
    ] {
        let specs = [spec("f", Source::Reference(reference(text)))];
        match build_fields(&guacara, &specs, &unattended()) {
            Err(ResolveError::NotDone {
                reference: named,
                outcome: got,
                ..
            }) => assert_eq!((named.to_string(), got), (text.to_owned(), outcome)),
            other => panic!("{text}: {other:?}"),
        }
    }
    let specs = [spec("f", Source::Reference(reference("secret:nope/x")))];
    assert!(matches!(
        build_fields(&guacara, &specs, &unattended()),
        Err(ResolveError::Failed { .. })
    ));
}

#[test]
fn names_used_twice_and_values_that_cannot_be_made_are_invalid() {
    let guacara = build();
    let twice = [
        spec("a", Source::Public("1".to_owned())),
        spec("a", Source::Public("2".to_owned())),
    ];
    assert!(matches!(
        build_fields(&guacara, &twice, &unattended()),
        Err(ResolveError::Invalid(_))
    ));
    let none = [spec(
        "a",
        Source::Generate {
            length: Some(0),
            charset: None,
        },
    )];
    assert!(matches!(
        build_fields(&guacara, &none, &unattended()),
        Err(ResolveError::Invalid(_))
    ));
}

#[test]
fn resolving_bindings_refuses_a_repeated_variable_and_a_value_that_is_not_there() {
    let guacara = build();
    let binding = |target, text: &str| Binding {
        target,
        reference: reference(text),
    };
    let twice = [
        binding(Target::Env("A".to_owned()), "secret:vault/src"),
        binding(Target::File("A".to_owned()), "secret:vault/src"),
    ];
    assert!(matches!(
        resolve(&guacara, &twice, &unattended()),
        Err(ResolveError::Invalid(_))
    ));
    let two_inputs = [
        binding(Target::Stdin, "secret:vault/src"),
        binding(Target::Stdin, "secret:vault/src"),
    ];
    assert!(matches!(
        resolve(&guacara, &two_inputs, &unattended()),
        Err(ResolveError::Invalid(_))
    ));
    let bad_name = [binding(Target::Env("A=B".to_owned()), "secret:vault/src")];
    assert!(matches!(
        resolve(&guacara, &bad_name, &unattended()),
        Err(ResolveError::Invalid(_))
    ));
    let missing = [binding(Target::Env("A".to_owned()), "secret:vault/none")];
    assert!(matches!(
        resolve(&guacara, &missing, &unattended()),
        Err(ResolveError::NotDone { .. })
    ));
    let fine = [binding(Target::Env("A".to_owned()), "secret:vault/src")];
    assert_eq!(
        resolve(&guacara, &fine, &unattended())
            .unwrap()
            .short_values(),
        0
    );
}

#[test]
fn the_named_character_sets_are_what_they_say() {
    assert_eq!(charset("digits"), "0123456789");
    assert_eq!(charset("xyz"), "xyz");
    assert!(charset("symbols").contains('!') && charset("alnum").len() == 62);
}
