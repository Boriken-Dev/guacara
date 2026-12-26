//! Signing: with a key an item holds, read for one signature, and through a provider that signs itself.

extern crate alloc;

mod common;

use core::sync::atomic::Ordering;

use common::{control, registry};
use guacara::{Guacara, InstanceSettings, Settings};
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{FromValue, Map, Provider, Schema, Secret, ToValue, TryAsRef, Value};
use guacara_api::testing::{NoHost, Setup, suite};
use guacara_api::{
    Answer, Caller, FieldInfo, Host, ItemInfo, Listed, Listing, Looked, Looking, Outcome,
    ProviderInfo, Read, Reading, SecretProvider, Signed, Signing,
};
use guacara_secrets_memory::{MemorySettings, SeedField, SeedItem};
use ssh_key::getrandom::SysRng;
use ssh_key::rand_core::UnwrapErr;
use ssh_key::{Algorithm, EcdsaCurve, LineEnding, PrivateKey, PublicKey};

const DATA: &[u8] = b"what is signed";

fn made(algorithm: Algorithm) -> PrivateKey {
    PrivateKey::random(&mut UnwrapErr(SysRng), algorithm).expect("a key")
}

fn field(name: &str, value: &str, public: bool) -> SeedField {
    SeedField {
        name: name.to_owned(),
        value: Secret::new(value.to_owned()),
        kind: String::new(),
        public,
    }
}

/// An item of kind `key` that holds `key`, with its public half beside it when `public`.
fn item(id: &str, key: &PrivateKey, public: bool) -> SeedItem {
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

fn instance(provider: &str, settings: Value) -> InstanceSettings {
    InstanceSettings {
        provider: provider.to_owned(),
        settings: TryAsRef::<Map>::try_as_ref(&settings)
            .expect("a map")
            .clone(),
        unlock_with: None,
    }
}

/// A library whose instance `vault` is a probe called `tag` over `items`.
fn library(tag: &str, items: Vec<SeedItem>, cached: bool) -> Guacara {
    let probe = common::ProbeSettings {
        tag: tag.to_owned(),
        memory: MemorySettings {
            items,
            ..MemorySettings::default()
        },
        ..common::ProbeSettings::default()
    };
    let mut settings = Settings::default();
    settings.cache.enabled = cached;
    settings.instances.insert(
        "vault".to_owned(),
        instance("probe", probe.to_value().expect("a value")),
    );
    Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .expect("built")
}

fn signing(item: &str, algorithm: Option<&str>) -> Signing {
    let mut signing = Signing::new(item, DATA, Caller::new("tests"));
    signing.algorithm = algorithm.map(str::to_owned);
    signing
}

/// Whether `signed` is a signature of [`DATA`] under `public`, checked as a server checks one: from the public key and
/// the signature's own bytes alone.
fn verifies(public: &PublicKey, signed: &Signed) -> bool {
    use signature::Verifier;
    let algorithm =
        Algorithm::new(signed.algorithm.as_deref().expect("an algorithm")).expect("known");
    let bytes = signed.signature.as_deref().expect("a signature").to_vec();
    let signature = ssh_key::Signature::new(algorithm, bytes).expect("well formed");
    public.key_data().verify(DATA, &signature).is_ok()
}

#[test]
fn each_type_of_key_signs_and_its_public_key_verifies() {
    let keys = [
        ("ed25519", Algorithm::Ed25519, vec!["ssh-ed25519"]),
        (
            "p256",
            Algorithm::Ecdsa {
                curve: EcdsaCurve::NistP256,
            },
            vec!["ecdsa-sha2-nistp256"],
        ),
        (
            "p384",
            Algorithm::Ecdsa {
                curve: EcdsaCurve::NistP384,
            },
            vec!["ecdsa-sha2-nistp384"],
        ),
        (
            "rsa",
            Algorithm::Rsa { hash: None },
            vec!["rsa-sha2-512", "rsa-sha2-256"],
        ),
    ];
    let other = made(Algorithm::Ed25519);
    for (id, algorithm, names) in keys {
        let key = made(algorithm);
        let guacara = library(&format!("sign-{id}"), vec![item(id, &key, true)], false);
        let own = guacara.sign("vault", signing(id, None)).expect("answers");
        assert_eq!(own.outcome, Outcome::Done, "{id}: {:?}", own.why);
        assert_eq!(own.algorithm.as_deref(), Some(names[0]));
        assert!(verifies(key.public_key(), &own), "{id}");
        for name in names {
            let signed = guacara
                .sign("vault", signing(id, Some(name)))
                .expect("answers");
            assert_eq!(signed.algorithm.as_deref(), Some(name));
            assert!(verifies(key.public_key(), &signed), "{name}");
            assert!(!verifies(other.public_key(), &signed), "{name}");
        }
        let odd = guacara
            .sign("vault", signing(id, Some("ssh-unknown")))
            .expect("answers");
        assert_eq!(odd.outcome, Outcome::Refused);
    }
}

#[test]
fn sha1_is_refused_before_any_key_is_read() {
    let key = made(Algorithm::Ed25519);
    let guacara = library("sign-sha1", vec![item("k", &key, true)], false);
    for name in ["ssh-rsa", "ssh-dss", "ssh-rsa-cert-v01@openssh.com"] {
        let signed = guacara
            .sign("vault", signing("k", Some(name)))
            .expect("answers");
        assert_eq!(signed.outcome, Outcome::Refused, "{name}");
        assert!(signed.signature.is_none());
    }
    assert_eq!(control("sign-sha1").reads.load(Ordering::SeqCst), 0);
}

#[test]
fn a_private_key_is_read_for_each_signature_and_never_kept_in_the_cache() {
    let key = made(Algorithm::Ed25519);
    let guacara = library("sign-cache", vec![item("k", &key, true)], true);
    for _ in 0..3 {
        let signed = guacara.sign("vault", signing("k", None)).expect("answers");
        assert_eq!(signed.outcome, Outcome::Done);
    }
    assert_eq!(control("sign-cache").reads.load(Ordering::SeqCst), 3);
}

#[test]
fn what_is_no_usable_key_is_refused_and_the_answer_quotes_nothing() {
    let key = made(Algorithm::Ed25519);
    let text = key.to_openssh(LineEnding::LF).expect("text");
    let mut login = item("login", &key, true);
    login.kind = "login".to_owned();
    let broken = SeedItem {
        id: "broken".to_owned(),
        kind: "key".to_owned(),
        fields: vec![field("private_key", "MARKER-NOT-A-KEY", false)],
        ..SeedItem::default()
    };
    let bare = SeedItem {
        id: "bare".to_owned(),
        kind: "key".to_owned(),
        fields: vec![field("note", "nothing", false)],
        ..SeedItem::default()
    };
    let guacara = library("sign-refused", vec![login, broken, bare], false);
    for id in ["login", "broken", "bare"] {
        let signed = guacara.sign("vault", signing(id, None)).expect("answers");
        assert_eq!(signed.outcome, Outcome::Refused, "{id}");
        let shown = format!("{signed:?}");
        assert!(!shown.contains("MARKER") && !shown.contains(text.lines().nth(1).unwrap()));
    }
    let missing = guacara
        .sign("vault", signing("nobody", None))
        .expect("answers");
    assert_eq!(missing.outcome, Outcome::Missing);
}

#[test]
fn public_keys_come_from_the_public_field_or_from_the_private_key_once() {
    let said = made(Algorithm::Ed25519);
    let derived = made(Algorithm::Ed25519);
    let mut login = item("login", &said, true);
    login.kind = "login".to_owned();
    let items = vec![
        item("derived", &derived, false),
        login,
        item("said", &said, true),
    ];
    let guacara = library("sign-list", items, false);
    let caller = Caller::new("tests");
    let reads = || control("sign-list").reads.load(Ordering::SeqCst);

    let mut keys = guacara.public_keys("vault", None, &caller);
    keys.sort_by(|a, b| a.item.cmp(&b.item));
    let ids: Vec<&str> = keys.iter().map(|key| key.item.as_str()).collect();
    assert_eq!(ids, ["derived", "said"], "a login is not a key");
    for (key, private) in keys.iter().zip([&derived, &said]) {
        let public = PublicKey::from_openssh(&key.public_key).expect("a public key");
        assert_eq!(public.key_data(), private.public_key().key_data());
    }
    assert_eq!(reads(), 2);
    for _ in 0..3 {
        assert_eq!(guacara.public_keys("vault", None, &caller).len(), 2);
        assert_eq!(
            guacara.public_keys("vault", Some("derived"), &caller).len(),
            1
        );
    }
    assert_eq!(reads(), 2, "nothing is read again at the same revision");
    for none in ["login", "nobody", "deriv"] {
        assert!(
            guacara.public_keys("vault", Some(none), &caller).is_empty(),
            "{none}"
        );
    }

    // Another key at another revision is worked out again.
    let fresh = made(Algorithm::Ed25519);
    let mut writing = guacara_api::Writing::default();
    writing.item = Some("derived".to_owned());
    let mut private = guacara_api::Field::new(
        "private_key",
        fresh.to_openssh(LineEnding::LF).expect("text").as_str(),
    );
    private.kind = Some("key".to_owned());
    writing.fields = vec![private];
    guacara.write("vault", writing).expect("written");
    let keys = guacara.public_keys("vault", Some("derived"), &caller);
    let public = PublicKey::from_openssh(&keys[0].public_key).expect("a public key");
    assert_eq!(public.key_data(), fresh.public_key().key_data());
}

/// A provider whose key cannot be read: it signs itself.
#[derive(Provider)]
#[provider(SecretProvider, config = NoSettings, id = "signer", name = "Signer", crate = ::guacara_api::guatiao)]
struct Signer;

#[derive(ToValue, FromValue, Schema, Debug, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
struct NoSettings {
    /// Nothing.
    unused: Option<String>,
}

impl TryFrom<NoSettings> for Signer {
    type Error = ProviderError;
    fn try_from(_: NoSettings) -> Result<Self, ProviderError> {
        Ok(Self)
    }
}

impl Signer {
    fn item() -> ItemInfo {
        let mut public = FieldInfo::new("public_key", "text");
        public.public = true;
        ItemInfo::new("held", "key").with_fields(vec![public], Vec::new())
    }
}

impl SecretProvider for Signer {
    fn describe(&self) -> Result<ProviderInfo, ProviderError> {
        let mut info = ProviderInfo::new("Signer");
        info.can_list = true;
        info.can_look = true;
        info.can_sign = true;
        Ok(info)
    }
    fn read(&self, request: Reading, _: &dyn Host) -> Result<Value, ProviderError> {
        if request.item != "held" {
            return Read::not(Outcome::Missing, "no such item").to_answer();
        }
        Read::of(Vec::new()).to_answer()
    }
    fn list(&self, _: Listing, _: &dyn Host) -> Result<Listed, ProviderError> {
        Ok(Listed::of(vec![Self::item()], None))
    }
    fn look(&self, request: Looking, _: &dyn Host) -> Result<Looked, ProviderError> {
        Ok(if request.item == "held" {
            Looked::of(Self::item())
        } else {
            Looked::not(Outcome::Missing, "no such item")
        })
    }
    fn sign(&self, request: Signing, _: &dyn Host) -> Result<Signed, ProviderError> {
        Ok(
            match (request.item.as_str(), request.algorithm.as_deref()) {
                ("held", None | Some("ssh-ed25519")) => Signed::of("ssh-ed25519", &[7; 64]),
                ("held", Some(_)) => Signed::not(Outcome::Refused, "another algorithm"),
                _ => Signed::not(Outcome::Missing, "no such item"),
            },
        )
    }
}

mod signer {
    guacara_api::guatiao::local_providers!(
        id = "guacara-test-signer",
        version = "0",
        providers = [super::Signer]
    );
}

#[test]
fn a_provider_that_signs_passes_the_suite_and_is_asked_in_place_of_its_key() {
    suite::a_key_that_signs_says_its_public_key(&Signer, &Setup::new());
    suite::capability_flags_agree_with_the_slots(&Signer, &Setup::new());
    assert!(Signer.sign(signing("held", None), &NoHost).is_ok());

    let mut registry = registry();
    registry
        .register_local("signer", signer::library)
        .expect("registers");
    let mut settings = Settings::default();
    settings.instances.insert(
        "token".to_owned(),
        instance("signer", NoSettings::default().to_value().expect("a value")),
    );
    let guacara = Guacara::builder()
        .registry(registry)
        .settings(settings)
        .build()
        .expect("built");
    let signed = guacara
        .sign("token", signing("held", None))
        .expect("answers");
    assert_eq!(signed.signature.as_deref(), Some(&[7_u8; 64][..]));
    let sha1 = guacara
        .sign("token", signing("held", Some("ssh-rsa")))
        .expect("answers");
    assert_eq!(sha1.outcome, Outcome::Refused);
}
