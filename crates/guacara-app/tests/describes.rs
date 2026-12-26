//! The committed documents are what this build describes: the app's Dart code is generated from them.

use std::path::Path;

use guacara_app::*;
use guatiao::library::kind::kind_document;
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
}
