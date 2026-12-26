//! What an item says of itself: its fields' kinds, its main field, what a listing shows, and which items a search keeps.

use guacara_api::guatiao::Secret;
use guacara_api::{Field, FieldInfo, ItemInfo};

use crate::record::{Record, StoredField};

/// The kind a field has when the request names none, chosen from its name.
pub(crate) fn field_kind(name: &str) -> String {
    match name {
        "password" => "password",
        "url" => "url",
        "totp" => "totp",
        "totp_seed" => "totp_seed",
        "private_key" => "key",
        _ => "text",
    }
    .to_owned()
}

/// Whether a read that names no field may answer `field`: never a seed or a private key.
fn may_be_main(field: &StoredField) -> bool {
    field.kind != "totp_seed" && field.kind != "key"
}

/// The field a read that names none reads: the password, else the first secret field that is no seed or key.
pub(crate) fn main_field(record: &Record) -> Option<&str> {
    record
        .fields
        .iter()
        .find(|field| field.name == "password" && may_be_main(field))
        .or_else(|| {
            record
                .fields
                .iter()
                .find(|field| !field.public && may_be_main(field))
        })
        .map(|field| field.name.as_str())
}

/// A stored field as the field a read answers.
pub(crate) fn field_of(stored: &StoredField) -> Field {
    let mut field = Field::new(stored.name.as_str(), stored.value.expose().as_str());
    field.kind = Some(stored.kind.clone());
    field.public = stored.public;
    field.encoding.clone_from(&stored.encoding);
    field
}

/// A field a write names, as it is kept.
pub(crate) fn stored_of(field: Field) -> StoredField {
    let Field {
        name,
        value,
        kind,
        public,
        encoding,
        ..
    } = field;
    StoredField {
        kind: kind.unwrap_or_else(|| field_kind(&name)),
        name,
        value: Secret::new(value.expose().clone()),
        public,
        encoding,
    }
}

/// Whether the id, the title or a host holds `query`, without regard to case.
pub(crate) fn holds(id: &str, record: &Record, query: &str) -> bool {
    let query = query.to_lowercase();
    id.to_lowercase().contains(&query)
        || record
            .title
            .as_ref()
            .is_some_and(|title| title.to_lowercase().contains(&query))
        || record
            .hosts
            .iter()
            .any(|host| host.to_lowercase().contains(&query))
}

/// Whether one of the item's hosts is `host`, compared as names without regard to case.
pub(crate) fn is_for(record: &Record, host: &str) -> bool {
    record
        .hosts
        .iter()
        .any(|name| name.eq_ignore_ascii_case(host))
}

/// A listing's line for an item: names, kinds and its revision, never a value.
pub(crate) fn info(id: &str, record: &Record, revision: u64) -> ItemInfo {
    let main = main_field(record);
    let fields = record
        .fields
        .iter()
        .map(|field| {
            let mut info = FieldInfo::new(field.name.as_str(), field.kind.as_str());
            info.public = field.public;
            info.main = main == Some(field.name.as_str());
            info.encoding.clone_from(&field.encoding);
            info
        })
        .collect();
    ItemInfo::new(id, record.kind.as_str())
        .with_title(record.title.clone())
        .with_fields(fields, record.hosts.clone())
        .with_revision(revision.to_string())
}
