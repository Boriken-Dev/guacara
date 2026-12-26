//! Which fields of an item are a login's user name, password and one-time code.

use guacara_api::{FieldInfo, ItemInfo};

/// The kind of item a browser is offered.
pub const KIND: &str = "login";

/// The names a user name goes by, the most usual first.
const USERNAMES: [&str; 5] = ["username", "user", "login", "email", "e-mail"];

/// The field that holds the user name.
#[must_use]
pub fn username(item: &ItemInfo) -> Option<&FieldInfo> {
    USERNAMES.iter().find_map(|name| {
        item.fields.iter().find(|field| {
            field.name.eq_ignore_ascii_case(name) && field.kind == "text" && is_text(field)
        })
    })
}

/// The field that holds the password: the main field when it is one, else the field of that name.
#[must_use]
pub fn password(item: &ItemInfo) -> Option<&FieldInfo> {
    let is_password = |field: &&FieldInfo| field.kind == "password" && is_text(field);
    item.fields
        .iter()
        .filter(|field| field.main)
        .find(is_password)
        .or_else(|| {
            item.fields
                .iter()
                .filter(|field| field.name.eq_ignore_ascii_case("password"))
                .find(is_password)
        })
}

/// The field that answers the one-time code of the moment. Never the seed it comes from.
#[must_use]
pub fn code(item: &ItemInfo) -> Option<&FieldInfo> {
    item.fields.iter().find(|field| field.kind == "totp")
}

fn is_text(field: &FieldInfo) -> bool {
    field.encoding.is_none()
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    fn item(fields: alloc::vec::Vec<FieldInfo>) -> ItemInfo {
        ItemInfo::new("x", KIND).with_fields(fields, vec![])
    }

    fn main(name: &str, kind: &str) -> FieldInfo {
        let mut field = FieldInfo::new(name, kind);
        field.main = true;
        field
    }

    #[test]
    fn a_login_s_fields_are_found_by_what_they_are() {
        let item = item(vec![
            FieldInfo::new("email", "text"),
            FieldInfo::new("Username", "text"),
            FieldInfo::new("seed", "totp_seed"),
            FieldInfo::new("totp", "totp"),
            FieldInfo::new("password", "password"),
            main("pin", "password"),
        ]);
        assert_eq!(username(&item).map(|f| f.name.as_str()), Some("Username"));
        assert_eq!(password(&item).map(|f| f.name.as_str()), Some("pin"));
        assert_eq!(code(&item).map(|f| f.name.as_str()), Some("totp"));
    }

    #[test]
    fn a_key_or_a_seed_is_never_taken_for_a_password_or_a_code() {
        let mut encoded = FieldInfo::new("password", "password");
        encoded.encoding = Some("base64".into());
        let item = item(vec![
            main("key", "key"),
            encoded,
            FieldInfo::new("seed", "totp_seed"),
            FieldInfo::new("username", "password"),
        ]);
        assert!(password(&item).is_none());
        assert!(code(&item).is_none());
        assert!(
            username(&item).is_none(),
            "a hidden field is not a user name"
        );
    }
}
