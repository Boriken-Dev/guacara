//! An instance's requests by a route of its own: through the proxy its settings name, with a password kept in another instance,
//! and never another way when that one cannot be taken.

#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use alloc::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::mpsc;

use common::{registry, unattended};
use guacara::{Error, Guacara, InstanceSettings, RouteSettings, Settings};
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{FromValue, Map, Provider, Schema, ToValue, Value};
use guacara_api::{
    Answer, Fetch, Fetched, Field, Host, Lock, Outcome, ProviderInfo, Read, Reading,
    SecretProvider, SettingUse, Stating,
};
use guacara_secrets_memory::{MemorySettings, SeedField, SeedItem};

/// What the server of a [`Far`] is.
#[derive(ToValue, FromValue, Schema, Debug, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
struct FarSettings {
    url: String,
}

/// A provider whose one item is what its server answers.
#[derive(Provider)]
#[provider(SecretProvider, config = FarSettings, id = "far", name = "Far", crate = ::guacara_api::guatiao)]
struct Far(FarSettings);

impl From<FarSettings> for Far {
    fn from(settings: FarSettings) -> Self {
        Self(settings)
    }
}

impl SecretProvider for Far {
    fn describe(&self) -> Result<ProviderInfo, ProviderError> {
        Ok(ProviderInfo::new("Far"))
    }

    fn read(&self, _: Reading, host: &dyn Host) -> Result<Value, ProviderError> {
        let mut fetch = Fetch::new("GET", &self.0.url);
        fetch.allow_http = true;
        let fetched = Fetched::from_answer(&host.fetch(fetch)?)?;
        let body = String::from_utf8_lossy(fetched.body.expose().as_ref()).into_owned();
        Read::of(vec![Field::new("body", body)]).to_answer()
    }

    fn state(&self, _: Stating, _: &dyn Host) -> Result<Lock, ProviderError> {
        Ok(Lock::unlocked())
    }
}

/// One that connects to a machine by itself.
#[derive(ToValue, FromValue, Schema, Debug, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
struct OwnWaySettings {
    #[schema(annotate("x-guacara-use", SettingUse::MACHINE_ADDRESS))]
    address: String,
}

#[derive(Provider)]
#[provider(SecretProvider, config = OwnWaySettings, id = "own_way", name = "Own way", crate = ::guacara_api::guatiao)]
struct OwnWay;

impl From<OwnWaySettings> for OwnWay {
    fn from(_: OwnWaySettings) -> Self {
        Self
    }
}

impl SecretProvider for OwnWay {
    fn describe(&self) -> Result<ProviderInfo, ProviderError> {
        Ok(ProviderInfo::new("Own way"))
    }

    fn read(&self, _: Reading, _: &dyn Host) -> Result<Value, ProviderError> {
        Read::not(Outcome::Unavailable, "never read").to_answer()
    }

    fn state(&self, _: Stating, _: &dyn Host) -> Result<Lock, ProviderError> {
        Ok(Lock::unlocked())
    }
}

mod library {
    guacara_api::guatiao::local_providers!(
        id = "routes-test",
        version = "0",
        providers = [super::Far, super::OwnWay],
    );
}

/// A server that answers `answers` requests with `says`, and tells the head of each.
fn server(says: &'static str, answers: usize) -> (String, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let at = listener.local_addr().expect("an address").to_string();
    let (tell, heads) = mpsc::channel();
    std::thread::spawn(move || {
        for _ in 0..answers {
            let (mut socket, _) = listener.accept().expect("a caller");
            let head = |socket: &mut std::net::TcpStream| {
                let (mut read, mut byte) = (Vec::new(), [0]);
                while !read.ends_with(b"\r\n\r\n") && socket.read(&mut byte).is_ok_and(|n| n > 0) {
                    read.push(byte[0]);
                }
                let _ = tell.send(String::from_utf8_lossy(&read).into_owned());
                read
            };
            // A tunnel is agreed to first, where one is asked for.
            if head(&mut socket).starts_with(b"CONNECT ") {
                socket
                    .write_all(b"HTTP/1.1 200 OK\r\n\r\n")
                    .expect("agreed");
                head(&mut socket);
            }
            let length = says.len();
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{says}"
            )
            .expect("answered");
        }
    });
    (at, heads)
}

fn map(value: &impl ToValue) -> Map {
    Map::from_value(&value.to_value().expect("a value")).expect("a map")
}

fn texts(pairs: &[(&str, &str)]) -> Map {
    let mut map = Map::new();
    for (key, value) in pairs {
        map.set(key, *value);
    }
    map
}

fn far(url: &str, route: Option<&str>) -> InstanceSettings {
    let mut config = InstanceSettings::default();
    config.provider = "far".to_owned();
    config.settings = map(&FarSettings {
        url: url.to_owned(),
    });
    config.route = route.map(str::to_owned);
    config
}

fn proxy(settings: &[(&str, &str)]) -> RouteSettings {
    let mut route = RouteSettings::default();
    route.provider = "manual".to_owned();
    route.settings = texts(settings);
    route
}

fn build(
    instances: Vec<(&str, InstanceSettings)>,
    routes: Vec<(&str, RouteSettings)>,
) -> Result<Guacara, Error> {
    let mut settings = Settings::default();
    settings.instances = instances
        .into_iter()
        .map(|(name, each)| (name.to_owned(), each))
        .collect();
    settings.routes = routes
        .into_iter()
        .map(|(name, each)| (name.to_owned(), each))
        .collect();
    Guacara::builder()
        .registry(registry())
        .library("routes-test", library::library)
        .settings(settings)
        .build()
}

fn body(guacara: &Guacara, instance: &str) -> Result<String, Error> {
    let reference = format!("secret:{instance}/x#body")
        .parse()
        .expect("a reference");
    let read = guacara.resolve(&reference, &unattended())?;
    assert!(read.outcome.is_done(), "{read:?}");
    Ok(read.fields[0].value.expose().clone())
}

#[test]
fn each_instance_goes_by_its_own_route() {
    let (proxied, heads) = server("by the proxy", 1);
    let (direct, _) = server("straight", 1);
    let url = format!("http://{direct}/x");
    let guacara = build(
        vec![
            ("work", far("http://vault.example/x", Some("office"))),
            ("home", far(&url, Some("direct"))),
        ],
        vec![("office", proxy(&[("http_proxy", &proxied)]))],
    )
    .expect("builds");
    assert_eq!(body(&guacara, "work").expect("read"), "by the proxy");
    assert!(heads.recv().expect("asked").contains("vault.example"));
    assert_eq!(body(&guacara, "home").expect("read"), "straight");
}

#[test]
fn the_proxys_password_is_read_from_the_instance_that_keeps_it() {
    let (proxied, heads) = server("let in", 1);
    let keys = {
        let mut field = SeedField::default();
        field.name = "password".to_owned();
        field.value = "marker-pass-61".to_owned().into();
        let mut item = SeedItem::default();
        item.id = "proxy".to_owned();
        item.fields = vec![field];
        let mut config = InstanceSettings::default();
        config.provider = "guacara_secrets_memory".to_owned();
        config.settings = map(&MemorySettings {
            items: vec![item],
            ..MemorySettings::default()
        });
        config
    };
    let route = |from: &str| {
        proxy(&[
            ("http_proxy", &proxied),
            ("user", "ana"),
            ("password_secret", from),
        ])
    };
    let far = far("http://vault.example/x", Some("office"));
    let guacara = build(
        vec![("keys", keys), ("work", far)],
        vec![("office", route("secret:keys/proxy#password"))],
    )
    .expect("builds");
    assert_eq!(body(&guacara, "work").expect("read"), "let in");
    let head = heads.recv().expect("asked").to_ascii_lowercase();
    // ana:marker-pass-61
    assert!(
        head.contains("proxy-authorization: basic yw5hom1hcmtlci1wyxnzltyx"),
        "{head}"
    );

    let written = guacara
        .check_route("office", &route("marker-pass-61"))
        .expect_err("a value");
    assert!(!written.to_string().contains("marker-pass"), "{written}");
    let itself = route("secret:work/x#body");
    let mut other = guacara.clone();
    let error = other.set_routes(BTreeMap::from([("office".to_owned(), itself)]));
    assert!(matches!(error, Err(Error::Loop { .. })), "{error:?}");
    assert!(other.routes().contains_key("office"), "nothing changed");
}

#[test]
fn a_route_that_cannot_be_taken_is_not_gone_around() {
    let (direct, heads) = server("straight", 1);
    let url = format!("http://{direct}/x");
    let gone = {
        let nobody = TcpListener::bind("127.0.0.1:0").expect("a port");
        nobody.local_addr().expect("an address").to_string()
    };
    let guacara = build(
        vec![
            ("dead", far(&url, Some("dead"))),
            ("unknown", far(&url, Some("nowhere"))),
        ],
        vec![(
            "dead",
            proxy(&[("http_proxy", &gone), ("no_proxy_typo", "x")]),
        )],
    )
    .expect("builds: what an instance cannot do is told when it is used");
    for name in ["dead", "unknown"] {
        let error = body(&guacara, name).expect_err("no way there");
        assert!(matches!(error, Error::Fault { .. }), "{error:?}");
    }
    assert!(heads.try_recv().is_err(), "the server was never asked");

    let checked = |route: &str| guacara.check_instance("new", &far(&url, Some(route)));
    assert!(matches!(checked("nowhere"), Err(Error::Route { .. })));
    checked("direct").expect("a kind with no settings needs none");
    assert!(
        matches!(checked("manual"), Err(Error::Route { .. })),
        "it names no proxy"
    );
}

#[test]
fn a_provider_that_connects_by_itself_is_refused_a_route() {
    let guacara = build(Vec::new(), Vec::new()).expect("builds");
    let mut config = InstanceSettings::default();
    config.provider = "own_way".to_owned();
    guacara
        .check_instance("desk", &config)
        .expect("without one");
    config.route = Some("direct".to_owned());
    let error = guacara
        .check_instance("desk", &config)
        .expect_err("with one");
    assert!(error.to_string().contains("by itself"), "{error}");
}

#[test]
fn a_route_in_use_stays_until_nothing_names_it() {
    let mut guacara = build(
        vec![("work", far("http://vault.example/x", Some("office")))],
        vec![("office", proxy(&[("all_proxy", "proxy.example:8080")]))],
    )
    .expect("builds");
    let kinds: Vec<String> = guacara
        .route_kinds()
        .into_iter()
        .map(|kind| kind.id)
        .collect();
    for kind in ["system", "direct", "manual", "pac"] {
        assert!(kinds.iter().any(|each| each == kind), "{kinds:?}");
    }
    assert!(matches!(
        guacara.set_routes(BTreeMap::new()),
        Err(Error::Route { .. })
    ));
    guacara.remove_instance("work").expect("removed");
    guacara
        .set_routes(BTreeMap::new())
        .expect("nothing names it");
}
