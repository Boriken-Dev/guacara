//! The committed documents are what this build describes: the app's Dart code is generated from them.

use std::path::Path;

use guacara_app::*;
use guatiao::library::kind::kind_document;
use guatiao::schema::{FieldRef, SchemaRef};
use guatiao::{Alloc, Schema, Value};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

fn held(name: &str, value: &Value) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("describes")
        .join(name);
    let mut fresh = json::to_string_pretty(value, Presentation::new()).expect("written");
    fresh.push('\n');
    if std::env::var_os("GUACARA_WRITE_DESCRIBES").is_some() {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
        std::fs::write(&path, &fresh).expect("the document is written");
    }
    let committed = std::fs::read_to_string(&path).expect("the document is committed");
    assert!(
        committed.replace("\r\n", "\n") == fresh,
        "{name} is not what this build describes. Write it again, and the app's code from it:\n  \
         GUACARA_WRITE_DESCRIBES=1 cargo test -p guacara-app --test describes\n  \
         dart run tool/generate.dart (in app)"
    );
}

/// Every setting a form draws has a title: without one its box has no name.
fn titled<'a>(fields: impl Iterator<Item = FieldRef<'a>>, at: &str) {
    for field in fields {
        let at = format!("{at}.{}", field.key());
        assert!(!field.title().is_empty(), "{at} has no title");
        titled(
            Box::new(field.kind().fields()) as Box<dyn Iterator<Item = FieldRef<'a>>>,
            &at,
        );
        titled(
            Box::new(field.kind().items().fields()) as Box<dyn Iterator<Item = FieldRef<'a>>>,
            &at,
        );
    }
}

fn schema<T: Schema>() -> Value {
    T::schema_in(Alloc::rust()).expect("it describes itself")
}

#[test]
fn the_committed_documents_are_what_this_build_describes() {
    let kinds = json::from_str(&kind_document(KINDS), Alloc::rust(), Presentation::new())
        .expect("a description is JSON");
    held("guacara_app.kinds.json", &kinds);
    held("app_settings.schema.json", &schema::<AppSettings>());
    held("config.schema.json", &schema::<Config>());
    held("providers.schema.json", &schema::<Providers>());
    held("instances.schema.json", &schema::<Instances>());
    held("instance_row.schema.json", &schema::<InstanceRow>());
    held("unlocking.schema.json", &schema::<Unlocking>());
    held("unlocked.schema.json", &schema::<Unlocked>());
    held("listing.schema.json", &schema::<Listing>());
    held("items.schema.json", &schema::<Items>());
    held("item.schema.json", &schema::<Item>());
    held("places.schema.json", &schema::<Places>());
    held("looked.schema.json", &schema::<Looked>());
    held("revealed.schema.json", &schema::<Revealed>());
    held("writing.schema.json", &schema::<Writing>());
    held("removing.schema.json", &schema::<Removing>());
    held("written.schema.json", &schema::<Written>());
    held("acting.schema.json", &schema::<Acting>());
    held("acted.schema.json", &schema::<Acted>());
    held("generating.schema.json", &schema::<Generating>());
    held("generated.schema.json", &schema::<Generated>());
    held("instance_form.schema.json", &schema::<InstanceForm>());
    held("saving_instance.schema.json", &schema::<SavingInstance>());
    held("saved.schema.json", &schema::<Saved>());
    held("routes.schema.json", &schema::<Routes>());
    held("saving_route.schema.json", &schema::<SavingRoute>());
    held("web.schema.json", &schema::<Web>());
    held("key_made.schema.json", &schema::<KeyMade>());
    held("browsers.schema.json", &schema::<Browsers>());
    held("browser_setup.schema.json", &schema::<BrowserSetup>());
    held("sharing.schema.json", &schema::<Sharing>());
    held("ssh_keys.schema.json", &schema::<SshKeys>());
    held("machines.schema.json", &schema::<Machines>());
    held("nearby.schema.json", &schema::<Nearby>());
    held("machine.schema.json", &schema::<Machine>());
    held("ways.schema.json", &schema::<Ways>());
    held("serving.schema.json", &schema::<Serving>());
    held("programs.schema.json", &schema::<Programs>());
    held("program.schema.json", &schema::<Program>());
    held("pairing_request.schema.json", &schema::<PairingRequest>());
    held("pairing.schema.json", &schema::<Pairing>());
    held("agents.schema.json", &schema::<Agents>());
}

/// The schemas the app draws as forms, as the library serves them: each provider's settings and the form of each
/// action the memory provider offers. The app's tests walk these for secrets drawn as plain text.
#[test]
fn the_forms_the_app_draws_are_what_this_build_serves() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("guacara-app-forms");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a directory");
    let config = dir.join("guacara.cfg");
    let libraries = dir.join("libraries");
    std::fs::create_dir_all(&libraries).expect("a folder");
    let built = guacara_api::testing::plugin_library("guacara-test-stranger");
    std::fs::copy(&built, libraries.join(built.file_name().expect("a name"))).expect("copied");
    std::fs::write(
        &config,
        "libraries = [\"libraries\"]\n\
         [instances.vault]\nprovider = \"guacara_secrets_memory\"\n\
         [instances.vault.settings]\npassword = \"forms-password\"\n\
         [[instances.vault.settings.items]]\nid = \"deploy\"\nlendable = true\n\
         fields = [{ name = \"token\", value = \"lent\" }]\n\
         [instances.new]\nprovider = \"file\"\n\
         [instances.new.settings]\npath = \"new.sealed\"\ncreate = true\n",
    )
    .expect("written");
    let app = AppProvider::try_from(AppSettings {
        config: Some(config.display().to_string()),
        ..AppSettings::default()
    })
    .expect("opens");

    let providers = app.providers().expect("answers").providers;
    for id in [
        "guacara_secrets_memory",
        "system",
        "bitwarden",
        "file",
        "remote",
        "cupboard",
    ] {
        let row = providers.iter().find(|row| row.id == id).expect("offered");
        let settings = row.settings.as_ref().expect("a settings schema");
        held(&format!("forms/settings.{id}.json"), settings);
        // The one of the tests is a provider whose author gave no titles.
        if id != "cupboard" {
            titled(SchemaRef::new(settings).expect("a schema").fields(), id);
        }
    }

    let kinds = app.routes().expect("answers").kinds;
    let proxy = kinds.iter().find(|kind| kind.id == "manual");
    let settings = proxy.and_then(|kind| kind.settings.as_ref());
    let settings = settings.expect("a route by a proxy that is named");
    held("forms/route.manual.json", settings);
    titled(
        SchemaRef::new(settings).expect("a schema").fields(),
        "manual",
    );

    let unlocked = app
        .unlock(
            "vault",
            Unlocking {
                secret: Some(guatiao::Secret::new("forms-password".to_owned())),
                input: None,
            },
        )
        .expect("answers");
    let unlocked = <Unlocked as guatiao::FromValue>::from_value(&unlocked).expect("an Unlocked");
    assert_eq!(unlocked.outcome, Outcome::Done);
    let mut actions = app.state("vault").expect("answers").actions;
    let items = app.list("vault", Listing::default()).expect("answers");
    actions.extend(items.items.into_iter().flat_map(|item| item.actions));
    let mut drawn = 0;
    for action in &actions {
        if let Some(form) = &action.form {
            held(&format!("forms/action.memory.{}.json", action.name), form);
            drawn += 1;
        }
    }
    assert!(
        drawn > 0,
        "the memory provider offers an action with a form"
    );

    // A file instance whose file is not there yet offers to make it: the form of its password.
    let new = app.state("new").expect("answers");
    let set_up = new
        .actions
        .iter()
        .find(|action| action.name == "set_up")
        .and_then(|action| action.form.as_ref())
        .expect("a file not made yet offers set_up with a form");
    held("forms/action.file.set_up.json", set_up);
}
