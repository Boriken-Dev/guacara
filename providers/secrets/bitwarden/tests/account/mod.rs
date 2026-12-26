//! A client of a real Bitwarden or Vaultwarden server for the live test: it registers a throwaway account, makes its
//! items, an organisation and two-step login, fetches its API key, and deletes it. The provider cannot write, so the
//! test makes what it reads through this. Keys come from the stand-in's primitives; every exchange goes through the
//! host it is given. Nothing here prints a password, a key, a token or an item's value.
#![allow(
    dead_code,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default
)]

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use guacara_api::guatiao::{Alloc, Buffer, FromValue, List, Map, Secret, TryAsRef, Value};
use guacara_api::{Answer, Fetch, Fetched, Header, Host};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use crate::support::{
    Kdf, array, master_key_of, object, password_hash_of, random, rsa_key, seal, stretched, text,
    to_json,
};

/// What the server answered: its status, its body as JSON when it is JSON, and as text.
pub struct Answered {
    pub status: u16,
    pub json: Option<Value>,
    text: String,
}

impl Answered {
    /// The body for an assertion's message: only for an answer that is not a success, which holds an error and no
    /// secret.
    pub fn error(&self) -> String {
        if (200..300).contains(&self.status) {
            format!("status {}", self.status)
        } else {
            format!(
                "status {}: {}",
                self.status,
                self.text.chars().take(600).collect::<String>()
            )
        }
    }
}

/// The value of `key` in the map `value`, without regard to the case of its first letter or any other.
pub fn get<'v>(value: &'v Value, key: &str) -> Option<&'v Value> {
    TryAsRef::<Map>::try_as_ref(value)?
        .iter()
        .find(|entry| entry.key().eq_ignore_ascii_case(key))
        .map(|entry| entry.value())
}

pub fn get_str(value: &Value, key: &str) -> Option<String> {
    get(value, key)
        .and_then(|value| TryAsRef::<str>::try_as_ref(value))
        .map(str::to_owned)
}

pub fn hex(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(bytes)
}

/// A random version 4 UUID.
pub fn uuid() -> String {
    let mut bytes: [u8; 16] = random();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let h = hex(&bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

fn form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(name, value)| {
            format!(
                "{}={}",
                utf8_percent_encode(name, NON_ALPHANUMERIC),
                utf8_percent_encode(value, NON_ALPHANUMERIC)
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// One exchange with the server at `server` through `host`.
pub fn call(
    host: &dyn Host,
    server: &str,
    method: &str,
    path: &str,
    body: Option<(&str, String)>,
    bearer: Option<&str>,
) -> Answered {
    let mut fetch = Fetch::new(method, format!("{server}{path}"));
    fetch.allow_http = server.starts_with("http://");
    fetch.timeout_ms = Some(60_000);
    fetch
        .headers
        .push(Header::new("Accept", "application/json"));
    fetch.headers.push(Header::new("Device-Type", "25"));
    fetch
        .headers
        .push(Header::new("Bitwarden-Client-Name", "cli"));
    fetch
        .headers
        .push(Header::new("Bitwarden-Client-Version", "2025.1.0"));
    if let Some(token) = bearer {
        fetch
            .headers
            .push(Header::new("Authorization", format!("Bearer {token}")));
    }
    if let Some((kind, body)) = body {
        fetch.headers.push(Header::new("Content-Type", kind));
        fetch.body = Some(Secret::new(Buffer::new(body.as_bytes())));
    }
    let answer = host.fetch(fetch).expect("the server answers");
    let fetched = Fetched::from_answer(&answer).expect("an HTTP answer");
    let text = String::from_utf8_lossy(fetched.body.expose()).into_owned();
    let json = json::from_str(&text, Alloc::rust(), Presentation::new()).ok();
    Answered {
        status: fetched.status,
        json,
        text,
    }
}

fn json_body(value: &Value) -> Option<(&'static str, String)> {
    Some(("application/json; charset=utf-8", to_json(value)))
}

/// The numbers of a KDF as a server's JSON states them.
fn kdf_pairs(kdf: Kdf) -> Vec<(&'static str, Value)> {
    match kdf {
        Kdf::Pbkdf2(iterations) => vec![
            ("kdf", Value::from(0_u32)),
            ("kdfIterations", Value::from(iterations)),
            ("kdfMemory", Value::null()),
            ("kdfParallelism", Value::null()),
        ],
        Kdf::Argon2id {
            iterations,
            memory_mib,
            parallelism,
        } => vec![
            ("kdf", Value::from(1_u32)),
            ("kdfIterations", Value::from(iterations)),
            ("kdfMemory", Value::from(memory_mib)),
            ("kdfParallelism", Value::from(parallelism)),
        ],
    }
}

/// An item to make.
#[derive(Default, Clone)]
pub struct NewItem<'a> {
    /// 1 a login, 2 a secure note.
    pub kind: u32,
    pub name: &'a str,
    pub notes: Option<&'a str>,
    pub username: Option<&'a str>,
    pub password: Option<&'a str>,
    pub totp: Option<&'a str>,
    pub uris: &'a [&'a str],
    /// Name, value and type (0 text, 1 hidden, 2 boolean).
    pub fields: &'a [(&'a str, &'a str, u32)],
    /// Whether the item has a key of its own.
    pub own_key: bool,
    /// Whether the item is the organisation's.
    pub organization: bool,
    /// The account's folder to file it in, by id.
    pub folder: Option<&'a str>,
    /// The organisation's collection to put it in, by id; the organisation's first when absent.
    pub collection: Option<&'a str>,
}

/// The account's organisation: its id, its key and its collection.
struct Organization {
    id: String,
    key: [u8; 64],
    collection: String,
}

/// Why an account could not be registered.
#[derive(Debug)]
pub enum NotRegistered {
    /// The server answers that sign-ups are closed, or wants the address verified by e-mail first.
    Closed(String),
    /// The server refused what was sent.
    Refused(String),
}

/// A throwaway account on a real server. It is deleted when dropped, unless the test already deleted it.
pub struct Account<'h> {
    host: &'h dyn Host,
    pub server: String,
    pub email: String,
    pub password: String,
    pub kdf: Kdf,
    user_key: [u8; 64],
    hash: String,
    access: Option<String>,
    device: String,
    organization: Option<Organization>,
    gone: bool,
}

impl<'h> Account<'h> {
    /// Registers a new account with a random address and password, its keys made as a Bitwarden client makes them.
    pub fn register(host: &'h dyn Host, server: &str, kdf: Kdf) -> Result<Self, NotRegistered> {
        let email = format!("guacara-test-{}@example.invalid", hex(&random::<6>()));
        let password = format!("Gt-{}", hex(&random::<24>()));
        let master = master_key_of(&email, &password, kdf);
        let hash = password_hash_of(&master, &password);
        let user_key: [u8; 64] = random();
        let protected = seal(&stretched(&master), &user_key);
        use rsa::pkcs8::{EncodePrivateKey as _, EncodePublicKey as _};
        let private = rsa_key().to_pkcs8_der().expect("PKCS#8");
        let public = rsa_key().to_public_key().to_public_key_der().expect("SPKI");
        let keys = object(vec![
            ("publicKey", text(&STANDARD.encode(public.as_bytes()))),
            (
                "encryptedPrivateKey",
                text(&seal(&user_key, private.as_bytes())),
            ),
        ]);
        let asked = call(
            host,
            server,
            "POST",
            "/identity/accounts/register/send-verification-email",
            json_body(&object(vec![
                ("email", text(&email)),
                ("name", text("guacara test")),
                ("receiveMarketingEmails", Value::from(false)),
            ])),
            None,
        );
        if asked.status != 200 {
            return Err(NotRegistered::Closed(asked.error()));
        }
        let token = asked.text.trim().trim_matches('"').to_owned();
        if token.is_empty() {
            return Err(NotRegistered::Closed(
                "the server sends the sign-up token by e-mail".to_owned(),
            ));
        }
        let mut pairs = vec![
            ("email", text(&email)),
            ("emailVerificationToken", text(&token)),
            ("masterPasswordHash", text(&hash)),
            ("masterPasswordHint", Value::null()),
            ("userSymmetricKey", text(&protected)),
            ("userAsymmetricKeys", keys),
        ];
        pairs.extend(kdf_pairs(kdf));
        let finished = call(
            host,
            server,
            "POST",
            "/identity/accounts/register/finish",
            json_body(&object(pairs)),
            None,
        );
        if finished.status != 200 {
            return Err(NotRegistered::Refused(finished.error()));
        }
        Ok(Self {
            host,
            server: server.to_owned(),
            email,
            password,
            kdf,
            user_key,
            hash,
            access: None,
            device: uuid(),
            organization: None,
            gone: false,
        })
    }

    fn password_grant(&self, hash: &str) -> Answered {
        let body = form(&[
            ("grant_type", "password"),
            ("username", &self.email),
            ("password", hash),
            ("scope", "api offline_access"),
            ("client_id", "cli"),
            ("deviceType", "25"),
            ("deviceIdentifier", &self.device),
            ("deviceName", "guacara-test"),
        ]);
        let mut answered = self.token_call(&body);
        if answered.status == 429 {
            // The server limits logins from one address: wait for its window, once.
            std::thread::sleep(Duration::from_secs(65));
            answered = self.token_call(&body);
        }
        answered
    }

    fn token_call(&self, body: &str) -> Answered {
        let mut fetch = Fetch::new("POST", format!("{}/identity/connect/token", self.server));
        fetch.allow_http = self.server.starts_with("http://");
        fetch.timeout_ms = Some(60_000);
        fetch.headers = vec![
            Header::new("Accept", "application/json"),
            Header::new("Device-Type", "25"),
            Header::new("Bitwarden-Client-Name", "cli"),
            Header::new("Bitwarden-Client-Version", "2025.1.0"),
            Header::new(
                "Content-Type",
                "application/x-www-form-urlencoded; charset=utf-8",
            ),
            Header::new("Auth-Email", URL_SAFE_NO_PAD.encode(self.email.as_bytes())),
        ];
        fetch.body = Some(Secret::new(Buffer::new(body.as_bytes())));
        let answer = self.host.fetch(fetch).expect("the server answers");
        let fetched = Fetched::from_answer(&answer).expect("an HTTP answer");
        let text = String::from_utf8_lossy(fetched.body.expose()).into_owned();
        let json = json::from_str(&text, Alloc::rust(), Presentation::new()).ok();
        Answered {
            status: fetched.status,
            json,
            text,
        }
    }

    /// Logs in with the master password, for the calls that make the account's items.
    pub fn login(&mut self) {
        let answered = self.password_grant(&self.hash.clone());
        assert_eq!(answered.status, 200, "login: {}", answered.error());
        self.access = answered
            .json
            .as_ref()
            .and_then(|json| get_str(json, "access_token"));
        assert!(self.access.is_some(), "the login gave an access token");
    }

    /// Whether a password login is refused now: true once the account is deleted.
    pub fn login_is_refused(&self) -> bool {
        let answered = self.password_grant(&self.hash);
        matches!(answered.status, 400 | 401)
    }

    fn api(&self, method: &str, path: &str, body: Option<&Value>) -> Answered {
        call(
            self.host,
            &self.server,
            method,
            &format!("/api{path}"),
            body.and_then(json_body),
            self.access.as_deref(),
        )
    }

    fn proof(&self) -> Value {
        object(vec![("masterPasswordHash", text(&self.hash))])
    }

    /// The account's id.
    pub fn id(&self) -> String {
        let answered = self.api("GET", "/accounts/profile", None);
        assert_eq!(answered.status, 200, "profile: {}", answered.error());
        answered
            .json
            .as_ref()
            .and_then(|json| get_str(json, "id"))
            .expect("the profile names its id")
    }

    /// The personal API key: `client_id` and `client_secret`.
    pub fn api_key(&self) -> (String, String) {
        let id = self.id();
        let answered = self.api("POST", "/accounts/api-key", Some(&self.proof()));
        assert_eq!(answered.status, 200, "api-key: {}", answered.error());
        let secret = answered
            .json
            .as_ref()
            .and_then(|json| get_str(json, "apiKey"))
            .expect("the answer holds the key");
        (format!("user.{id}"), secret)
    }

    /// Makes an organisation the account owns, with one collection, so its items are under a key the account opens
    /// with its RSA key.
    pub fn add_organization(&mut self) -> Result<String, String> {
        let key: [u8; 64] = random();
        let public = rsa_key().to_public_key();
        let sealed = public
            .encrypt(&mut getrandom::SysRng, rsa::Oaep::<sha1::Sha1>::new(), &key)
            .expect("RSA-OAEP");
        use rsa::pkcs8::{EncodePrivateKey as _, EncodePublicKey as _};
        let org_public = public.to_public_key_der().expect("SPKI");
        let org_private = rsa_key().to_pkcs8_der().expect("PKCS#8");
        let body = object(vec![
            ("name", text("guacara test")),
            ("billingEmail", text(&self.email)),
            ("collectionName", text(&seal(&key, b"Default"))),
            ("key", text(&format!("4.{}", STANDARD.encode(sealed)))),
            ("planType", Value::from(0_u32)),
            (
                "keys",
                object(vec![
                    ("publicKey", text(&STANDARD.encode(org_public.as_bytes()))),
                    (
                        "encryptedPrivateKey",
                        text(&seal(&key, org_private.as_bytes())),
                    ),
                ]),
            ),
        ]);
        let answered = self.api("POST", "/organizations", Some(&body));
        if answered.status != 200 {
            return Err(answered.error());
        }
        let id = answered
            .json
            .as_ref()
            .and_then(|json| get_str(json, "id"))
            .ok_or("the organisation's answer names no id")?;
        // Kept before anything else can fail, so the account's deletion deletes it first.
        self.organization = Some(Organization {
            id: id.clone(),
            key,
            collection: String::new(),
        });
        let listed = self.api("GET", &format!("/organizations/{id}/collections"), None);
        if listed.status != 200 {
            return Err(listed.error());
        }
        let collection = listed
            .json
            .as_ref()
            .and_then(|json| get(json, "data"))
            .and_then(|data| TryAsRef::<List>::try_as_ref(data))
            .and_then(|list| list.into_iter().next())
            .and_then(|first| get_str(first, "id"))
            .ok_or("the organisation has no collection")?;
        if let Some(organization) = &mut self.organization {
            organization.collection = collection;
        }
        Ok(id)
    }

    /// Makes a folder of the account's own named `name` (`/` in it nests it) and answers its id.
    pub fn add_folder(&self, name: &str) -> String {
        let body = object(vec![("name", text(&seal(&self.user_key, name.as_bytes())))]);
        let answered = self.api("POST", "/folders", Some(&body));
        assert_eq!(answered.status, 200, "folder: {}", answered.error());
        answered
            .json
            .as_ref()
            .and_then(|json| get_str(json, "id"))
            .expect("the folder's answer names its id")
    }

    /// Makes a collection of the account's organisation named `name`, which the account can see, and answers its id.
    pub fn add_collection(&self, name: &str) -> Result<String, String> {
        let organization = self
            .organization
            .as_ref()
            .ok_or("no organisation was made")?;
        let member = self.member_id(&organization.id)?;
        let body = object(vec![
            ("name", text(&seal(&organization.key, name.as_bytes()))),
            ("externalId", Value::null()),
            ("groups", array(Vec::new())),
            (
                "users",
                array(vec![object(vec![
                    ("id", text(&member)),
                    ("readOnly", Value::from(false)),
                    ("hidePasswords", Value::from(false)),
                    ("manage", Value::from(true)),
                ])]),
            ),
        ]);
        let answered = self.api(
            "POST",
            &format!("/organizations/{}/collections", organization.id),
            Some(&body),
        );
        if answered.status != 200 {
            return Err(answered.error());
        }
        answered
            .json
            .as_ref()
            .and_then(|json| get_str(json, "id"))
            .ok_or_else(|| "the collection's answer names no id".to_owned())
    }

    /// The account's membership id in the organisation `organization`.
    fn member_id(&self, organization: &str) -> Result<String, String> {
        let listed = self.api("GET", &format!("/organizations/{organization}/users"), None);
        if listed.status != 200 {
            return Err(listed.error());
        }
        listed
            .json
            .as_ref()
            .and_then(|json| get(json, "data"))
            .and_then(|data| TryAsRef::<List>::try_as_ref(data))
            .and_then(|list| list.into_iter().next())
            .and_then(|first| get_str(first, "id"))
            .ok_or_else(|| "the organisation names no member".to_owned())
    }

    /// Makes `item` and answers its id.
    pub fn add(&self, item: &NewItem<'_>) -> String {
        let base = if item.organization {
            &self
                .organization
                .as_ref()
                .expect("an organisation was made")
                .key
        } else {
            &self.user_key
        };
        let own: [u8; 64] = random();
        let key = if item.own_key { &own } else { base };
        let sealed = |plain: &str| text(&seal(key, plain.as_bytes()));
        let opt = |plain: Option<&str>| plain.map_or_else(Value::null, sealed);
        let mut pairs = vec![
            ("type", Value::from(item.kind)),
            ("name", sealed(item.name)),
            ("notes", opt(item.notes)),
            ("favorite", Value::from(false)),
            ("folderId", item.folder.map_or_else(Value::null, text)),
            ("reprompt", Value::from(0_u32)),
            (
                "organizationId",
                if item.organization {
                    text(&self.organization.as_ref().expect("organisation").id)
                } else {
                    Value::null()
                },
            ),
            (
                "fields",
                array(
                    item.fields
                        .iter()
                        .map(|(name, value, kind)| {
                            object(vec![
                                ("type", Value::from(*kind)),
                                ("name", sealed(name)),
                                ("value", sealed(value)),
                                ("linkedId", Value::null()),
                            ])
                        })
                        .collect(),
                ),
            ),
        ];
        if item.own_key {
            pairs.push(("key", text(&seal(base, &own))));
        }
        if item.kind == 1 {
            pairs.push((
                "login",
                object(vec![
                    ("username", opt(item.username)),
                    ("password", opt(item.password)),
                    ("totp", opt(item.totp)),
                    (
                        "uris",
                        array(
                            item.uris
                                .iter()
                                .map(|uri| {
                                    object(vec![("uri", sealed(uri)), ("match", Value::null())])
                                })
                                .collect(),
                        ),
                    ),
                ]),
            ));
        } else {
            pairs.push(("secureNote", object(vec![("type", Value::from(0_u32))])));
        }
        let cipher = object(pairs);
        let answered = if item.organization {
            let collection = item.collection.map_or_else(
                || {
                    self.organization
                        .as_ref()
                        .map(|organization| organization.collection.clone())
                        .expect("organisation")
                },
                str::to_owned,
            );
            let body = object(vec![
                ("cipher", cipher),
                ("collectionIds", array(vec![text(&collection)])),
            ]);
            self.api("POST", "/ciphers/create", Some(&body))
        } else {
            self.api("POST", "/ciphers", Some(&cipher))
        };
        assert_eq!(answered.status, 200, "cipher: {}", answered.error());
        answered
            .json
            .as_ref()
            .and_then(|json| get_str(json, "id"))
            .expect("the item's answer names its id")
    }

    /// Moves an item to the trash.
    pub fn trash(&self, id: &str) {
        let answered = self.api("PUT", &format!("/ciphers/{id}/delete"), None);
        assert!(
            (200..300).contains(&answered.status),
            "trash: {}",
            answered.error()
        );
    }

    /// The authenticator seed the server offers (base32), and the token that proves the master password was given
    /// for it, where the server issues one (Vaultwarden binds it to the seed, so the seed must be the server's).
    pub fn authenticator_seed(&self) -> Result<(String, Option<String>), String> {
        let asked = self.api("POST", "/two-factor/get-authenticator", Some(&self.proof()));
        if asked.status != 200 {
            return Err(asked.error());
        }
        let json = asked.json.as_ref().ok_or("the answer is not JSON")?;
        let seed = get(json, "authenticator")
            .and_then(|inner| get_str(inner, "key"))
            .or_else(|| get_str(json, "key"))
            .ok_or("the answer holds no seed")?;
        Ok((seed, get_str(json, "userVerificationToken")))
    }

    /// Turns on two-step login by an authenticator app with `seed` (base32, 20 bytes), proved by `code`.
    pub fn enable_authenticator(
        &self,
        seed: &str,
        code: &str,
        verification: Option<&str>,
    ) -> Result<(), String> {
        let mut pairs = vec![
            ("key", text(seed)),
            ("token", text(code)),
            ("masterPasswordHash", text(&self.hash)),
        ];
        if let Some(verification) = verification {
            pairs.push(("userVerificationToken", text(verification)));
        }
        let answered = self.api("POST", "/two-factor/authenticator", Some(&object(pairs)));
        if answered.status != 200 {
            return Err(answered.error());
        }
        let json = answered.json.as_ref();
        let enabled = json
            .and_then(|json| get(json, "authenticator"))
            .or(json)
            .and_then(|json| get(json, "enabled"))
            .and_then(|value| bool::from_value(value).ok());
        if enabled == Some(true) {
            Ok(())
        } else {
            Err("the server did not say two-step login is on".to_owned())
        }
    }

    /// Deletes the organisation, then the account.
    pub fn delete(&mut self) -> Result<(), String> {
        if self.gone {
            return Ok(());
        }
        if let Some(organization) = &self.organization {
            let answered = self.api(
                "DELETE",
                &format!("/organizations/{}", organization.id),
                Some(&self.proof()),
            );
            if !(200..300).contains(&answered.status) {
                return Err(format!("organisation: {}", answered.error()));
            }
            self.organization = None;
        }
        let answered = self.api("DELETE", "/accounts", Some(&self.proof()));
        if !(200..300).contains(&answered.status) {
            return Err(format!("account: {}", answered.error()));
        }
        self.gone = true;
        Ok(())
    }
}

impl Drop for Account<'_> {
    fn drop(&mut self) {
        if self.gone {
            return;
        }
        let deleted = if self.access.is_some() {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.delete()))
                .unwrap_or_else(|_| Err("the deletion failed".to_owned()))
        } else {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.login();
                self.delete()
            }))
            .unwrap_or_else(|_| Err("the login to delete failed".to_owned()))
        };
        if let Err(why) = deleted {
            eprintln!("a test account could not be deleted: {why}");
            if let Ok(path) = std::env::var("GUACARA_TEST_BW_LEFTOVERS") {
                let line = format!("{} {} {}\n", self.server, self.email, self.password);
                let mut text = std::fs::read_to_string(&path).unwrap_or_default();
                text.push_str(&line);
                let _ = std::fs::write(&path, text);
                eprintln!("its address and password are in GUACARA_TEST_BW_LEFTOVERS");
            }
        }
    }
}
