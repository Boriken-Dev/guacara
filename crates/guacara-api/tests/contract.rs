//! The contract: each kind's table, each model's required keys and the committed descriptions (the kinds and the
//! models' schemas) are what other builds and languages go by; no answer defaults how it ended; no model
//! prints a value.

use std::path::PathBuf;

use guacara_api::guatiao::library::Kind;
use guacara_api::guatiao::library::kind::{kind_document, undescribed_kinds};
use guacara_api::guatiao::{Alloc, FromValue, Map, Schema, ToValue, Value};
use guacara_api::{
    Acted, Acting, ActionInfo, Caller, Carried, Carry, EnvVar, Fetch, Fetched, Field, FieldInfo,
    Filed, Filing, Header, Held, Holder, Holding, Host, ItemInfo, KINDS, Known, Listed, Listing,
    Lock, LockState, Locking, Looked, Looking, News, Outcome, Place, PlaceInfo, Placed, Placing,
    ProviderInfo, Ran, Read, Reading, Removing, Run, SecretProvider, Signed, Signing, Stating,
    Unlocked, Unlocking, VaultInfo, Vaulted, Vaulting, Watched, Watching, Writing, Written,
};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn table<K: ?Sized + Kind>() -> (&'static str, bool, u32) {
    (K::NAME, K::OBJECT, K::FLOOR_HASH)
}

const PINNED: [(&str, bool, u32); 2] = [
    ("guacara_secrets", false, 1_921_809_744),
    ("guacara_host", true, 2_889_064_085),
];

#[test]
fn every_kind_has_the_table_written_here() {
    let tables = [table::<dyn SecretProvider>(), table::<dyn Host>()];
    assert!(
        <dyn SecretProvider as Kind>::GENERATIONS.is_empty()
            && <dyn Host as Kind>::GENERATIONS.is_empty(),
        "one generation until a release"
    );
    assert_eq!(
        tables, PINNED,
        "a slot of a kind was added, removed or changed: every provider built before this change is now refused at load"
    );
}

fn required<T: Schema>() -> Vec<String> {
    let schema = T::schema().expect("a model has a schema");
    let map: &Map = (&schema).try_into().expect("a model's schema is a map");
    let mut keys: Vec<String> = match map.get("required") {
        None => Vec::new(),
        Some(list) => {
            let list: &[Value] = list.try_into().expect("required is a list");
            list.iter()
                .map(|key| <&str>::try_from(key).expect("text").to_string())
                .collect()
        }
    };
    keys.sort();
    keys
}

#[test]
fn every_model_requires_the_keys_providers_send() {
    let found: Vec<(&str, Vec<String>)> = vec![
        ("Caller", required::<Caller>()),
        ("ProviderInfo", required::<ProviderInfo>()),
        ("Lock", required::<Lock>()),
        ("Stating", required::<Stating>()),
        ("Locking", required::<Locking>()),
        ("Unlocking", required::<Unlocking>()),
        ("Unlocked", required::<Unlocked>()),
        ("Field", required::<Field>()),
        ("FieldInfo", required::<FieldInfo>()),
        ("ActionInfo", required::<ActionInfo>()),
        ("ItemInfo", required::<ItemInfo>()),
        ("Listing", required::<Listing>()),
        ("Listed", required::<Listed>()),
        ("Looking", required::<Looking>()),
        ("Looked", required::<Looked>()),
        ("Reading", required::<Reading>()),
        ("Read", required::<Read>()),
        ("Writing", required::<Writing>()),
        ("Removing", required::<Removing>()),
        ("Written", required::<Written>()),
        ("Acting", required::<Acting>()),
        ("Acted", required::<Acted>()),
        ("EnvVar", required::<EnvVar>()),
        ("Run", required::<Run>()),
        ("Ran", required::<Ran>()),
        ("Header", required::<Header>()),
        ("Fetch", required::<Fetch>()),
        ("Fetched", required::<Fetched>()),
        ("Carry", required::<Carry>()),
        ("Carried", required::<Carried>()),
        ("Filing", required::<Filing>()),
        ("Filed", required::<Filed>()),
        ("Place", required::<Place>()),
        ("PlaceInfo", required::<PlaceInfo>()),
        ("Placing", required::<Placing>()),
        ("Placed", required::<Placed>()),
        ("Vaulting", required::<Vaulting>()),
        ("VaultInfo", required::<VaultInfo>()),
        ("Vaulted", required::<Vaulted>()),
        ("Holding", required::<Holding>()),
        ("Holder", required::<Holder>()),
        ("Held", required::<Held>()),
        ("Known", required::<Known>()),
        ("Watching", required::<Watching>()),
        ("News", required::<News>()),
        ("Watched", required::<Watched>()),
        ("Signing", required::<Signing>()),
        ("Signed", required::<Signed>()),
    ];
    let keys = |list: &[&str]| {
        list.iter()
            .map(|key| key.to_string())
            .collect::<Vec<String>>()
    };
    let pinned: Vec<(&str, Vec<String>)> = vec![
        ("Caller", keys(&[])),
        ("ProviderInfo", keys(&[])),
        ("Lock", keys(&["state"])),
        ("Stating", keys(&[])),
        ("Locking", keys(&[])),
        ("Unlocking", keys(&[])),
        ("Unlocked", keys(&["outcome"])),
        ("Field", keys(&["name", "value"])),
        ("FieldInfo", keys(&[])),
        ("ActionInfo", keys(&[])),
        ("ItemInfo", keys(&[])),
        ("Listing", keys(&[])),
        ("Listed", keys(&["outcome"])),
        ("Looking", keys(&[])),
        ("Looked", keys(&["outcome"])),
        ("Reading", keys(&[])),
        ("Read", keys(&["outcome"])),
        ("Writing", keys(&[])),
        ("Removing", keys(&[])),
        ("Written", keys(&["outcome"])),
        ("Acting", keys(&[])),
        ("Acted", keys(&["outcome"])),
        ("EnvVar", keys(&["name", "value"])),
        ("Run", keys(&[])),
        ("Ran", keys(&[])),
        ("Header", keys(&["name", "value"])),
        ("Fetch", keys(&[])),
        ("Fetched", keys(&["status"])),
        ("Carry", keys(&[])),
        ("Carried", keys(&["outcome"])),
        ("Filing", keys(&[])),
        ("Filed", keys(&[])),
        ("Place", keys(&[])),
        ("PlaceInfo", keys(&[])),
        ("Placing", keys(&[])),
        ("Placed", keys(&["outcome"])),
        ("Vaulting", keys(&[])),
        ("VaultInfo", keys(&["state"])),
        ("Vaulted", keys(&["outcome"])),
        ("Holding", keys(&[])),
        ("Holder", keys(&["id"])),
        ("Held", keys(&["outcome"])),
        ("Known", keys(&[])),
        ("Watching", keys(&[])),
        ("News", keys(&["item"])),
        ("Watched", keys(&["outcome"])),
        ("Signing", keys(&[])),
        ("Signed", keys(&["outcome"])),
    ];
    assert_eq!(
        found, pinned,
        "a model's required keys changed: providers already built send the old ones"
    );
}

fn rendered() -> String {
    let document = kind_document(KINDS);
    let value: Value = json::from_str(&document, Alloc::rust(), Presentation::new()).expect("JSON");
    let mut text = json::to_string_pretty(&value, Presentation::new()).expect("written");
    text.push('\n');
    text
}

/// The committed description, `include/guacara.kinds.json`: what Guatiao's generators read to write the kinds for
/// other languages. Regenerate it with `GUACARA_WRITE_KINDS=1 cargo test -p guacara-api --test contract`.
#[test]
fn the_committed_description_is_what_this_build_describes() {
    let path = root().join("include").join("guacara.kinds.json");
    let fresh = rendered();
    if std::env::var_os("GUACARA_WRITE_KINDS").is_some() {
        std::fs::create_dir_all(root().join("include")).expect("made");
        std::fs::write(&path, &fresh).expect("written");
    }
    let committed = std::fs::read_to_string(&path).expect("committed");
    assert!(
        committed == fresh,
        "regenerate: GUACARA_WRITE_KINDS=1 cargo test -p guacara-api --test contract"
    );
    let names = ["guacara_secrets", "guacara_host"];
    assert_eq!(
        undescribed_kinds(&kind_document(KINDS), names).expect("a document"),
        Vec::<&str>::new()
    );
}

/// Every model's schema by name, as the document `include/guacara.schemas.json` holds it.
fn schemas() -> String {
    fn schema<T: Schema>(map: &mut Map, name: &str) {
        map.set(name, T::schema().expect("a model has a schema"));
    }
    let mut map = Map::new();
    schema::<Outcome>(&mut map, "Outcome");
    schema::<LockState>(&mut map, "LockState");
    schema::<Caller>(&mut map, "Caller");
    schema::<ProviderInfo>(&mut map, "ProviderInfo");
    schema::<Lock>(&mut map, "Lock");
    schema::<Stating>(&mut map, "Stating");
    schema::<Locking>(&mut map, "Locking");
    schema::<Unlocking>(&mut map, "Unlocking");
    schema::<Unlocked>(&mut map, "Unlocked");
    schema::<Field>(&mut map, "Field");
    schema::<FieldInfo>(&mut map, "FieldInfo");
    schema::<ActionInfo>(&mut map, "ActionInfo");
    schema::<ItemInfo>(&mut map, "ItemInfo");
    schema::<Listing>(&mut map, "Listing");
    schema::<Listed>(&mut map, "Listed");
    schema::<Looking>(&mut map, "Looking");
    schema::<Looked>(&mut map, "Looked");
    schema::<Reading>(&mut map, "Reading");
    schema::<Read>(&mut map, "Read");
    schema::<Writing>(&mut map, "Writing");
    schema::<Removing>(&mut map, "Removing");
    schema::<Written>(&mut map, "Written");
    schema::<Acting>(&mut map, "Acting");
    schema::<Acted>(&mut map, "Acted");
    schema::<EnvVar>(&mut map, "EnvVar");
    schema::<Run>(&mut map, "Run");
    schema::<Ran>(&mut map, "Ran");
    schema::<Header>(&mut map, "Header");
    schema::<Fetch>(&mut map, "Fetch");
    schema::<Fetched>(&mut map, "Fetched");
    schema::<Carry>(&mut map, "Carry");
    schema::<Carried>(&mut map, "Carried");
    schema::<Filing>(&mut map, "Filing");
    schema::<Filed>(&mut map, "Filed");
    schema::<Place>(&mut map, "Place");
    schema::<PlaceInfo>(&mut map, "PlaceInfo");
    schema::<Placing>(&mut map, "Placing");
    schema::<Placed>(&mut map, "Placed");
    schema::<Vaulting>(&mut map, "Vaulting");
    schema::<VaultInfo>(&mut map, "VaultInfo");
    schema::<Vaulted>(&mut map, "Vaulted");
    schema::<Holding>(&mut map, "Holding");
    schema::<Holder>(&mut map, "Holder");
    schema::<Held>(&mut map, "Held");
    schema::<Known>(&mut map, "Known");
    schema::<Watching>(&mut map, "Watching");
    schema::<News>(&mut map, "News");
    schema::<Watched>(&mut map, "Watched");
    schema::<Signing>(&mut map, "Signing");
    schema::<Signed>(&mut map, "Signed");
    let mut text = json::to_string_pretty(&Value::from(map), Presentation::new()).expect("written");
    text.push('\n');
    text
}

/// The committed schemas, `include/guacara.schemas.json`: each model by name, for script SDKs. Regenerate it with
/// the same command as the kinds' description.
#[test]
fn the_committed_schemas_are_what_this_build_describes() {
    let path = root().join("include").join("guacara.schemas.json");
    let fresh = schemas();
    assert_eq!(fresh, schemas(), "the document is the same every time");
    if std::env::var_os("GUACARA_WRITE_KINDS").is_some() {
        std::fs::create_dir_all(root().join("include")).expect("made");
        std::fs::write(&path, &fresh).expect("written");
    }
    let committed = std::fs::read_to_string(&path).expect("committed");
    assert!(
        committed == fresh,
        "regenerate: GUACARA_WRITE_KINDS=1 cargo test -p guacara-api --test contract"
    );
}

fn map_of(pairs: &[(&str, &str)]) -> Value {
    let mut map = Map::new();
    for (key, value) in pairs {
        map.set(key, *value);
    }
    Value::from(map)
}

#[test]
fn an_answer_without_its_outcome_fails_to_decode() {
    let without = map_of(&[("why", "it was not asked")]);
    assert!(Read::from_value(&without).is_err());
    assert!(Listed::from_value(&without).is_err());
    assert!(Written::from_value(&without).is_err());
    assert!(Acted::from_value(&without).is_err());
    assert!(Unlocked::from_value(&without).is_err());
    assert!(Looked::from_value(&without).is_err());
    assert!(Placed::from_value(&without).is_err());
    assert!(
        Lock::from_value(&without).is_err(),
        "a lock without its state fails to decode"
    );
    let with = map_of(&[("outcome", "done")]);
    assert!(Read::from_value(&with).is_ok());
    assert!(Lock::from_value(&map_of(&[("state", "unlocked")])).is_ok());
}

#[test]
fn a_field_that_does_not_say_it_is_public_is_secret() {
    let info = FieldInfo::from_value(&map_of(&[("name", "password")])).expect("decoded");
    assert!(!info.public);
    let field =
        Field::from_value(&map_of(&[("name", "password"), ("value", "x")])).expect("decoded");
    assert!(!field.public);
    assert!(!FieldInfo::new("a", "text").public);
    assert!(!Field::new("a", "x").public);
}

#[test]
fn an_outcome_word_this_build_does_not_know_reads_as_not_done_and_is_written_back() {
    let answer = map_of(&[("outcome", "quantum_entangled")]);
    let listed = Listed::from_value(&answer).expect("an unknown word still decodes");
    assert_eq!(
        listed.outcome,
        Outcome::Unknown("quantum_entangled".to_owned())
    );
    assert!(!listed.outcome.is_done());
    let again = listed.to_value().expect("written");
    let map: &Map = (&again).try_into().expect("a map");
    assert_eq!(
        <&str>::try_from(map.get("outcome").expect("outcome")),
        Ok("quantum_entangled")
    );
    for word in [
        "done",
        "missing",
        "locked",
        "unavailable",
        "unreachable",
        "waiting",
        "refused",
        "conflict",
        "needs_input",
        "ambiguous",
    ] {
        let outcome = Outcome::from_value(&Value::from(word)).expect("a word");
        assert!(
            !matches!(outcome, Outcome::Unknown(_)),
            "{word} is a word this build knows"
        );
        assert_eq!(outcome.is_done(), word == "done");
    }
}

#[test]
fn a_lock_state_word_this_build_does_not_know_does_not_answer_and_is_written_back() {
    let lock = Lock::from_value(&map_of(&[("state", "quantum_entangled")]))
        .expect("an unknown word still decodes");
    assert_eq!(
        lock.state,
        LockState::Unknown("quantum_entangled".to_owned())
    );
    assert!(!lock.state.is_unlocked());
    let again = lock.to_value().expect("written");
    let map: &Map = (&again).try_into().expect("a map");
    assert_eq!(
        <&str>::try_from(map.get("state").expect("state")),
        Ok("quantum_entangled")
    );
    for word in ["unlocked", "locked", "unavailable"] {
        let state = LockState::from_value(&Value::from(word)).expect("a word");
        assert!(
            !matches!(state, LockState::Unknown(_)),
            "{word} is a word this build knows"
        );
        assert_eq!(state.is_unlocked(), word == "unlocked");
    }
}

const MARKER: &str = "marker-value-9d3e71";

fn shown(models: &[&dyn core::fmt::Debug]) {
    for model in models {
        for text in [format!("{model:?}"), format!("{model:#?}")] {
            assert!(!text.contains(MARKER), "a model printed a value");
        }
    }
}

#[test]
fn no_model_that_holds_a_secret_prints_it() {
    let mut read = Read::of(vec![Field::new("password", MARKER)]);
    read.why = Some("a reason".to_owned());
    let mut writing = Writing::default();
    writing.fields = vec![Field::new("password", MARKER)];
    writing.options = Some(Value::from(MARKER));
    let mut unlocking = Unlocking::default();
    unlocking.secret = Some(MARKER.to_owned().into());
    unlocking.token = Some(MARKER.to_owned().into());
    unlocking.input = Some(Value::from(MARKER));
    let mut unlocked = Unlocked::not(Outcome::NeedsInput, "a second step");
    unlocked.token = Some(MARKER.to_owned().into());
    let mut acting = Acting::default();
    acting.input = Some(Value::from(MARKER));
    acting.token = Some(MARKER.to_owned().into());
    let mut acted = Acted::not(Outcome::NeedsInput, "a second step", None);
    acted.token = Some(MARKER.to_owned().into());
    let mut run = Run::new("program", vec!["arg".to_owned()]);
    run.env = vec![EnvVar::new("KEY", MARKER)];
    run.input = Some(MARKER.to_owned().into());
    let mut ran = Ran::default();
    ran.output = MARKER.to_owned().into();
    ran.error = MARKER.to_owned().into();
    let mut fetch = Fetch::new("POST", "https://vault.example/identity/connect/token");
    fetch.headers = vec![Header::new("Authorization", MARKER)];
    fetch.body = Some(guacara_api::guatiao::Buffer::new(MARKER.as_bytes()).into());
    let mut fetched = Fetched::new(200, MARKER.as_bytes());
    fetched.headers = vec![Header::new("Set-Cookie", MARKER)];
    let carry = Carry::new(
        "wss://desk.example",
        "sha256:00",
        "guacara-secrets/1",
        MARKER.as_bytes(),
    );
    let carried = Carried::back(MARKER.as_bytes());
    shown(&[&fetch, &fetch.headers[0], &fetched, &carry, &carried]);
    let filing = Filing::write("vault", MARKER.as_bytes());
    shown(&[&filing, &Filed::holding(Some(MARKER.as_bytes()))]);
    shown(&[
        &read,
        &read.fields[0],
        &writing,
        &unlocking,
        &unlocked,
        &acting,
        &acted,
        &run,
        &run.env[0],
        &ran,
    ]);
}

/// A provider with the slots every provider has, and no other.
struct Floor;

impl SecretProvider for Floor {
    fn describe(&self) -> Result<ProviderInfo, guacara_api::guatiao::library::ProviderError> {
        Ok(ProviderInfo::new("floor"))
    }
    fn read(
        &self,
        _: Reading,
        _: &dyn Host,
    ) -> Result<Value, guacara_api::guatiao::library::ProviderError> {
        guacara_api::Answer::to_answer(&Read::not(Outcome::Missing, "nothing here"))
    }
}

struct Nowhere;

impl Host for Nowhere {
    fn run(&self, _: Run) -> Result<Value, guacara_api::guatiao::library::ProviderError> {
        Err(guacara_api::error::unsupported("no program"))
    }
}

#[test]
fn a_provider_without_places_answers_them_unsupported_and_says_it_keeps_none() {
    let floor = Floor;
    let error = floor
        .places(Placing::new(Caller::new("contract")), &Nowhere)
        .expect_err("a provider with no places of its own");
    assert!(guacara_api::error::is_unsupported(&error));
    let info = floor.describe().expect("described");
    assert!(!info.can_place && !info.can_write_places);
    let bare = ProviderInfo::from_value(&map_of(&[("title", "bare")])).expect("it decodes");
    assert!(
        !bare.can_place && !bare.can_write_places,
        "a description without the flags keeps no places"
    );
    let listing = Listing::from_value(&map_of(&[("query", "x")])).expect("it decodes");
    assert!(
        listing.under.is_none() && !listing.deep,
        "a listing that names no place asks for items wherever they sit"
    );
    let writing = Writing::from_value(&map_of(&[("item", "x")])).expect("it decodes");
    assert!(
        writing.places.is_none(),
        "a write that names no place leaves them"
    );
    let item = ItemInfo::from_value(&map_of(&[("id", "x")])).expect("it decodes");
    assert!(item.places.is_empty(), "an item sits at the top");
}

#[test]
fn a_provider_without_vaults_answers_them_unsupported_and_says_it_tells_none() {
    let error = Floor
        .vaults(Vaulting::new(Caller::new("contract")), &Nowhere)
        .expect_err("a provider that tells no vaults");
    assert!(guacara_api::error::is_unsupported(&error));
    let bare = ProviderInfo::from_value(&map_of(&[("title", "bare")])).expect("it decodes");
    assert!(!bare.can_tell_vaults);
}

#[test]
fn two_ways_are_one_vault_only_when_both_say_the_same_id_and_revision() {
    let vault = |id: Option<&str>, revision: Option<&str>| {
        let mut vault = VaultInfo::new("home", LockState::Unlocked);
        vault.id = id.map(Into::into);
        vault.revision = revision.map(Into::into);
        vault
    };
    let here = vault(Some("a"), Some("7"));
    assert!(here.is_same(&vault(Some("a"), Some("7"))));
    assert!(!here.is_same(&vault(Some("a"), Some("8"))));
    assert!(!here.is_same(&vault(Some("b"), Some("7"))));
    assert!(!vault(None, None).is_same(&vault(None, None)));
    assert!(!vault(Some("a"), None).is_same(&vault(Some("a"), None)));
}

#[test]
fn a_vault_that_says_nothing_of_its_acts_allows_none_and_an_unknown_word_is_kept() {
    let bare = VaultInfo::from_value(&map_of(&[("state", "unlocked")])).expect("it decodes");
    let acts = [
        VaultInfo::READ,
        VaultInfo::USE,
        VaultInfo::ADD,
        VaultInfo::CHANGE,
        VaultInfo::REMOVE,
    ];
    assert!(acts.iter().all(|act| !bare.allows(act)));
    let later = bare.allowing([VaultInfo::USE, "lend"]);
    let back = VaultInfo::from_value(&later.to_value().expect("written")).expect("read back");
    assert!(back.allows(VaultInfo::USE) && !back.allows(VaultInfo::READ));
    assert_eq!(back.may, ["use", "lend"]);
}

#[test]
fn a_place_is_written_for_people_and_read_back_whole() {
    let place = Place::new(["Work", "a/b", "c\\d", ""]);
    assert_eq!(place.segments, ["Work", "a/b", "c\\d"], "no empty segment");
    let text = place.to_string();
    assert_eq!(text, "Work/a\\/b/c\\\\d");
    assert_eq!(Place::parse(&text), place);
    assert_eq!(Place::parse("Work/Servers").segments, ["Work", "Servers"]);
    assert_eq!(
        Place::parse("/Work//Servers/").segments,
        ["Work", "Servers"]
    );
    assert_eq!(
        Place::parse("a\\b").segments,
        ["a\\b"],
        "another backslash stays"
    );
    assert!(Place::parse("").is_top() && Place::parse("/").is_top());
    let value = place.to_value().expect("written");
    assert_eq!(Place::from_value(&value).expect("read"), place);
}

#[test]
fn a_listing_asks_for_an_item_by_what_people_see_of_it() {
    let item = ItemInfo::new("7f3a", "login")
        .with_title(Some("Forge".to_owned()))
        .with_username(Some("Ana@example.test".to_owned()))
        .with_fields(Vec::new(), vec!["git.example.test".to_owned()])
        .with_places(vec![Place::new(["Work"])]);
    let asks = |query: Option<&str>, host: Option<&str>, under: Option<Place>| {
        let mut listing = Listing::default();
        listing.query = query.map(str::to_owned);
        listing.host = host.map(str::to_owned);
        listing.under = under;
        listing.admits(&item)
    };
    assert!(asks(None, None, None));
    for held in ["7F3", "forge", "ana@", "GIT."] {
        assert!(asks(Some(held), None, None), "{held}");
    }
    assert!(!asks(Some("bob"), None, None));
    assert!(asks(None, Some("GIT.example.test"), None));
    assert!(!asks(None, Some("example.test"), None), "a whole name");
    assert!(asks(Some("forge"), None, Some(Place::new(["Work"]))));
    assert!(!asks(Some("forge"), None, Some(Place::new(["Home"]))));
    assert!(!asks(Some("forge"), Some("other.test"), None), "all of it");
}

#[test]
fn a_place_matches_by_whole_segments_only() {
    let work = Place::parse("Work");
    let workshop = Place::parse("Workshop");
    let servers = Place::parse("Work/Servers");
    assert!(work.admits(&work, false) && !work.admits(&servers, false));
    assert!(work.admits(&servers, true) && !work.admits(&workshop, true));
    assert_eq!(servers.parent(), Some(work.clone()));
    assert_eq!(work.parent(), Some(Place::top()));
    assert_eq!(Place::top().parent(), None);
    let at_top = ItemInfo::new("a", "login");
    assert!(at_top.is_in(&Place::top(), false) && !at_top.is_in(&work, true));
    let shared = ItemInfo::new("b", "login").with_places(vec![workshop.clone(), servers.clone()]);
    assert!(
        shared.is_in(&workshop, false) && shared.is_in(&work, true) && !shared.is_in(&work, false)
    );
    assert!(!shared.is_in(&Place::top(), false) && shared.is_in(&Place::top(), true));
    assert_eq!(
        Place::tidy(vec![
            work.clone(),
            Place::top(),
            work.clone(),
            Place::new(["", "x"])
        ]),
        [work.clone(), Place::parse("x")]
    );
    let mut asked = Placing::new(Caller::new("contract"));
    let placed = Placed::gathered(
        &asked,
        [shared.places.as_slice()],
        [Place::parse("Empty")],
        true,
    );
    let names: Vec<String> = placed
        .places
        .iter()
        .map(|info| info.place.to_string())
        .collect();
    assert_eq!(names, ["Empty", "Work", "Workshop"], "directly at the top");
    asked.deep = true;
    let placed = Placed::gathered(&asked, [shared.places.as_slice()], [], false);
    let counts: Vec<(String, Option<u64>)> = placed
        .places
        .iter()
        .map(|info| (info.place.to_string(), info.items))
        .collect();
    assert_eq!(
        counts,
        [
            ("Work".to_owned(), Some(0)),
            ("Work/Servers".to_owned(), Some(1)),
            ("Workshop".to_owned(), Some(1))
        ]
    );
    asked.under = Some(work);
    let placed = Placed::gathered(&asked, [shared.places.as_slice()], [], false);
    assert_eq!(placed.places.len(), 1, "never the place asked");
}
