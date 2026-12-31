//! The app's kind over the memory provider: the walk the app makes, the configuration it writes, and that no value
//! reaches an answer that is not a value's.

use std::path::{Path, PathBuf};

use guacara::Settings;
use guacara_app::{
    Acted, Acting, App, AppProvider, AppSettings, Generated, Generating, Listing, NewField,
    Outcome, PLACEHOLDER, Removing, Revealed, SameVault, Saved, SavingInstance, SavingRoute, State,
    Unlocked, Unlocking, WayTo, Ways, Writing, Written,
};
use guatiao::{FromValue, Secret, ToValue, Value};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

const PASSWORD: &str = "right-horse-7c1";
const SEEDED: &str = "seeded-secret-41d9";

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("guacara-app")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a directory");
    dir
}

/// A configuration with one locked memory instance holding a login and a lendable token.
fn config(dir: &Path) -> PathBuf {
    let path = dir.join("guacara.cfg");
    std::fs::write(
        &path,
        format!(
            "[instances.vault]\nprovider = \"guacara_secrets_memory\"\n\
             [instances.vault.settings]\npassword = \"{PASSWORD}\"\n\
             [[instances.vault.settings.items]]\nid = \"mail\"\ntitle = \"Mail\"\nkind = \"login\"\nhosts = [\"mail.example.test\"]\n\
             fields = [{{ name = \"username\", value = \"ana\", kind = \"text\", public = true }}, {{ name = \"password\", value = \"{SEEDED}\" }}]\n\
             [[instances.vault.settings.items]]\nid = \"deploy\"\ntitle = \"Deploy key\"\nkind = \"token\"\nlendable = true\n\
             fields = [{{ name = \"token\", value = \"lent-value\" }}]\n"
        ),
    )
    .expect("written");
    path
}

fn open(path: &Path) -> AppProvider {
    AppProvider::try_from(AppSettings {
        config: Some(path.display().to_string()),
        ..AppSettings::default()
    })
    .expect("opens")
}

fn text(value: &impl ToValue) -> String {
    json::to_string(&value.to_value().expect("a value"), Presentation::new()).expect("JSON")
}

fn secret(text: &str) -> Secret<String> {
    Secret::new(text.to_owned())
}

fn unlock(app: &AppProvider, password: &str) -> Unlocked {
    let answer = app
        .unlock(
            "vault",
            Unlocking {
                secret: Some(secret(password)),
                input: None,
            },
        )
        .expect("answers");
    Unlocked::from_value(&answer).expect("an Unlocked")
}

fn reveal(app: &AppProvider, reference: &str) -> Revealed {
    Revealed::from_value(&app.read_field(reference).expect("answers")).expect("a Revealed")
}

#[test]
fn the_walk_of_the_app_locked_unlocked_listed_revealed_locked() {
    let dir = dir("walk");
    let app = open(&config(&dir));
    let config = app.config().expect("answers");
    assert!(config.problem.is_none(), "{:?}", config.problem);

    let rows = app.instances().expect("answers").instances;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "vault");
    assert_eq!(rows[0].provider_name, "Memory");
    assert_eq!(rows[0].state, State::Locked);
    assert!(rows[0].takes_secret && rows[0].can_lock && rows[0].can_write);

    let locked = app.list("vault", Listing::default()).expect("answers");
    assert_eq!(locked.outcome, Outcome::Locked);
    assert!(locked.items.is_empty());

    let wrong = unlock(&app, "wrong");
    assert_eq!(wrong.outcome, Outcome::Refused);
    assert!(!text(&wrong).contains("wrong\""));
    let right = unlock(&app, PASSWORD);
    assert_eq!(right.outcome, Outcome::Done);
    assert_eq!(right.instance.expect("the row").state, State::Unlocked);

    let items = app.list("vault", Listing::default()).expect("answers");
    assert_eq!(items.outcome, Outcome::Done);
    assert_eq!(items.items.len(), 2);
    let mail = items
        .items
        .iter()
        .find(|item| item.id == "mail")
        .expect("mail");
    assert_eq!(mail.reference, "secret:vault/mail");
    assert_eq!(mail.hosts, ["mail.example.test"]);
    assert!(!text(&items).contains(SEEDED));
    let queried = app
        .list(
            "vault",
            Listing {
                query: Some("mail.example".to_owned()),
                ..Listing::default()
            },
        )
        .expect("answers");
    assert_eq!(queried.items.len(), 1);

    let looked = app.look("secret:vault/mail").expect("answers");
    assert_eq!(looked.outcome, Outcome::Done);
    assert_eq!(looked.public.len(), 1);
    assert_eq!(looked.public[0].name, "username");
    assert_eq!(looked.public[0].value, "ana");
    assert!(!text(&looked).contains(SEEDED));

    let revealed = reveal(&app, "secret:vault/mail#password");
    assert_eq!(revealed.outcome, Outcome::Done);
    assert_eq!(revealed.value.expect("a value").expose(), SEEDED);
    assert!(!format!("{:?}", reveal(&app, "secret:vault/mail#password")).contains(SEEDED));
    let main = reveal(&app, "secret:vault/mail");
    assert_eq!(main.value.expect("the main field").expose(), SEEDED);
    let absent = reveal(&app, "secret:vault/mail#nothing");
    assert_eq!(absent.outcome, Outcome::Missing);

    let row = app.lock("vault").expect("answers");
    assert_eq!(row.state, State::Locked);
    assert_eq!(
        reveal(&app, "secret:vault/mail#password").outcome,
        Outcome::Locked
    );
}

#[test]
fn an_item_is_written_changed_and_removed() {
    let dir = dir("write");
    let app = open(&config(&dir));
    unlock(&app, PASSWORD);
    let request = Writing {
        title: Some("Bank".to_owned()),
        kind: Some("login".to_owned()),
        hosts: Some(vec!["bank.example.test".to_owned()]),
        fields: vec![
            NewField {
                name: "username".to_owned(),
                value: secret("ana"),
                public: true,
                kind: Some("text".to_owned()),
            },
            NewField {
                name: "password".to_owned(),
                value: secret("typed-in-the-form"),
                public: false,
                kind: None,
            },
        ],
        ..Writing::default()
    };
    let written =
        Written::from_value(&app.write("vault", request).expect("answers")).expect("a Written");
    assert_eq!(written.outcome, Outcome::Done);
    let id = written.item.expect("named by the provider");
    let reference = format!("secret:vault/{id}");
    assert_eq!(
        reveal(&app, &format!("{reference}#password"))
            .value
            .expect("kept")
            .expose(),
        "typed-in-the-form"
    );

    // Fields not named stay; a stale revision is a conflict.
    let change = Writing {
        item: Some(id.clone()),
        title: Some("Bank account".to_owned()),
        expect: Some("not-the-revision".to_owned()),
        ..Writing::default()
    };
    let stale = Written::from_value(&app.write("vault", change).expect("answers")).unwrap();
    assert_eq!(stale.outcome, Outcome::Conflict);
    let change = Writing {
        item: Some(id.clone()),
        title: Some("Bank account".to_owned()),
        expect: written.revision.clone(),
        drop: vec!["username".to_owned()],
        ..Writing::default()
    };
    let changed = Written::from_value(&app.write("vault", change).expect("answers")).unwrap();
    assert_eq!(changed.outcome, Outcome::Done);
    let looked = app.look(&reference).expect("answers");
    assert_eq!(
        looked.item.expect("there").title.as_deref(),
        Some("Bank account")
    );
    assert!(looked.public.is_empty());

    let removed = app
        .remove(&reference, Removing::default())
        .expect("answers");
    assert_eq!(removed.outcome, Outcome::Done);
    assert_eq!(
        app.look(&reference).expect("answers").outcome,
        Outcome::Missing
    );
    assert!(app.look("no reference").is_err());
}

#[test]
fn an_item_is_put_in_a_folder_and_found_under_it() {
    let dir = dir("places");
    let app = open(&config(&dir));
    let locked = app.places("vault").expect("answers");
    assert_eq!(locked.outcome, Outcome::Locked);
    let row = unlock(&app, PASSWORD).instance.expect("the row");
    assert!(row.can_place && row.can_write_places);
    let request = Writing {
        item: Some("mail".to_owned()),
        places: Some(vec!["Work/Mail".to_owned(), "Shared/a\\/b".to_owned()]),
        ..Writing::default()
    };
    let written = Written::from_value(&app.write("vault", request).expect("answers")).unwrap();
    assert_eq!(written.outcome, Outcome::Done, "{:?}", written.why);

    let places = app.places("vault").expect("answers");
    assert_eq!(places.outcome, Outcome::Done);
    let texts: Vec<&str> = places.places.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, ["Shared", "Shared/a\\/b", "Work", "Work/Mail"]);
    assert_eq!(places.places[1].segments, ["Shared", "a/b"]);
    assert_eq!(places.places[3].items, Some(1));
    assert_eq!(places.places[3].kind.as_deref(), Some("folder"));

    let under = |text: &str, deep: bool| -> Vec<String> {
        let listing = Listing {
            under: Some(text.to_owned()),
            deep,
            ..Listing::default()
        };
        let items = app.list("vault", listing).expect("answers");
        items.items.into_iter().map(|item| item.id).collect()
    };
    assert!(under("Work", false).is_empty());
    assert_eq!(under("Work", true), ["mail"]);
    assert_eq!(under(&places.places[1].text, false), ["mail"]);
    assert_eq!(under("/", false), ["deploy"]);
    let looked = app.look("secret:vault/mail").expect("answers");
    let spots = looked.item.expect("there").places;
    assert_eq!(spots[0].text, "Work/Mail");
    assert_eq!(spots[1].segments, ["Shared", "a/b"]);
}

#[test]
fn a_check_out_is_held_by_the_library_and_read_under() {
    let dir = dir("lease");
    let app = open(&config(&dir));
    unlock(&app, PASSWORD);
    let act = |action: &str| {
        Acted::from_value(
            &app.act(
                "vault",
                Acting {
                    item: Some("deploy".to_owned()),
                    action: action.to_owned(),
                    input: None,
                },
            )
            .expect("answers"),
        )
        .expect("an Acted")
    };
    let out = act("check_out");
    assert_eq!(out.outcome, Outcome::Done);
    assert!(out.leased);
    assert!(
        app.look("secret:vault/deploy")
            .unwrap()
            .item
            .unwrap()
            .leased
    );
    let read = reveal(&app, "secret:vault/deploy#token");
    assert_eq!(read.value.expect("read").expose(), "lent-value");
    assert!(read.expires_in.is_some(), "read under the lease");
    let back = act("check_in");
    assert_eq!(back.outcome, Outcome::Done);
    assert!(!back.leased);
}

#[test]
fn a_password_is_generated_in_the_library() {
    let dir = dir("generate");
    let app = open(&config(&dir));
    let generated = Generated::from_value(
        &app.generate(Generating {
            length: 32,
            ..Generating::default()
        })
        .expect("made"),
    )
    .expect("a Generated");
    assert_eq!(generated.value.expose().len(), 32);
    assert!(
        app.generate(Generating {
            length: 2,
            ..Generating::default()
        })
        .is_err()
    );
}

fn save(app: &AppProvider, request: SavingInstance) -> Saved {
    Saved::from_value(&app.save_instance(request).expect("answers")).expect("a Saved")
}

fn memory_settings(password: &str) -> Value {
    let mut map = guatiao::Map::new();
    map.set("password", password);
    Value::from(map)
}

#[test]
fn instances_are_saved_to_the_file_with_secrets_as_references_only() {
    let dir = dir("save");
    let path = config(&dir);
    let app = open(&path);

    let providers = app.providers().expect("answers").providers;
    let memory = providers
        .iter()
        .find(|p| p.id == "guacara_secrets_memory")
        .expect("built in");
    assert!(memory.available && memory.settings.is_some());

    // A secret typed into the settings is refused, naming the setting and never the value.
    let refused = save(
        &app,
        SavingInstance {
            name: "keys".to_owned(),
            provider: "guacara_secrets_memory".to_owned(),
            settings: Some(memory_settings("typed-password-55")),
            ..SavingInstance::default()
        },
    );
    assert_eq!(refused.outcome, Outcome::Refused);
    let why = refused.why.expect("why");
    assert!(
        why.contains("password") && !why.contains("typed-password-55"),
        "{why}"
    );
    assert!(!std::fs::read_to_string(&path).unwrap().contains("keys"));

    let done = save(
        &app,
        SavingInstance {
            name: "keys".to_owned(),
            provider: "guacara_secrets_memory".to_owned(),
            settings: Some(memory_settings("secret:vault/mail#password")),
            ..SavingInstance::default()
        },
    );
    assert_eq!(done.outcome, Outcome::Done, "{:?}", done.why);
    let written = Settings::from_file(&path).expect("reads back");
    assert!(written.instances.contains_key("keys"));
    assert!(written.instances.contains_key("vault"));
    assert_eq!(app.instances().unwrap().instances.len(), 2);

    let taken = save(
        &app,
        SavingInstance {
            name: "vault".to_owned(),
            provider: "guacara_secrets_memory".to_owned(),
            ..SavingInstance::default()
        },
    );
    assert_eq!(taken.outcome, Outcome::Conflict);

    // A reference names where a secret is kept and is no secret: the form shows it, and giving it back keeps it.
    let form = app.instance_settings("keys").expect("answers");
    let shown = json::to_string(&form.settings, Presentation::new()).unwrap();
    assert!(shown.contains("secret:vault/mail#password"), "{shown}");
    assert!(!shown.contains("guacara-held"), "{shown}");
    let renamed = save(
        &app,
        SavingInstance {
            name: "keys2".to_owned(),
            previous: Some("keys".to_owned()),
            provider: form.provider.clone(),
            settings: Some(form.settings.clone_in(guatiao::Alloc::rust()).unwrap()),
            unlock_with: None,
            route: None,
            passes_on: None,
            passes_on_keys: None,
            signs_sha1: None,
        },
    );
    assert_eq!(renamed.outcome, Outcome::Done, "{:?}", renamed.why);
    let written = Settings::from_file(&path).expect("reads back");
    assert!(!written.instances.contains_key("keys"));
    let kept = &written.instances["keys2"].settings;
    let kept = json::to_string(
        &Value::from(kept.clone_in(guatiao::Alloc::rust()).unwrap()),
        Presentation::new(),
    )
    .unwrap();
    assert!(kept.contains("secret:vault/mail#password"), "{kept}");

    // The file's own instance holds its password as a value: kept as it was, it is still refused.
    let vault = app.instance_settings("vault").expect("answers");
    assert!(
        !json::to_string(&vault.settings, Presentation::new())
            .unwrap()
            .contains(PASSWORD)
    );
    let again = save(
        &app,
        SavingInstance {
            name: "vault".to_owned(),
            previous: Some("vault".to_owned()),
            provider: vault.provider.clone(),
            settings: Some(vault.settings.clone_in(guatiao::Alloc::rust()).unwrap()),
            unlock_with: None,
            route: None,
            passes_on: None,
            passes_on_keys: None,
            signs_sha1: None,
        },
    );
    assert_eq!(again.outcome, Outcome::Refused);
    assert!(!again.why.unwrap().contains(PASSWORD));
    assert_eq!(PLACEHOLDER, vault.placeholder);

    let removed = app.remove_instance("keys2").expect("answers");
    assert_eq!(removed.outcome, Outcome::Done);
    assert!(
        !Settings::from_file(&path)
            .unwrap()
            .instances
            .contains_key("keys2")
    );
    assert_eq!(
        app.remove_instance("keys2").unwrap().outcome,
        Outcome::Missing
    );
}

#[test]
fn a_file_that_does_not_read_is_told_and_never_written() {
    let dir = dir("broken");
    let path = dir.join("guacara.cfg");
    std::fs::write(&path, "this is [ not toml").unwrap();
    let app = open(&path);
    assert!(app.config().unwrap().problem.is_some());
    assert!(app.instances().unwrap().instances.is_empty());
    let saved = save(
        &app,
        SavingInstance {
            name: "m".to_owned(),
            provider: "guacara_secrets_memory".to_owned(),
            ..SavingInstance::default()
        },
    );
    assert_eq!(saved.outcome, Outcome::Unavailable);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "this is [ not toml"
    );

    // A file that is not there is no instances, and the first save makes it.
    let fresh = dir.join("fresh").join("guacara.cfg");
    let app = open(&fresh);
    assert!(app.config().unwrap().problem.is_none());
    let saved = save(
        &app,
        SavingInstance {
            name: "m".to_owned(),
            provider: "guacara_secrets_memory".to_owned(),
            ..SavingInstance::default()
        },
    );
    assert_eq!(saved.outcome, Outcome::Done, "{:?}", saved.why);
    assert!(fresh.is_file());
}

#[test]
fn one_file_kept_as_two_vaults_is_told_to_be_one() {
    let dir = dir("ways");
    let path = dir.join("guacara.cfg");
    let file = dir.join("kept.vault").display().to_string();
    let kept = |name: &str| {
        format!(
            "[instances.{name}]\nprovider = \"file\"\n[instances.{name}.settings]\npath = '{file}'\ncreate = true\n"
        )
    };
    std::fs::write(&path, kept("one") + &kept("two")).expect("written");
    let app = open(&path);
    let mut form = guatiao::Map::new();
    form.set("password", PASSWORD);
    let made = app.act(
        "one",
        Acting {
            action: "set_up".to_owned(),
            input: Some(Value::from(form)),
            ..Acting::default()
        },
    );
    let made = Acted::from_value(&made.expect("answers")).expect("an Acted");
    assert_eq!(made.outcome, Outcome::Done, "{:?}", made.why);
    let unlock = |vault: &str| {
        let secret = Some(secret(PASSWORD));
        let answer = app.unlock(
            vault,
            Unlocking {
                secret,
                input: None,
            },
        );
        let answer = Unlocked::from_value(&answer.expect("answers")).expect("an Unlocked");
        assert_eq!(answer.outcome, Outcome::Done);
    };
    unlock("one");
    let written = app.write(
        "one",
        Writing {
            title: Some("Mail".to_owned()),
            ..Writing::default()
        },
    );
    let written = Written::from_value(&written.expect("answers")).expect("a Written");
    assert_eq!(written.outcome, Outcome::Done, "{:?}", written.why);
    assert_eq!(app.ways().expect("answers"), Ways::default());
    unlock("two");
    let way = |vault: &str| WayTo {
        vault: vault.to_owned(),
        within: String::new(),
    };
    let same = SameVault {
        ways: vec![way("one"), way("two")],
    };
    assert_eq!(app.ways().expect("answers").same, [same]);
}

#[test]
fn a_route_is_kept_named_by_a_vault_renamed_and_removed() {
    let dir = dir("routes");
    let path = config(&dir);
    let app = open(&path);
    let there = app.routes().expect("answers");
    assert!(there.routes.is_empty());
    let kind = |id: &str| there.kinds.iter().find(|kind| kind.id == id).expect(id);
    assert!(kind("direct").ready && !kind("manual").ready && !kind("system").ready);
    assert_eq!(kind("manual").references, ["password_secret"]);

    let settings = |proxy: &str| {
        let mut map = guatiao::Map::new();
        map.set("http_proxy", proxy);
        map.set("user", "ana");
        map.set("password_secret", "secret:vault/deploy#token");
        Some(Value::from(map))
    };
    let keep = |name: &str, previous: Option<&str>, proxy: &str| {
        app.save_route(SavingRoute {
            name: name.to_owned(),
            previous: previous.map(str::to_owned),
            kind: "manual".to_owned(),
            settings: settings(proxy),
        })
        .expect("answers")
    };
    assert_eq!(
        keep("direct", None, "proxy.example:1").outcome,
        Outcome::Conflict
    );
    let saved = keep("office", None, "proxy.example:8080");
    assert_eq!(saved.outcome, Outcome::Done, "{:?}", saved.why);

    let vault = |route: Option<&str>| {
        let form = app.instance_settings("vault").expect("answers");
        let request = SavingInstance {
            name: "work".to_owned(),
            previous: app
                .instance_settings("work")
                .is_ok()
                .then(|| "work".to_owned()),
            provider: form.provider,
            route: route.map(str::to_owned),
            ..SavingInstance::default()
        };
        Saved::from_value(&app.save_instance(request).expect("answers")).expect("a Saved")
    };
    assert_eq!(vault(Some("nowhere")).outcome, Outcome::Refused);
    let saved = vault(Some("office"));
    assert_eq!(saved.outcome, Outcome::Done, "{:?}", saved.why);
    assert_eq!(vault(None).outcome, Outcome::Done);
    let route = || app.instance_settings("work").expect("answers").route;
    assert_eq!(route().as_deref(), Some("office"), "absent leaves it");

    let refused = app.remove_route("office").expect("answers");
    assert_eq!(refused.outcome, Outcome::Refused);
    assert!(refused.why.expect("why").contains("work"));

    let saved = keep("hq", Some("office"), "other.example:8080");
    assert_eq!(saved.outcome, Outcome::Done, "{:?}", saved.why);
    assert_eq!(route().as_deref(), Some("hq"));
    let rows = app.routes().expect("answers").routes;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].name.as_str(), rows[0].used_by.as_slice()),
        ("hq", ["work".to_owned()].as_slice())
    );
    assert!(text(&rows[0]).contains("other.example"));

    let again = open(&path);
    assert_eq!(
        again.routes().expect("answers").routes.len(),
        1,
        "it is in the file"
    );
    assert_eq!(vault(Some("")).outcome, Outcome::Done);
    assert_eq!(
        app.remove_route("hq").expect("answers").outcome,
        Outcome::Done
    );
    assert!(open(&path).routes().expect("answers").routes.is_empty());
}
