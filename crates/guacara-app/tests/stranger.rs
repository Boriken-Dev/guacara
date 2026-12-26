//! A provider the app was never told of, loaded as a library the configuration names: its form, its two-step unlock,
//! its places, items of a kind of its own and its action all reach the app, with nothing written for it.

use std::path::{Path, PathBuf};

use guacara_app::{
    Acted, Acting, App, AppProvider, AppSettings, Listing, Outcome, Revealed, Saved,
    SavingInstance, State, Unlocked, Unlocking,
};
use guatiao::{FromValue, Map, Secret, Value};

fn map(entries: &[(&str, Value)]) -> Value {
    let mut map = Map::new();
    for (key, value) in entries {
        map.set(key, value.clone());
    }
    Value::from(map)
}

fn text(text: &str) -> Value {
    Value::from(text)
}

/// A configuration that names a folder holding only the stranger's library.
fn config(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("guacara-app-stranger-{test}"));
    let _ = std::fs::remove_dir_all(&dir);
    let libraries = dir.join("libraries");
    std::fs::create_dir_all(&libraries).expect("a folder");
    let built = guacara_api::testing::plugin_library("guacara-test-stranger");
    std::fs::copy(&built, libraries.join(built.file_name().expect("a name"))).expect("copied");
    let path = dir.join("guacara.toml");
    std::fs::write(&path, "libraries = [\"libraries\"]\n").expect("written");
    path
}

/// The library file in the folder [`config`] made.
fn library(config: &Path) -> String {
    let folder = config.parent().expect("a folder").join("libraries");
    let mut files = std::fs::read_dir(folder).expect("listed");
    let file = files.next().expect("one").expect("read");
    file.path().display().to_string()
}

#[test]
fn a_library_is_added_while_the_app_runs_and_kept() {
    let config = config("added");
    std::fs::write(&config, "").expect("written");
    let open = || {
        AppProvider::try_from(AppSettings {
            config: Some(config.display().to_string()),
            ..AppSettings::default()
        })
        .expect("opens")
    };
    let offers = |app: &AppProvider| {
        let offered = app.providers().expect("answers").providers;
        offered.iter().any(|row| row.id == "cupboard")
    };
    let app = open();
    assert!(!offers(&app));

    let nothing = config.with_file_name("nothing.dll").display().to_string();
    for (path, outcome) in [
        ("cupboard.dll", Outcome::Refused),
        (nothing.as_str(), Outcome::Refused),
        (&config.display().to_string(), Outcome::Refused),
    ] {
        let refused = app.add_library(path).expect("answers");
        assert_eq!(refused.outcome, outcome);
        assert!(refused.why.is_some_and(|why| !why.is_empty()), "{path}");
    }
    assert!(app.config().expect("answers").libraries.is_empty());

    let library = library(&config);
    let added = app.add_library(&library).expect("answers");
    assert_eq!(added.outcome, Outcome::Done, "{:?}", added.why);
    assert!(offers(&app), "at once");
    assert_eq!(
        app.add_library(&library).expect("answers").outcome,
        Outcome::Conflict
    );
    assert_eq!(app.config().expect("answers").libraries, [library.as_str()]);
    assert!(offers(&open()), "and when the app next starts");

    let gone = app.remove_library(&library).expect("answers");
    assert_eq!(gone.outcome, Outcome::Done);
    assert!(offers(&app), "what is loaded stays");
    assert!(!offers(&open()));
    let again = app.add_library(&library).expect("answers");
    assert_eq!(again.outcome, Outcome::Done, "{:?}", again.why);
}

#[test]
fn a_provider_nobody_named_works_as_one_built_in() {
    let config = config("walk");
    let app = AppProvider::try_from(AppSettings {
        config: Some(config.display().to_string()),
        ..AppSettings::default()
    })
    .expect("opens");

    let offered = app.providers().expect("answers").providers;
    let row = offered
        .iter()
        .find(|row| row.id == "cupboard")
        .expect("it is offered");
    assert!(row.available, "{:?}", row.why);
    assert!(row.settings.is_some(), "a form is drawn from its settings");
    assert!(row.machine.is_none() && !row.demonstration);

    let saved = app
        .save_instance(SavingInstance {
            name: "kitchen".to_owned(),
            previous: None,
            provider: "cupboard".to_owned(),
            settings: Some(map(&[("room", text("kitchen")), ("shelf", text("lower"))])),
            unlock_with: None,
        })
        .expect("answers");
    let saved = Saved::from_value(&saved).expect("a Saved");
    assert_eq!(saved.outcome, Outcome::Done, "{:?}", saved.why);

    let held = app.state("kitchen").expect("answers");
    assert_eq!(held.state, State::Locked);
    assert!(held.takes_secret && held.can_act && held.can_place && !held.relays);
    assert_eq!(held.title.as_deref(), Some("The cupboard in the kitchen"));

    let unlock = |secret: Option<&str>, input: Option<Value>| {
        let request = Unlocking {
            secret: secret.map(|secret| Secret::new(secret.to_owned())),
            input,
        };
        Unlocked::from_value(&app.unlock("kitchen", request).expect("answers"))
            .expect("an Unlocked")
    };
    let asked = unlock(Some("sesame"), None);
    assert_eq!(asked.outcome, Outcome::NeedsInput);
    assert!(
        asked.form.is_some(),
        "its second step is drawn from its own form"
    );
    let open = unlock(None, Some(map(&[("answer", text("a bottle"))])));
    assert_eq!(open.outcome, Outcome::Done, "{:?}", open.why);

    let places = app.places("kitchen").expect("answers").places;
    assert_eq!(places.len(), 2);
    let items = app
        .list("kitchen", Listing::default())
        .expect("answers")
        .items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, "jam");
    let stir = items[0]
        .actions
        .iter()
        .find(|action| action.name == "stir")
        .expect("its action");
    assert!(stir.form.is_some(), "its action is drawn from its own form");

    let recipe = app
        .read_field("secret:kitchen/jar#recipe")
        .expect("answers");
    let recipe = Revealed::from_value(&recipe).expect("a Revealed");
    assert_eq!(recipe.outcome, Outcome::Done, "{:?}", recipe.why);

    let stirred = app
        .act(
            "kitchen",
            Acting {
                item: Some("jar".to_owned()),
                action: "stir".to_owned(),
                input: Some(map(&[("times", Value::from(3_u64))])),
            },
        )
        .expect("answers");
    let stirred = Acted::from_value(&stirred).expect("an Acted");
    assert_eq!(stirred.outcome, Outcome::Done, "{:?}", stirred.why);
    let status = stirred.item.and_then(|item| item.status);
    assert_eq!(status.as_deref(), Some("stirred 3 times"));
}
