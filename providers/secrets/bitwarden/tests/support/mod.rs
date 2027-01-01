//! A stand-in for a Bitwarden server behind the host's `fetch`: prelogin, the token endpoint and sync, for one test
//! account whose vault is encrypted here, with the same primitives a real server's clients use. No network is used.
#![allow(
    dead_code,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use aes::Aes256;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeEncrypt, KeyIvInit};
use guacara_api::error::{bad_value, timed_out, too_large, unreachable, unsupported};
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{List, Map, Secret, TryAsRef, Value};
use guacara_api::{
    Answer, Caller, Fetch, Fetched, Filed, Filing, Header, Host, Listed, Listing, Lock, LockState,
    Looked, Looking, Outcome, Read, Reading, Run, SecretProvider, Stating, Unlocked, Unlocking,
};
use guacara_secrets_bitwarden::{Bitwarden, BitwardenSettings};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;
use hmac::{Hmac, KeyInit, Mac};
use percent_encoding::percent_decode_str;
use sha2::{Digest, Sha256};

pub const EMAIL: &str = "Alice@Example.test";
pub const MASTER: &str = "planted-master-0451";
pub const CLIENT_ID: &str = "user.6b1e4f2a-0000-4000-8000-0000000000aa";
pub const CLIENT_SECRET: &str = "planted-client-secret-0451";
pub const ITEM_PASSWORD: &str = "planted-item-password-0451";
pub const ITEM_NOTE: &str = "planted-item-note-0451";
pub const CUSTOM: &str = "planted-custom-0451";
pub const ORG_PASSWORD: &str = "planted-org-password-0451";
pub const OWN_PASSWORD: &str = "planted-own-key-password-0451";
pub const TRASHED_PASSWORD: &str = "planted-trashed-password-0451";
pub const KEY_PRIVATE: &str = "planted-private-key-0451";
pub const KEY_PUBLIC: &str = "ssh-ed25519 AAAAplanted alice@example.test";
pub const TWO_STEP_CODE: &str = "246810";
/// What every remembered second step starts with.
pub const REMEMBERED_MARK: &str = "marker-remembered-device-";
pub const DEVICE_CODE: &str = "135791";
/// RFC 6238's SHA-1 secret, `12345678901234567890`, in base32.
pub const SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
/// What the server sends that must never reach an answer, a log or an error.
pub const SERVER_WORDS: &str = "planted-server-words-0451";
pub const ALL: [&str; 11] = [
    REMEMBERED_MARK,
    MASTER,
    CLIENT_SECRET,
    ITEM_PASSWORD,
    ITEM_NOTE,
    CUSTOM,
    ORG_PASSWORD,
    OWN_PASSWORD,
    TRASHED_PASSWORD,
    KEY_PRIVATE,
    SERVER_WORDS,
];

pub const FORGE: &str = "6b1e4f2a-0000-4000-8000-000000000001";
pub const BARE: &str = "6b1e4f2a-0000-4000-8000-000000000002";
pub const NOTE: &str = "6b1e4f2a-0000-4000-8000-000000000003";
pub const TWIN_A: &str = "6b1e4f2a-0000-4000-8000-000000000004";
pub const TWIN_B: &str = "6b1e4f2a-0000-4000-8000-000000000005";
pub const ORG_ITEM: &str = "6b1e4f2a-0000-4000-8000-000000000006";
pub const OWN_KEY: &str = "6b1e4f2a-0000-4000-8000-000000000007";
pub const TRASHED: &str = "6b1e4f2a-0000-4000-8000-000000000008";
/// An organisation's item in no collection the account can see.
pub const ORG_LOOSE: &str = "6b1e4f2a-0000-4000-8000-000000000009";
pub const SSH_KEY: &str = "6b1e4f2a-0000-4000-8000-00000000000a";
/// The account's folders: `Work`, `Work/Servers`, `Empty` and `Personal/Banking` (no `Personal` folder of its own).
pub const FOLDER_WORK: &str = "6b1e4f2a-0000-4000-8000-0000000000f1";
pub const FOLDER_SERVERS: &str = "6b1e4f2a-0000-4000-8000-0000000000f2";
pub const FOLDER_EMPTY: &str = "6b1e4f2a-0000-4000-8000-0000000000f3";
pub const FOLDER_BANKING: &str = "6b1e4f2a-0000-4000-8000-0000000000f4";
/// The organisation's collections the account can see: `Engineering`, `Engineering/Backend` and `Empty collection`;
/// and one it cannot.
pub const COLLECTION_ENGINEERING: &str = "6b1e4f2a-0000-4000-8000-0000000000c1";
pub const COLLECTION_BACKEND: &str = "6b1e4f2a-0000-4000-8000-0000000000c2";
pub const COLLECTION_EMPTY: &str = "6b1e4f2a-0000-4000-8000-0000000000c3";
pub const COLLECTION_HIDDEN: &str = "6b1e4f2a-0000-4000-8000-0000000000c9";
/// The organisation's name, which sync does not encrypt.
pub const ORG_NAME: &str = "the organisation";
pub const ABSENT: &str = "6b1e4f2a-0000-4000-8000-0000000000ff";
pub const ORG: &str = "6b1e4f2a-0000-4000-8000-0000000000cc";
pub const DEVICE: &str = "6b1e4f2a-0000-4000-8000-0000000000dd";
pub const REVISION: &str = "2026-12-26T01:02:03.000Z";
/// The items a listing shows: all but the one in the trash.
pub const LISTED: usize = 9;

pub const SERVER: &str = "https://vault.example.test";

/// How the stand-in misbehaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Normal,
    /// Every exchange runs past its time limit.
    TimeOut,
    /// Every exchange fails to connect.
    Down,
    /// Every answer is a page that is not JSON.
    Garbage,
    /// Sync's answer is larger than the limit the provider names.
    Oversized,
    /// Every answer is JSON of the wrong shape.
    WrongShape,
}

/// The account's key derivation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kdf {
    Pbkdf2(u32),
    Argon2id {
        iterations: u32,
        memory_mib: u32,
        parallelism: u32,
    },
}

/// The account's keys, as only its clients know them.
struct Keys {
    user: [u8; 64],
    organization: [u8; 64],
    own: [u8; 64],
}

/// One request the stand-in was sent, without its secrets.
#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub form: BTreeMap<String, String>,
    pub headers: Vec<(String, String)>,
    pub timeout_ms: Option<u64>,
    pub max_response_bytes: Option<u64>,
    pub allow_http: bool,
}

struct Inner {
    mode: Mode,
    two_step: bool,
    new_device: bool,
    /// Whether the token answer names the account's KDF, keys, or neither (so the client asks prelogin and sync).
    token_holds_keys: bool,
    /// Whether the server's JSON keys start with a capital, as Bitwarden's own server writes many of them.
    pascal: bool,
    expires_in: u64,
    /// The account's revision; `None` is a server that does not tell it.
    revision: Option<i64>,
    access: Vec<String>,
    refresh: Vec<String>,
    issued: u32,
    /// What stands for the second step on a device the server was asked to remember.
    remembered: Vec<String>,
    /// What the host keeps for the provider, `None` for one that keeps nothing.
    kept: Option<BTreeMap<String, Vec<u8>>>,
    seen: Vec<Seen>,
}

/// The stand-in server.
pub struct Server {
    kdf: Kdf,
    keys: Keys,
    /// The user key under the stretched master key.
    protected: String,
    /// The account's RSA key (PKCS#8) under the user key.
    private: String,
    /// The vault as sync answers it.
    vault: String,
    hash: String,
    inner: Mutex<Inner>,
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0_u8; N];
    getrandom::fill(&mut bytes).expect("randomness");
    bytes
}

/// A type 2 EncString of `plain` under `key` (32 bytes to encrypt, 32 to authenticate).
pub fn seal(key: &[u8; 64], plain: &[u8]) -> String {
    let iv: [u8; 16] = random();
    let mut buf = plain.to_vec();
    buf.resize(plain.len() + 16 - plain.len() % 16, 0);
    let data = cbc::Encryptor::<Aes256>::new_from_slices(&key[..32], &iv)
        .expect("key")
        .encrypt_padded::<Pkcs7>(&mut buf, plain.len())
        .expect("padded")
        .to_vec();
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&key[32..]).expect("key");
    mac.update(&iv);
    mac.update(&data);
    format!(
        "2.{}|{}|{}",
        STANDARD.encode(iv),
        STANDARD.encode(&data),
        STANDARD.encode(mac.finalize().into_bytes())
    )
}

/// One RSA key for every test: made once, at test time, so no key file is kept.
pub fn rsa_key() -> &'static rsa::PrivateKey {
    static KEY: OnceLock<rsa::PrivateKey> = OnceLock::new();
    KEY.get_or_init(|| rsa::PrivateKey::new(&mut getrandom::SysRng, 2048).expect("an RSA key"))
}

/// The test account's master key.
fn master_key(kdf: Kdf) -> [u8; 32] {
    master_key_of(EMAIL, MASTER, kdf)
}

/// The master key, derived as Bitwarden's clients derive it, written here apart from the provider's own code.
pub fn master_key_of(email: &str, password: &str, kdf: Kdf) -> [u8; 32] {
    let salt = email.trim().to_lowercase();
    let mut key = [0_u8; 32];
    match kdf {
        Kdf::Pbkdf2(iterations) => {
            pbkdf2::pbkdf2_hmac::<Sha256>(
                password.as_bytes(),
                salt.as_bytes(),
                iterations,
                &mut key,
            );
        }
        Kdf::Argon2id {
            iterations,
            memory_mib,
            parallelism,
        } => {
            let params = argon2::Params::new(memory_mib * 1024, iterations, parallelism, Some(32))
                .expect("params");
            argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
                .hash_password_into(
                    password.as_bytes(),
                    &Sha256::digest(salt.as_bytes()),
                    &mut key,
                )
                .expect("argon2");
        }
    }
    key
}

/// What proves the master password to the server: one PBKDF2-SHA256 round of the master key salted with the
/// password, in base64.
pub fn password_hash_of(master: &[u8; 32], password: &str) -> String {
    let mut hash = [0_u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(master, password.as_bytes(), 1, &mut hash);
    STANDARD.encode(hash)
}

/// The stretched master key: HKDF-Expand of the master key with the infos `enc` and `mac`.
pub fn stretched(master: &[u8; 32]) -> [u8; 64] {
    let hkdf = hkdf::Hkdf::<Sha256>::from_prk(master).expect("prk");
    let mut key = [0_u8; 64];
    hkdf.expand(b"enc", &mut key[..32]).expect("enc");
    hkdf.expand(b"mac", &mut key[32..]).expect("mac");
    key
}

pub fn text(value: &str) -> Value {
    Value::from(value)
}

pub fn object(pairs: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    for (key, value) in pairs {
        map.set(key, value);
    }
    map.into()
}

pub fn array(values: Vec<Value>) -> Value {
    let mut out = List::new();
    for value in values {
        out.push(value);
    }
    out.into()
}

/// Every key of every map in `value` with its first letter upper-cased, as the server writes many of its answers.
fn pascal(value: &Value) -> Value {
    if let Some(map) = TryAsRef::<Map>::try_as_ref(value) {
        let mut out = Map::new();
        for entry in map.iter() {
            let mut chars = entry.key().chars();
            let key: String = chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default();
            out.set(&key, pascal(entry.value()));
        }
        return out.into();
    }
    if let Some(items) = TryAsRef::<List>::try_as_ref(value) {
        return array(items.into_iter().map(pascal).collect());
    }
    value.clone()
}

pub fn to_json(value: &Value) -> String {
    json::to_string(value, Presentation::new()).expect("JSON")
}

struct Cipher<'a> {
    id: &'a str,
    kind: u32,
    name: &'a str,
    notes: Option<&'a str>,
    username: Option<&'a str>,
    password: Option<&'a str>,
    totp: Option<&'a str>,
    uris: &'a [&'a str],
    fields: &'a [(&'a str, &'a str, u32)],
    organization: bool,
    own_key: bool,
    deleted: bool,
    folder: Option<&'a str>,
    collections: &'a [&'a str],
}

impl Default for Cipher<'_> {
    fn default() -> Self {
        Self {
            id: "",
            kind: 1,
            name: "",
            notes: None,
            username: None,
            password: None,
            totp: None,
            uris: &[],
            fields: &[],
            organization: false,
            own_key: false,
            deleted: false,
            folder: None,
            collections: &[],
        }
    }
}

impl Cipher<'_> {
    /// The item as sync gives it; with `tamper`, its password's ciphertext has one byte changed and its MAC kept.
    fn to_value(&self, keys: &Keys, tamper: bool) -> Value {
        let base = if self.organization {
            &keys.organization
        } else {
            &keys.user
        };
        let key = if self.own_key { &keys.own } else { base };
        let seal = |plain: &str| text(&seal(key, plain.as_bytes()));
        let opt = |plain: Option<&str>| plain.map_or_else(Value::null, seal);
        let password = match self.password {
            Some(plain) if tamper => {
                let sealed = self::seal(key, plain.as_bytes());
                let (iv, rest) = sealed.split_once('|').expect("three parts");
                let (data, mac) = rest.split_once('|').expect("three parts");
                let mut bytes = STANDARD.decode(data).expect("base64");
                bytes[0] ^= 1;
                text(&format!("{iv}|{}|{mac}", STANDARD.encode(bytes)))
            }
            other => opt(other),
        };
        let login = (self.kind == 1).then(|| {
            object(vec![
                ("username", opt(self.username)),
                ("password", password),
                ("totp", opt(self.totp)),
                (
                    "uris",
                    array(
                        self.uris
                            .iter()
                            .map(|uri| object(vec![("uri", seal(uri)), ("match", Value::null())]))
                            .collect(),
                    ),
                ),
            ])
        });
        object(vec![
            ("id", text(self.id)),
            (
                "organizationId",
                if self.organization {
                    text(ORG)
                } else {
                    Value::null()
                },
            ),
            ("type", Value::from(self.kind)),
            ("name", seal(self.name)),
            ("notes", opt(self.notes)),
            ("login", login.unwrap_or_else(Value::null)),
            (
                "sshKey",
                if self.kind == 5 {
                    object(vec![
                        ("privateKey", seal(KEY_PRIVATE)),
                        ("publicKey", seal(KEY_PUBLIC)),
                        ("keyFingerprint", seal("SHA256:planted")),
                    ])
                } else {
                    Value::null()
                },
            ),
            (
                "fields",
                array(
                    self.fields
                        .iter()
                        .map(|(name, value, kind)| {
                            object(vec![
                                ("name", seal(name)),
                                ("value", seal(value)),
                                ("type", Value::from(*kind)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "key",
                if self.own_key {
                    text(&self::seal(base, &keys.own))
                } else {
                    Value::null()
                },
            ),
            ("revisionDate", text(REVISION)),
            (
                "deletedDate",
                if self.deleted {
                    text(REVISION)
                } else {
                    Value::null()
                },
            ),
            ("folderId", self.folder.map_or_else(Value::null, text)),
            (
                "collectionIds",
                array(self.collections.iter().map(|id| text(id)).collect()),
            ),
            ("object", text("cipherDetails")),
        ])
    }
}

fn ciphers() -> Vec<Cipher<'static>> {
    vec![
        Cipher {
            id: FORGE,
            name: "forge",
            notes: Some(ITEM_NOTE),
            username: Some("bot"),
            password: Some(ITEM_PASSWORD),
            totp: Some(SEED),
            uris: &[
                "https://Forge.Example/login",
                "https://user@git.forge.example:8443/x?y#z",
            ],
            fields: &[("Token", CUSTOM, 1), ("Linked", "", 3)],
            folder: Some(FOLDER_SERVERS),
            ..Cipher::default()
        },
        Cipher {
            id: BARE,
            name: "bare",
            password: Some("bare-password"),
            folder: Some(FOLDER_WORK),
            ..Cipher::default()
        },
        Cipher {
            id: NOTE,
            kind: 2,
            name: "a note",
            notes: Some("only a note"),
            ..Cipher::default()
        },
        Cipher {
            id: TWIN_A,
            name: "twin",
            username: Some("a"),
            password: Some("twin-a"),
            uris: &["https://twin.example"],
            ..Cipher::default()
        },
        Cipher {
            id: TWIN_B,
            name: "twin",
            username: Some("b"),
            password: Some("twin-b"),
            uris: &["https://twin.example.org"],
            ..Cipher::default()
        },
        Cipher {
            id: ORG_ITEM,
            name: "shared",
            password: Some(ORG_PASSWORD),
            uris: &["https://org.example"],
            organization: true,
            collections: &[COLLECTION_BACKEND, COLLECTION_ENGINEERING],
            ..Cipher::default()
        },
        Cipher {
            id: ORG_LOOSE,
            name: "loose",
            password: Some("loose-password"),
            organization: true,
            collections: &[COLLECTION_HIDDEN],
            ..Cipher::default()
        },
        Cipher {
            id: OWN_KEY,
            name: "own key",
            password: Some(OWN_PASSWORD),
            own_key: true,
            ..Cipher::default()
        },
        Cipher {
            id: SSH_KEY,
            kind: 5,
            name: "deploy key",
            ..Cipher::default()
        },
        Cipher {
            id: TRASHED,
            name: "trashed",
            password: Some(TRASHED_PASSWORD),
            deleted: true,
            ..Cipher::default()
        },
    ]
}

/// A form body read back into its pairs.
fn form_of(body: &[u8]) -> BTreeMap<String, String> {
    let body = std::str::from_utf8(body).expect("a form is text");
    body.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let decode = |text: &str| {
                percent_decode_str(text)
                    .decode_utf8()
                    .expect("UTF-8")
                    .into_owned()
            };
            (decode(name), decode(value))
        })
        .collect()
}

/// The pairs of a form that are safe to keep: no password, hash, secret, code or token.
fn kept(form: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    form.iter()
        .map(|(name, value)| {
            let secret = matches!(
                name.as_str(),
                "password" | "client_secret" | "refresh_token" | "twoFactorToken" | "newDeviceOtp"
            );
            (
                name.clone(),
                if secret {
                    "[kept apart]".to_owned()
                } else {
                    value.clone()
                },
            )
        })
        .collect()
}

impl Server {
    /// A PBKDF2 account with the client's minimum iterations, which keeps the tests fast.
    pub fn new() -> Self {
        Self::with_kdf(Kdf::Pbkdf2(5_000))
    }

    /// An Argon2id account with the client's minimum cost.
    pub fn argon2() -> Self {
        Self::with_kdf(Kdf::Argon2id {
            iterations: 2,
            memory_mib: 16,
            parallelism: 1,
        })
    }

    /// An account whose item `FORGE` has a password changed on the server, its MAC left as it was.
    pub fn tampered() -> Self {
        Self::build(Kdf::Pbkdf2(5_000), true)
    }

    pub fn with_kdf(kdf: Kdf) -> Self {
        Self::build(kdf, false)
    }

    fn build(kdf: Kdf, tamper: bool) -> Self {
        let keys = Keys {
            user: random(),
            organization: random(),
            own: random(),
        };
        let master = master_key(kdf);
        let hash = password_hash_of(&master, MASTER);
        let protected = seal(&stretched(&master), &keys.user);
        use rsa::pkcs8::EncodePrivateKey as _;
        let der = rsa_key().to_pkcs8_der().expect("PKCS#8");
        let private = seal(&keys.user, der.as_bytes());
        let public = rsa_key().to_public_key();
        let sealed_org = public
            .encrypt(
                &mut getrandom::SysRng,
                rsa::Oaep::<sha1::Sha1>::new(),
                &keys.organization,
            )
            .expect("RSA-OAEP");
        let vault = object(vec![
            (
                "profile",
                object(vec![
                    ("id", text("6b1e4f2a-0000-4000-8000-0000000000ee")),
                    ("email", text(EMAIL)),
                    ("key", text(&protected)),
                    ("privateKey", text(&private)),
                    (
                        "organizations",
                        array(vec![object(vec![
                            ("id", text(ORG)),
                            ("name", text(ORG_NAME)),
                            ("key", text(&format!("4.{}", STANDARD.encode(sealed_org)))),
                        ])]),
                    ),
                ]),
            ),
            (
                "folders",
                array(
                    [
                        (FOLDER_WORK, "Work"),
                        (FOLDER_SERVERS, "Work/Servers"),
                        (FOLDER_EMPTY, "Empty"),
                        (FOLDER_BANKING, "Personal/Banking"),
                    ]
                    .into_iter()
                    .map(|(id, name)| {
                        object(vec![
                            ("id", text(id)),
                            ("name", text(&seal(&keys.user, name.as_bytes()))),
                            ("revisionDate", text(REVISION)),
                            ("object", text("folder")),
                        ])
                    })
                    .collect(),
                ),
            ),
            (
                "collections",
                array(
                    [
                        (COLLECTION_ENGINEERING, "Engineering"),
                        (COLLECTION_BACKEND, "Engineering/Backend"),
                        (COLLECTION_EMPTY, "Empty collection"),
                    ]
                    .into_iter()
                    .map(|(id, name)| {
                        object(vec![
                            ("id", text(id)),
                            ("organizationId", text(ORG)),
                            ("name", text(&seal(&keys.organization, name.as_bytes()))),
                            ("readOnly", Value::from(false)),
                            ("object", text("collectionDetails")),
                        ])
                    })
                    .collect(),
                ),
            ),
            (
                "ciphers",
                array(
                    ciphers()
                        .iter()
                        .map(|cipher| cipher.to_value(&keys, tamper && cipher.id == FORGE))
                        .collect(),
                ),
            ),
            ("domains", Value::null()),
            ("sends", array(Vec::new())),
            ("object", text("sync")),
        ]);
        Self {
            kdf,
            vault: to_json(&vault),
            keys,
            protected,
            private,
            hash,
            inner: Mutex::new(Inner {
                mode: Mode::Normal,
                two_step: false,
                new_device: false,
                token_holds_keys: true,
                pascal: false,
                expires_in: 3600,
                revision: Some(1_700_000_000_000),
                access: Vec::new(),
                refresh: Vec::new(),
                issued: 0,
                remembered: Vec::new(),
                kept: Some(BTreeMap::new()),
                seen: Vec::new(),
            }),
        }
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn set_mode(&self, mode: Mode) {
        self.inner().mode = mode;
    }

    pub fn ask_two_step(&self) {
        self.inner().two_step = true;
    }

    pub fn ask_new_device(&self) {
        self.inner().new_device = true;
    }

    /// The token answer names neither KDF nor keys: the client asks prelogin and reads them from sync.
    pub fn keys_only_in_sync(&self) {
        self.inner().token_holds_keys = false;
    }

    pub fn speak_pascal(&self) {
        self.inner().pascal = true;
    }

    /// The account's vault changed, or with `None` the server stops telling when it did.
    pub fn set_revision(&self, revision: Option<i64>) {
        self.inner().revision = revision;
    }

    /// Every access token given so far stops working.
    pub fn expire_access(&self) {
        self.inner().access.clear();
    }

    /// Every refresh token given so far stops working too.
    pub fn expire_refresh(&self) {
        self.inner().refresh.clear();
    }

    /// The server wants a code again from every device it remembered.
    pub fn forget_devices(&self) {
        self.inner().remembered.clear();
    }

    /// The host keeps nothing for a provider.
    pub fn keep_nothing(&self) {
        self.inner().kept = None;
    }

    /// The pieces the host keeps, by name.
    pub fn pieces(&self) -> BTreeMap<String, Vec<u8>> {
        self.inner().kept.clone().unwrap_or_default()
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.inner().seen.clone()
    }

    /// How many requests went to a path ending in `path`; for the token endpoint, `path` may name the grant
    /// (`token:password`).
    pub fn count(&self, path: &str) -> usize {
        self.seen()
            .iter()
            .filter(|seen| match path.split_once(':') {
                Some((_, grant)) => {
                    seen.path.ends_with("/connect/token")
                        && seen.form.get("grant_type").map(String::as_str) == Some(grant)
                }
                None => seen.path.ends_with(path),
            })
            .count()
    }

    fn json(&self, status: u16, value: &Value) -> Result<Value, ProviderError> {
        let value = if self.inner().pascal {
            pascal(value)
        } else {
            value.clone()
        };
        let mut fetched = Fetched::new(status, to_json(&value).as_bytes());
        fetched.headers.push(Header::new(
            "Content-Type",
            "application/json; charset=utf-8",
        ));
        fetched.to_answer()
    }

    fn invalid_grant(&self, extra: Vec<(&str, Value)>) -> Result<Value, ProviderError> {
        let mut pairs = vec![
            ("error", text("invalid_grant")),
            ("error_description", text(SERVER_WORDS)),
            (
                "errorModel",
                object(vec![
                    ("message", text(SERVER_WORDS)),
                    ("object", text("error")),
                ]),
            ),
        ];
        let described = extra.iter().any(|(key, _)| *key == "error_description");
        if described {
            pairs.retain(|(key, _)| *key != "error_description");
        }
        pairs.extend(extra);
        // OAuth's own keys stay in snake case whatever the server does with the rest.
        let mut map = Map::new();
        let value = object(pairs);
        let value = if self.inner().pascal {
            pascal(&value)
        } else {
            value
        };
        if let Some(entries) = TryAsRef::<Map>::try_as_ref(&value) {
            for entry in entries.iter() {
                let key = match entry.key() {
                    "Error" => "error",
                    "Error_description" => "error_description",
                    other => other,
                };
                map.set(key, entry.value().clone());
            }
        }
        Fetched::new(400, to_json(&map.into()).as_bytes()).to_answer()
    }

    fn grant(&self, keys: bool, remember: bool) -> Result<Value, ProviderError> {
        let (access, refresh, expires_in) = {
            let mut inner = self.inner();
            inner.issued += 1;
            let access = format!("access-{}", inner.issued);
            let refresh = format!("refresh-{}", inner.issued);
            inner.access.push(access.clone());
            inner.refresh.push(refresh.clone());
            (access, refresh, inner.expires_in)
        };
        let mut pairs = vec![
            ("access_token", text(&access)),
            ("expires_in", Value::from(expires_in)),
            ("token_type", text("Bearer")),
            ("refresh_token", text(&refresh)),
            ("scope", text("api offline_access")),
        ];
        if remember {
            let token = format!("{REMEMBERED_MARK}{}", self.inner().issued);
            pairs.push(("TwoFactorToken", text(&token)));
            self.inner().remembered.push(token);
        }
        if keys && self.inner().token_holds_keys {
            pairs.push(("Key", text(&self.protected)));
            pairs.push(("PrivateKey", text(&self.private)));
            match self.kdf {
                Kdf::Pbkdf2(iterations) => {
                    pairs.push(("Kdf", Value::from(0_u32)));
                    pairs.push(("KdfIterations", Value::from(iterations)));
                    pairs.push(("KdfMemory", Value::null()));
                    pairs.push(("KdfParallelism", Value::null()));
                }
                Kdf::Argon2id {
                    iterations,
                    memory_mib,
                    parallelism,
                } => {
                    pairs.push(("Kdf", Value::from(1_u32)));
                    pairs.push(("KdfIterations", Value::from(iterations)));
                    pairs.push(("KdfMemory", Value::from(memory_mib)));
                    pairs.push(("KdfParallelism", Value::from(parallelism)));
                }
            }
        }
        // The token answer mixes snake case (OAuth's) with Pascal case (Bitwarden's), as the real one does.
        Fetched::new(200, to_json(&object(pairs)).as_bytes()).to_answer()
    }

    fn token(&self, form: &BTreeMap<String, String>) -> Result<Value, ProviderError> {
        let field = |name: &str| form.get(name).map(String::as_str);
        match field("grant_type") {
            Some("password") => {
                let device_ok = field("deviceIdentifier").is_some_and(|id| !id.is_empty())
                    && field("deviceType").is_some()
                    && field("deviceName").is_some();
                if field("client_id") != Some("cli")
                    || field("scope") != Some("api offline_access")
                    || !device_ok
                    || !field("username").is_some_and(|name| name.eq_ignore_ascii_case(EMAIL))
                    || field("password") != Some(self.hash.as_str())
                {
                    return self.invalid_grant(Vec::new());
                }
                let (two_step, new_device) = {
                    let inner = self.inner();
                    (inner.two_step, inner.new_device)
                };
                let remembered = field("twoFactorProvider") == Some("5")
                    && field("twoFactorToken").is_some_and(|token| {
                        self.inner().remembered.iter().any(|one| one == token)
                    });
                let coded = field("twoFactorProvider") != Some("5")
                    && field("twoFactorToken") == Some(TWO_STEP_CODE);
                if two_step && !remembered && !coded {
                    let correct_kind = matches!(field("twoFactorProvider"), Some("0" | "5"));
                    if field("twoFactorToken").is_some() && !correct_kind {
                        return self.invalid_grant(Vec::new());
                    }
                    return self.invalid_grant(vec![
                        ("error_description", text("Two factor required.")),
                        ("twoFactorProviders", array(vec![text("0"), text("2")])),
                        (
                            "twoFactorProviders2",
                            object(vec![
                                ("0", Value::null()),
                                ("2", object(vec![("Host", text(SERVER_WORDS))])),
                            ]),
                        ),
                    ]);
                }
                if new_device && !two_step && field("newDeviceOtp") != Some(DEVICE_CODE) {
                    return self.invalid_grant(vec![(
                        "error_description",
                        text("New device verification required."),
                    )]);
                }
                let remember = two_step && coded && field("twoFactorRemember") == Some("1");
                self.grant(true, remember)
            }
            Some("client_credentials") => {
                if field("client_id") == Some(CLIENT_ID)
                    && field("client_secret") == Some(CLIENT_SECRET)
                    && field("scope") == Some("api")
                    && field("deviceIdentifier").is_some()
                {
                    // An API key's answer names no KDF: the client asks prelogin for it.
                    self.inner().token_holds_keys = false;
                    let granted = self.grant(true, false);
                    self.inner().token_holds_keys = true;
                    granted
                } else {
                    let mut map = Map::new();
                    map.set("error", "invalid_client");
                    map.set("error_description", SERVER_WORDS);
                    Fetched::new(400, to_json(&map.into()).as_bytes()).to_answer()
                }
            }
            Some("refresh_token") => {
                let known = field("refresh_token")
                    .is_some_and(|token| self.inner().refresh.iter().any(|known| known == token));
                if known && field("client_id") == Some("cli") {
                    self.grant(false, false)
                } else {
                    self.invalid_grant(Vec::new())
                }
            }
            _ => self.invalid_grant(Vec::new()),
        }
    }
}

impl Host for Server {
    fn run(&self, _run: Run) -> Result<Value, ProviderError> {
        Err(unsupported("the stand-in server runs no program"))
    }

    fn keep(&self, piece: Filing) -> Result<Value, ProviderError> {
        let mut inner = self.inner();
        let Some(kept) = &mut inner.kept else {
            return Err(unsupported("this host keeps nothing"));
        };
        let Some(content) = piece.content else {
            return Filed::holding(kept.get(&piece.name).map(Vec::as_slice)).to_answer();
        };
        if content.expose().is_empty() {
            kept.remove(&piece.name);
        } else {
            kept.insert(piece.name, content.expose().to_vec());
        }
        Filed::default().to_answer()
    }

    fn fetch(&self, fetch: Fetch) -> Result<Value, ProviderError> {
        let (scheme, rest) = fetch.url.split_once("://").expect("an absolute address");
        if scheme == "http" && !fetch.allow_http {
            return Err(bad_value("http is not allowed for this exchange"));
        }
        assert!(scheme == "https" || scheme == "http", "{scheme}");
        let path = rest
            .split_once('/')
            .map_or("/", |(_, path)| path)
            .to_owned();
        let body = fetch
            .body
            .as_ref()
            .map(|body| body.expose().to_vec())
            .unwrap_or_default();
        let form = if path.ends_with("connect/token") {
            form_of(&body)
        } else {
            BTreeMap::new()
        };
        let headers: Vec<(String, String)> = fetch
            .headers
            .iter()
            .filter(|header| !header.name.eq_ignore_ascii_case("authorization"))
            .map(|header| (header.name.clone(), header.value.expose().clone()))
            .collect();
        let mode = {
            let mut inner = self.inner();
            inner.seen.push(Seen {
                method: fetch.method.clone(),
                path: format!("/{path}"),
                form: kept(&form),
                headers,
                timeout_ms: fetch.timeout_ms,
                max_response_bytes: fetch.max_response_bytes,
                allow_http: fetch.allow_http,
            });
            inner.mode
        };
        match mode {
            Mode::TimeOut => return Err(timed_out("the exchange ran past its time limit")),
            Mode::Down => return Err(unreachable("the server could not be reached")),
            Mode::Garbage => {
                let page = format!("<html><body>{SERVER_WORDS}</body></html>");
                return Fetched::new(200, page.as_bytes()).to_answer();
            }
            Mode::WrongShape => {
                return self.json(
                    200,
                    &object(vec![
                        ("ciphers", text(SERVER_WORDS)),
                        ("kdf", text(SERVER_WORDS)),
                        ("access_token", array(Vec::new())),
                    ]),
                );
            }
            Mode::Normal | Mode::Oversized => {}
        }
        if path.ends_with("accounts/prelogin") {
            assert_eq!(fetch.method, "POST");
            let text_body = std::str::from_utf8(&body).expect("text");
            let asked = json::from_str(
                text_body,
                guacara_api::guatiao::Alloc::rust(),
                Presentation::new(),
            )
            .expect("JSON");
            let email = TryAsRef::<Map>::try_as_ref(&asked)
                .and_then(|map| map.get("email"))
                .and_then(|value| TryAsRef::<str>::try_as_ref(value))
                .map(str::to_owned)
                .expect("an e-mail address");
            assert!(email.eq_ignore_ascii_case(EMAIL));
            let numbers = match self.kdf {
                Kdf::Pbkdf2(iterations) => object(vec![
                    ("kdf", Value::from(0_u32)),
                    ("kdfIterations", Value::from(iterations)),
                    ("kdfMemory", Value::null()),
                    ("kdfParallelism", Value::null()),
                ]),
                Kdf::Argon2id {
                    iterations,
                    memory_mib,
                    parallelism,
                } => object(vec![
                    ("kdf", Value::from(1_u32)),
                    ("kdfIterations", Value::from(iterations)),
                    ("kdfMemory", Value::from(memory_mib)),
                    ("kdfParallelism", Value::from(parallelism)),
                ]),
            };
            return self.json(200, &numbers);
        }
        if path.ends_with("connect/token") {
            assert_eq!(fetch.method, "POST");
            return self.token(&form);
        }
        let revision = path.ends_with("accounts/revision-date");
        if revision || path.ends_with("sync?excludeDomains=true") {
            assert_eq!(fetch.method, "GET");
            let bearer = fetch
                .headers
                .iter()
                .find(|header| header.name.eq_ignore_ascii_case("authorization"))
                .map(|header| header.value.expose().clone())
                .unwrap_or_default();
            let known = bearer
                .strip_prefix("Bearer ")
                .is_some_and(|token| self.inner().access.iter().any(|known| known == token));
            if !known {
                return Fetched::new(401, b"").to_answer();
            }
            if revision {
                let told = self.inner().revision;
                return match told {
                    Some(told) => Fetched::new(200, told.to_string().as_bytes()).to_answer(),
                    None => Fetched::new(404, SERVER_WORDS.as_bytes()).to_answer(),
                };
            }
            if mode == Mode::Oversized {
                let limit = fetch.max_response_bytes.expect("a limit is named");
                assert!(limit > 0);
                return Err(too_large("the answer passed its limit"));
            }
            let vault: Value = json::from_str(
                &self.vault,
                guacara_api::guatiao::Alloc::rust(),
                Presentation::new(),
            )
            .expect("JSON");
            return self.json(200, &vault);
        }
        Fetched::new(404, SERVER_WORDS.as_bytes()).to_answer()
    }
}

/// The code of `SEED` at `unix`: six digits, SHA-1, written here apart from the provider's own code.
pub fn code_at(unix: u64) -> String {
    code_of(b"12345678901234567890", unix, 6, false)
}

/// The TOTP code of `secret` at `unix` with a 30-second period, `digits` long, by HMAC-SHA-256 or HMAC-SHA-1.
pub fn code_of(secret: &[u8], unix: u64, digits: u32, sha256: bool) -> String {
    let counter = (unix / 30).to_be_bytes();
    let digest = if sha256 {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret).expect("key");
        mac.update(&counter);
        mac.finalize().into_bytes().to_vec()
    } else {
        let mut mac = <Hmac<sha1::Sha1> as KeyInit>::new_from_slice(secret).expect("key");
        mac.update(&counter);
        mac.finalize().into_bytes().to_vec()
    };
    let offset = usize::from(digest[digest.len() - 1] & 0x0f);
    let value = u32::from_be_bytes([
        digest[offset] & 0x7f,
        digest[offset + 1],
        digest[offset + 2],
        digest[offset + 3],
    ]);
    format!(
        "{:0width$}",
        u64::from(value) % 10_u64.pow(digits),
        width = digits as usize
    )
}

pub fn settings() -> BitwardenSettings {
    let mut settings = BitwardenSettings::default();
    settings.server = Some(SERVER.to_owned());
    settings.email = Some(EMAIL.to_owned());
    settings.device_id = Some(DEVICE.to_owned());
    settings
}

pub fn build(settings: BitwardenSettings) -> Bitwarden {
    Bitwarden::try_from(settings).expect("the settings are valid")
}

pub fn refused(settings: BitwardenSettings) -> String {
    Bitwarden::try_from(settings)
        .err()
        .expect("the settings are refused")
        .to_string()
}

pub fn caller() -> Caller {
    Caller::new("bitwarden-tests")
}

pub fn read(p: &Bitwarden, host: &dyn Host, item: &str, fields: &[&str]) -> Read {
    let mut request = Reading::default();
    request.item = item.to_owned();
    request.fields = fields.iter().map(|field| (*field).to_owned()).collect();
    request.caller = caller();
    Read::from_answer(&p.read(request, host).expect("read answers")).expect("a Read")
}

pub fn unlock(p: &Bitwarden, host: &dyn Host, secret: Option<&str>) -> Unlocked {
    let mut request = Unlocking::default();
    request.secret = secret.map(|secret| Secret::new(secret.to_owned()));
    request.caller = caller();
    Unlocked::from_answer(&p.unlock(request, host).expect("unlock answers")).expect("an Unlocked")
}

/// The second step of an unlock: the token it gave, and the code in the form it asked for.
pub fn second_step(p: &Bitwarden, host: &dyn Host, token: &Secret<String>, code: &str) -> Unlocked {
    let mut request = Unlocking::default();
    let mut input = Map::new();
    input.set("code", code);
    request.input = Some(input.into());
    request.token = Some(token.clone());
    request.caller = caller();
    Unlocked::from_answer(&p.unlock(request, host).expect("unlock answers")).expect("an Unlocked")
}

pub fn state(p: &Bitwarden, host: &dyn Host) -> Lock {
    p.state(Stating::new(caller()), host)
        .expect("state answers")
}

pub fn list(p: &Bitwarden, host: &dyn Host, query: Option<&str>, on: Option<&str>) -> Listed {
    let mut request = Listing::default();
    request.query = query.map(str::to_owned);
    request.host = on.map(str::to_owned);
    request.caller = caller();
    p.list(request, host).expect("list answers")
}

pub fn look(p: &Bitwarden, host: &dyn Host, item: &str) -> Looked {
    let mut request = Looking::default();
    request.item = item.to_owned();
    request.caller = caller();
    p.look(request, host).expect("look answers")
}

pub fn value(read: &Read, name: &str) -> Option<String> {
    read.fields
        .iter()
        .find(|field| field.name == name)
        .map(|field| field.value.expose().clone())
}

/// An instance with the master password configured, and its server.
pub fn with_password() -> (Bitwarden, Server) {
    let mut s = settings();
    s.password = Some(Secret::new(MASTER.to_owned()));
    (build(s), Server::new())
}

/// An instance a caller unlocks, and its server.
pub fn locked() -> (Bitwarden, Server) {
    (build(settings()), Server::new())
}

pub fn assert_outcome(outcome: &Outcome, expected: Outcome) {
    assert_eq!(*outcome, expected);
}

pub fn lock_state(lock: &Lock) -> &LockState {
    &lock.state
}

/// Whether `text` holds none of what is secret or what the server said.
pub fn quotes_nothing(text: &str) -> bool {
    ALL.iter().all(|planted| !text.contains(planted))
}
