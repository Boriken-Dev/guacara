//! A provider the app was never told of, loaded as a library the configuration names: its form, its two-step unlock,
//! its places, items of a kind of its own and its action all reach the app, with nothing written for it.

use std::path::{Path, PathBuf};

use guacara_app::{
    Acted, Acting, App, AppProvider, AppSettings, Listing, Outcome, PLACEHOLDER, Revealed, Saved,
    SavingInstance, State, Unlocked, Unlocking,
};
use guatiao::{FromValue, List, Map, Secret, Value};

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
    let path = dir.join("guacara.cfg");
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
    assert!(row.machine.is_none() && row.makes_store.is_none() && !row.demonstration);

    let saved = app
        .save_instance(SavingInstance {
            name: "kitchen".to_owned(),
            previous: None,
            provider: "cupboard".to_owned(),
            settings: Some(map(&[("room", text("kitchen")), ("shelf", text("lower"))])),
            unlock_with: None,
            route: None,
            passes_on: None,
            passes_on_keys: None,
            signs_sha1: None,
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

#[test]
fn a_secret_written_in_the_file_does_not_follow_a_changed_address() {
    let config = config("destination");
    let mut file = std::fs::read_to_string(&config).expect("read");
    file.push_str(
        "[instances.kitchen]\nprovider = \"cupboard\"\n[instances.kitchen.settings]\nroom = \"kitchen\"\n\
         shelf = \"lower\"\ndoor_key = \"key-marker\"\n",
    );
    std::fs::write(&config, file).expect("written");
    let app = AppProvider::try_from(AppSettings {
        config: Some(config.display().to_string()),
        ..AppSettings::default()
    })
    .expect("opens");
    let why = |room: &str| {
        let request = SavingInstance {
            name: "kitchen".to_owned(),
            previous: Some("kitchen".to_owned()),
            provider: "cupboard".to_owned(),
            settings: Some(map(&[
                ("room", text(room)),
                ("shelf", text("lower")),
                ("door_key", text(PLACEHOLDER)),
            ])),
            unlock_with: None,
            route: None,
            passes_on: None,
            passes_on_keys: None,
            signs_sha1: None,
        };
        let saved = Saved::from_value(&app.save_instance(request).expect("answers"));
        let saved = saved.expect("a Saved");
        assert_eq!(saved.outcome, Outcome::Refused);
        let why = saved.why.expect("why");
        assert!(!why.contains("key-marker"), "{why}");
        why
    };
    let moved = "type these again: Door key (because Room changed)";
    assert_eq!(why("cellar"), moved);
    // Unmoved it is put back, and refused for being a value: the app writes references only.
    assert_ne!(why("kitchen"), moved);
}

#[test]
fn an_entry_of_a_list_is_not_given_the_secret_of_the_one_beside_it() {
    let config = config("drawers");
    let mut file = std::fs::read_to_string(&config).expect("read");
    file.push_str(
        "[instances.kitchen]\nprovider = \"cupboard\"\n[instances.kitchen.settings]\nroom = \"kitchen\"\n\
         [[instances.kitchen.settings.drawers]]\nholds = \"spoons\"\nkey = \"first-marker\"\n\
         [[instances.kitchen.settings.drawers]]\nholds = \"spoons\"\nkey = \"second-marker\"\n",
    );
    std::fs::write(&config, file).expect("written");
    let app = AppProvider::try_from(AppSettings {
        config: Some(config.display().to_string()),
        ..AppSettings::default()
    })
    .expect("opens");
    // One of two that look the same was taken out: nobody can tell whose key is meant.
    let left = map(&[("holds", text("spoons")), ("key", text(PLACEHOLDER))]);
    let request = SavingInstance {
        name: "kitchen".to_owned(),
        previous: Some("kitchen".to_owned()),
        provider: "cupboard".to_owned(),
        settings: Some(map(&[
            ("room", text("kitchen")),
            ("drawers", Value::from([left].into_iter().collect::<List>())),
        ])),
        unlock_with: None,
        route: None,
        passes_on: None,
        passes_on_keys: None,
        signs_sha1: None,
    };
    let saved = Saved::from_value(&app.save_instance(request).expect("answers")).expect("a Saved");
    assert_eq!(saved.outcome, Outcome::Refused);
    let why = saved.why.expect("why");
    assert!(why.starts_with("type these again: "), "{why}");
    assert!(!why.contains("marker"), "{why}");
}
