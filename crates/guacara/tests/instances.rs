//! Changing the instances of a running library: a provider's settings schema, the check that keeps a secret out of
//! the settings, adding, replacing and removing an instance.

// The models are `#[non_exhaustive]`: assigning their fields is how a test builds one.
#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use common::{ProbeSettings, api_key_of, attended, control, item, registry};
use guacara::{Error, Guacara, InstanceSettings, Settings};
use guacara_api::guatiao::{Map, ToValue};
use guacara_api::{Outcome, Reading, Reference, Writing};
use guacara_secrets_memory::MemorySettings;

const MARKER: &str = "marker-secret-7f3a";

fn instance(provider: &str, settings: &impl ToValue) -> InstanceSettings {
    let mut config = InstanceSettings::default();
    config.provider = provider.to_owned();
    config.settings = <Map as guacara_api::guatiao::FromValue>::from_value(
        &settings.to_value().expect("a value"),
    )
    .expect("settings are a map");
    config
}

fn probe(api_key: Option<&str>) -> InstanceSettings {
    instance(
        "probe",
        &ProbeSettings {
            tag: "instances".to_owned(),
            api_key: api_key.map(|key| key.to_owned().into()),
            ..ProbeSettings::default()
        },
    )
}

fn memory(items: Vec<guacara_secrets_memory::SeedItem>) -> InstanceSettings {
    instance(
        "guacara_secrets_memory",
        &MemorySettings {
            items,
            ..MemorySettings::default()
        },
    )
}

fn build(instances: Vec<(&str, InstanceSettings)>) -> Guacara {
    let mut settings = Settings::default();
    for (name, config) in instances {
        settings.instances.insert(name.to_owned(), config);
    }
    Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .expect("builds")
}

fn read(guacara: &Guacara, instance: &str, item: &str) -> Outcome {
    let mut reading = Reading::default();
    reading.item = item.to_owned();
    reading.caller = attended();
    guacara.read(instance, reading).expect("reads").outcome
}

#[test]
fn a_providers_schema_is_answered_and_marks_its_secrets() {
    let guacara = build(vec![]);
    let schema = guacara
        .settings_schema("probe")
        .expect("the probe declares one");
    let text = guatiao_serde::text::json::to_string(&schema, guatiao_serde::Presentation::new())
        .expect("JSON");
    assert!(text.contains("\"api_key\""), "{text}");
    assert!(text.contains("x-sensitive"), "{text}");
    assert!(guacara.settings_schema("nobody").is_none());
}

#[test]
fn a_secret_written_as_a_value_is_refused_naming_the_key_and_never_the_value() {
    let guacara = build(vec![]);
    let error = guacara
        .check_instance("p", &probe(Some(MARKER)))
        .expect_err("a value where a reference belongs");
    let words = error.to_string();
    assert!(matches!(error, Error::Settings { .. }), "{error:?}");
    assert!(words.contains("api_key"), "{words}");
    assert!(!words.contains(MARKER), "{words}");
    assert!(!format!("{error:?}").contains(MARKER));
}

#[test]
fn a_reference_is_taken_and_one_to_the_instance_itself_is_not() {
    let guacara = build(vec![]);
    guacara
        .check_instance("p", &probe(Some("secret:keys/api#key")))
        .expect("a reference is kept");
    guacara
        .check_instance("p", &probe(None))
        .expect("no secret at all is kept");
    let error = guacara
        .check_instance("p", &probe(Some("secret:p/api#key")))
        .expect_err("it would need itself");
    assert!(error.to_string().contains("itself"), "{error}");
    let mut config = probe(None);
    config.unlock_with = Some("secret:p/master#password".parse::<Reference>().unwrap());
    assert!(guacara.check_instance("p", &config).is_err());
    let error = guacara
        .check_instance("p", &probe(Some("secret:not a reference")))
        .expect_err("it begins as a reference and is not one");
    assert!(!error.to_string().contains("not a reference\""), "{error}");
}

#[test]
fn a_programs_own_reference_in_a_sensitive_setting_is_read_by_the_program() {
    let mut settings = Settings::default();
    for (name, key) in [
        ("kept", "file:api"),
        ("lost", "file:gone"),
        ("typed", MARKER),
    ] {
        let mut config = probe(Some(key));
        config.settings.set("tag", name);
        settings.instances.insert(name.to_owned(), config);
    }
    let guacara = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .reads_settings(|text| match text {
            "file:api" => Ok("read-by-the-program".to_owned().into()),
            "file:gone" => Err("there is no such file".to_owned()),
            _ => Err("is a secret and must name where it is kept".to_owned()),
        })
        .build()
        .expect("builds, and reads nothing yet");
    assert_eq!(api_key_of("kept"), None);
    read(&guacara, "kept", "any");
    assert_eq!(
        api_key_of("kept"),
        Some(Some("read-by-the-program".to_owned()))
    );
    for (name, why) in [("lost", "no such file"), ("typed", "where it is kept")] {
        let mut reading = Reading::default();
        reading.item = "any".to_owned();
        reading.caller = attended();
        let error = guacara
            .read(name, reading)
            .expect_err("refused")
            .to_string();
        assert!(error.contains("api_key") && error.contains(why), "{error}");
        assert!(!error.contains(MARKER), "{error}");
    }
    guacara
        .check_instance("p", &probe(Some("file:api")))
        .expect("the program reads it");
    assert!(guacara.check_instance("p", &probe(Some(MARKER))).is_err());
    assert!(
        guacara
            .check_instance("p", &probe(Some("secret:p/api#key")))
            .is_err(),
        "a reference to a vault stays the library's"
    );
}

#[test]
fn settings_the_schema_refuses_and_an_unknown_provider_are_refused() {
    let guacara = build(vec![]);
    let mut config = probe(None);
    config.settings.set("nonsense", true);
    assert!(matches!(
        guacara.check_instance("p", &config),
        Err(Error::Settings { .. })
    ));
    let mut config = probe(None);
    config.provider = "nobody".to_owned();
    assert!(matches!(
        guacara.check_instance("p", &config),
        Err(Error::UnknownProvider { .. })
    ));
    assert!(guacara.check_instance("", &probe(None)).is_err());
}

#[test]
fn an_instance_is_added_replaced_and_removed_while_the_library_runs() {
    let mut guacara = build(vec![]);
    // A seeded value is a secret in the settings, so it is refused.
    assert!(
        guacara
            .set_instance("m", memory(vec![item("a", "password", MARKER)]))
            .is_err()
    );
    guacara.set_instance("m", memory(vec![])).expect("added");
    assert_eq!(read(&guacara, "m", "a"), Outcome::Missing);
    assert_eq!(
        guacara.instance_settings("m").expect("kept").provider,
        "guacara_secrets_memory"
    );
    assert_eq!(
        guacara.describe("m", &attended()).expect("described").title,
        "Memory"
    );

    // What the old instance held goes with it.
    let mut writing = Writing::default();
    writing.item = Some("b".to_owned());
    writing.fields = vec![guacara_api::Field::new("password", "two")];
    writing.caller = attended();
    assert!(
        guacara
            .write("m", writing)
            .expect("writes")
            .outcome
            .is_done()
    );
    assert_eq!(read(&guacara, "m", "b"), Outcome::Done);
    guacara.set_instance("m", memory(vec![])).expect("replaced");
    assert_eq!(read(&guacara, "m", "b"), Outcome::Missing);

    let removed = guacara.remove_instance("m").expect("removed");
    assert_eq!(removed.provider, "guacara_secrets_memory");
    assert!(matches!(
        guacara.remove_instance("m"),
        Err(Error::UnknownInstance { .. })
    ));
    assert!(guacara.instance_settings("m").is_none());
}

#[test]
fn a_change_that_closes_a_circle_changes_nothing() {
    let mut a = probe(Some("secret:b/api#key"));
    a.provider = "probe".to_owned();
    let mut guacara = build(vec![("a", a)]);
    let b = probe(Some("secret:a/api#key"));
    assert!(matches!(
        guacara.set_instance("b", b),
        Err(Error::Loop { .. })
    ));
    assert!(guacara.instance_settings("b").is_none());
    assert!(guacara.instance_settings("a").is_some());
}

#[test]
fn a_refused_change_leaves_the_old_instance() {
    let mut guacara = build(vec![("m", memory(vec![item("a", "password", "one")]))]);
    assert!(guacara.set_instance("m", probe(Some(MARKER))).is_err());
    assert_eq!(read(&guacara, "m", "a"), Outcome::Done);
}

#[cfg(feature = "installation")]
#[test]
fn an_installation_is_one_device_unless_the_settings_name_another() {
    let dir = std::env::temp_dir().join(format!("guacara-one-device-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("installation");
    let built = |tag: &str, device: Option<&str>, file: Option<&std::path::Path>| {
        let settings = ProbeSettings {
            tag: tag.to_owned(),
            device: device.map(str::to_owned),
            ..ProbeSettings::default()
        };
        let mut all = Settings::default();
        all.instances
            .insert("one".to_owned(), instance("probe", &settings));
        let mut builder = Guacara::builder().registry(registry()).settings(all);
        if let Some(file) = file {
            builder = builder.installation(file);
        }
        let guacara = builder.build().unwrap();
        guacara.describe("one", &attended()).unwrap();
        control(tag).device.lock().unwrap().clone()
    };
    assert_eq!(
        built("device-own", Some("mine"), Some(&file)).as_deref(),
        Some("mine")
    );
    assert!(!file.exists(), "nothing asked for an id yet");
    let first = built("device-first", None, Some(&file)).expect("an id was made");
    assert_eq!(built("device-second", None, Some(&file)), Some(first));
    assert_eq!(built("device-none", None, None), None);
    std::fs::remove_dir_all(&dir).unwrap();
}
