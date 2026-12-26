//! SSH keys made for one test, and the items that hold them. None is kept in the repository.
#![allow(dead_code)]

use guacara_api::guatiao::Secret;
use guacara_secrets_memory::{SeedField, SeedItem};
use ssh_key::getrandom::SysRng;
use ssh_key::rand_core::UnwrapErr;
use ssh_key::{Algorithm, LineEnding, PrivateKey};

pub fn made(algorithm: Algorithm) -> PrivateKey {
    PrivateKey::random(&mut UnwrapErr(SysRng), algorithm).expect("a key")
}

pub fn field(name: &str, value: &str, public: bool) -> SeedField {
    SeedField {
        name: name.to_owned(),
        value: Secret::new(value.to_owned()),
        kind: String::new(),
        public,
    }
}

/// An item of kind `key` that holds `key`, with its public half beside it when `public`.
pub fn item(id: &str, key: &PrivateKey, public: bool) -> SeedItem {
    let mut fields = vec![field(
        "private_key",
        &key.to_openssh(LineEnding::LF).expect("text"),
        false,
    )];
    if public {
        let text = key.public_key().to_openssh().expect("text");
        fields.push(field("public_key", &text, true));
    }
    SeedItem {
        id: id.to_owned(),
        kind: "key".to_owned(),
        fields,
        ..SeedItem::default()
    }
}
