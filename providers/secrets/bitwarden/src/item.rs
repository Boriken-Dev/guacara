//! A Bitwarden item as `bw` prints it, and what it says of itself to a listing and to a read.

use guacara_api::guatiao::{FromValue, Secret};
use guacara_api::{Field, FieldInfo, ItemInfo};

/// One `uris` entry of a login.
#[derive(FromValue, Debug, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
pub(crate) struct Uri {
    pub uri: Option<String>,
}

/// The login of an item.
#[derive(FromValue, Debug, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
pub(crate) struct Login {
    pub username: Option<String>,
    pub password: Option<Secret<String>>,
    pub totp: Option<Secret<String>>,
    pub uris: Option<Vec<Uri>>,
}

/// One custom field of an item.
#[derive(FromValue, Debug, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
pub(crate) struct Custom {
    pub name: Option<String>,
    pub value: Option<Secret<String>>,
}

/// An item of the vault.
#[derive(FromValue, Debug, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
pub(crate) struct Item {
    pub id: String,
    pub name: Option<String>,
    #[map(rename = "type")]
    pub kind: u32,
    pub notes: Option<Secret<String>>,
    pub login: Option<Login>,
    pub fields: Option<Vec<Custom>>,
    #[map(rename = "revisionDate")]
    pub revision: Option<String>,
}

/// What a reference may name in an item, in the order a listing shows it.
const USERNAME: &str = "username";
const PASSWORD: &str = "password";
const TOTP: &str = "totp";
const TOTP_SEED: &str = "totp_seed";
const URI: &str = "uri";
const NOTES: &str = "notes";

fn present(text: Option<&Secret<String>>) -> Option<&str> {
    text.map(|text| text.expose().as_str())
        .filter(|text| !text.is_empty())
}

fn plain(text: Option<&String>) -> Option<&str> {
    text.map(String::as_str).filter(|text| !text.is_empty())
}

impl Item {
    fn login(&self) -> Option<&Login> {
        self.login.as_ref()
    }

    /// The first address of the login.
    fn first_uri(&self) -> Option<&str> {
        self.login()?
            .uris
            .as_ref()?
            .iter()
            .find_map(|uri| plain(uri.uri.as_ref()))
    }

    /// The seed of the item's one-time code: an `otpauth` address or the bare secret.
    pub(crate) fn seed(&self) -> Option<&str> {
        present(self.login()?.totp.as_ref())
    }

    /// The host names the item's addresses name.
    pub(crate) fn hosts(&self) -> Vec<String> {
        let mut hosts: Vec<String> = Vec::new();
        for uri in self
            .login()
            .and_then(|login| login.uris.as_ref())
            .into_iter()
            .flatten()
        {
            if let Some(host) = uri.uri.as_deref().and_then(host_of)
                && !hosts.contains(&host)
            {
                hosts.push(host);
            }
        }
        hosts
    }

    /// The word for what kind of item it is.
    fn kind(&self) -> &'static str {
        match self.kind {
            1 => "login",
            2 => "note",
            3 => "card",
            4 => "identity",
            5 => "key",
            _ => "note",
        }
    }

    /// The names and kinds of its fields, never a value. A field with nothing in it is not there.
    fn field_infos(&self) -> Vec<FieldInfo> {
        let mut infos = Vec::new();
        fn add(infos: &mut Vec<FieldInfo>, name: &str, kind: &str, public: bool, main: bool) {
            let mut info = FieldInfo::new(name, kind);
            info.public = public;
            info.main = main;
            infos.push(info);
        }
        let login = self.login();
        if plain(login.and_then(|login| login.username.as_ref())).is_some() {
            add(&mut infos, USERNAME, "text", true, false);
        }
        let has_password = present(login.and_then(|login| login.password.as_ref())).is_some();
        if has_password {
            add(&mut infos, PASSWORD, "password", false, true);
        }
        if self.seed().is_some() {
            add(&mut infos, TOTP, "totp", false, false);
            add(&mut infos, TOTP_SEED, "totp_seed", false, false);
        }
        if self.first_uri().is_some() {
            add(&mut infos, URI, "url", true, false);
        }
        if present(self.notes.as_ref()).is_some() {
            add(&mut infos, NOTES, "text", false, !has_password);
        }
        for custom in self.fields.iter().flatten() {
            if let Some(name) = plain(custom.name.as_ref())
                && present(custom.value.as_ref()).is_some()
                && !infos.iter().any(|info| info.name == name)
            {
                add(&mut infos, name, "text", false, false);
            }
        }
        infos
    }

    /// The item as a listing shows it.
    pub(crate) fn info(&self) -> ItemInfo {
        let mut info = ItemInfo::new(self.id.as_str(), self.kind())
            .with_title(self.name.clone())
            .with_fields(self.field_infos(), self.hosts());
        if let Some(revision) = &self.revision {
            info = info.with_revision(revision.as_str());
        }
        info
    }

    /// The name of the field a read that names none reads.
    pub(crate) fn main(&self) -> Option<String> {
        self.field_infos()
            .into_iter()
            .find(|info| info.main)
            .map(|info| info.name)
    }

    /// The field `name`, with its value, when the item has it. `totp` is not here: its code comes from `bw`.
    pub(crate) fn field(&self, name: &str) -> Option<Field> {
        let login = self.login();
        let (value, kind, public): (&str, &str, bool) = match name {
            USERNAME => (plain(login?.username.as_ref())?, "text", true),
            PASSWORD => (present(login?.password.as_ref())?, "password", false),
            TOTP_SEED => (self.seed()?, "totp_seed", false),
            URI => (self.first_uri()?, "url", true),
            NOTES => (present(self.notes.as_ref())?, "text", false),
            other => {
                let custom = self
                    .fields
                    .iter()
                    .flatten()
                    .find(|custom| custom.name.as_deref() == Some(other))?;
                (present(custom.value.as_ref())?, "text", false)
            }
        };
        let mut field = Field::new(name, value);
        field.kind = Some(kind.to_owned());
        field.public = public;
        Some(field)
    }

    /// Whether the item has a one-time code to ask `bw` for.
    pub(crate) fn has_totp(&self) -> bool {
        self.seed().is_some()
    }

    /// Whether the item's id, title or a host holds `query`, without regard to case.
    pub(crate) fn holds(&self, query: &str) -> bool {
        let query = query.to_lowercase();
        self.id.to_lowercase().contains(&query)
            || self
                .name
                .as_ref()
                .is_some_and(|name| name.to_lowercase().contains(&query))
            || self.hosts().iter().any(|host| host.contains(&query))
    }

    /// Whether one of the item's hosts is `host`, compared as names without regard to case.
    pub(crate) fn is_for(&self, host: &str) -> bool {
        self.hosts()
            .iter()
            .any(|name| name.eq_ignore_ascii_case(host))
    }
}

/// The host name an address names, lower-cased: without a scheme, a user, a port, a path or a query.
pub(crate) fn host_of(uri: &str) -> Option<String> {
    let rest = uri.split_once("://").map_or(uri, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = if let Some(inner) = host.strip_prefix('[') {
        inner.split(']').next().unwrap_or("")
    } else {
        host.split(':').next().unwrap_or("")
    };
    (!host.is_empty()).then(|| host.to_lowercase())
}

/// How many seconds a one-time code lasts from the seed: the `period` of an `otpauth` address, else 30.
pub(crate) fn period_of(seed: &str) -> u64 {
    seed.split(['?', '&'])
        .find_map(|part| part.strip_prefix("period="))
        .and_then(|period| period.parse::<u64>().ok())
        .filter(|period| *period > 0)
        .unwrap_or(30)
}

/// Whether `text` is shaped like the id Bitwarden gives an item: 8-4-4-4-12 hexadecimal digits.
pub(crate) fn is_item_id(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 5
        && parts.iter().zip([8, 4, 4, 4, 12]).all(|(part, len)| {
            part.len() == len && part.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
}
