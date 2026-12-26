//! The library behind the app's kind.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use guacara::{Error, Guacara, InstanceSettings, Settings};
use guacara_api::{
    ActionInfo, Caller, Field, ItemInfo, LockState, Looking, Place, Placing, Reading, Reference,
};
use guatiao::library::ProviderError;
use guatiao::schema::{SchemaRef, inline_refs, redact, unredact};
use guatiao::{Alloc, FromValue, List, Map, Provider, Secret, ToValue, TryAsMut, TryAsRef, Value};

use crate::browsers::Link;
use crate::generate;
use crate::kinds::App;
use crate::model::{
    Acted, Acting, Action, AppSettings, Browsers, Config, FieldRow, Generated, Generating,
    InstanceForm, InstanceRow, Instances, Item, Items, Listing, Looked, Outcome, PlaceRow, Places,
    ProviderRow, Providers, PublicField, Removing, Revealed, Saved, SavingInstance, Spot, State,
    Unlocked, Unlocking, Writing, Written,
};

/// Who every call is made for.
pub const CALLER: &str = "guacara-app";

/// What stands where an instance's settings keep a secret, in [`InstanceForm`].
pub const PLACEHOLDER: &str = "\u{1}guacara-held\u{1}";

/// The most pages of a listing taken in one `list`.
pub(crate) const PAGES: usize = 50;

/// One page of a listing.
pub(crate) const PAGE: u32 = 1000;

fn caller() -> Caller {
    let mut caller = Caller::new(CALLER);
    caller.attended = true;
    caller
}

/// What the configuration holds, and the library built from it.
pub(crate) struct Opened {
    path: PathBuf,
    settings: Settings,
    problem: Option<String>,
    pub(crate) guacara: Guacara,
}

/// What a provider handed back that the app must not hold: a second step's token, a lease. Kept until used, until
/// the instance is locked, or until it changes.
#[derive(Default)]
struct Held {
    unlock: BTreeMap<String, Secret<String>>,
    /// By instance, item (empty for the instance's own) and action.
    act: BTreeMap<(String, String, String), Secret<String>>,
    /// By instance and item.
    leases: BTreeMap<(String, String), Secret<String>>,
}

impl Held {
    fn forget(&mut self, instance: &str) {
        self.unlock.remove(instance);
        self.act.retain(|(name, _, _), _| name != instance);
        self.leases.retain(|(name, _), _| name != instance);
    }
}

/// Serves [`App`] over one configuration file: the person's own, or the one [`AppSettings::config`] names.
#[derive(Provider)]
#[provider(kinds(App), id = "guacara_app", name = "Guácara", config = AppSettings)]
pub struct AppProvider {
    opened: Arc<RwLock<Opened>>,
    held: Mutex<Held>,
    link: Link,
}

impl fmt::Debug for AppProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppProvider")
            .field("config", &self.read().path)
            .finish_non_exhaustive()
    }
}

impl TryFrom<AppSettings> for AppProvider {
    type Error = ProviderError;

    /// Reads the file and builds the library. A file that cannot be read opens no instance and is told by
    /// [`App::config`]; nothing is written to it then.
    fn try_from(settings: AppSettings) -> Result<Self, ProviderError> {
        let path = match settings.config {
            Some(path) => PathBuf::from(path),
            None => Settings::default_path().map_err(|error| refused(&error))?,
        };
        let link = Link::new(&path, settings.link);
        let (settings, mut problem) = if path.exists() {
            match Settings::from_file(&path) {
                Ok(settings) => (settings, None),
                Err(error) => (Settings::default(), Some(error.to_string())),
            }
        } else {
            (Settings::default(), None)
        };
        let guacara = match Guacara::builder().settings(settings.clone()).build() {
            Ok(guacara) => guacara,
            Err(error) => {
                problem = Some(error.to_string());
                Guacara::builder()
                    .build()
                    .map_err(|error| refused(&error))?
            }
        };
        Ok(Self {
            opened: Arc::new(RwLock::new(Opened {
                path,
                settings,
                problem,
                guacara,
            })),
            held: Mutex::default(),
            link,
        })
    }
}

fn refused(error: &Error) -> ProviderError {
    match error {
        Error::UnknownInstance { .. } => ProviderError::not_found(&error.to_string()),
        _ => ProviderError::refused(&error.to_string()),
    }
}

/// A model answered from a sensitive slot: built in memory that is wiped.
fn wiped<T: ToValue>(model: &T) -> Result<Value, ProviderError> {
    model
        .to_value_in(Alloc::wiping())
        .map_err(|_| ProviderError::internal("the answer could not be built"))
}

fn outcome(outcome: &guacara_api::Outcome) -> Outcome {
    use guacara_api::Outcome as O;
    match outcome {
        O::Done => Outcome::Done,
        O::Missing => Outcome::Missing,
        O::Locked => Outcome::Locked,
        O::Unavailable => Outcome::Unavailable,
        O::Unreachable => Outcome::Unreachable,
        O::Waiting => Outcome::Waiting,
        O::Refused => Outcome::Refused,
        O::Conflict => Outcome::Conflict,
        O::NeedsInput => Outcome::NeedsInput,
        O::Ambiguous => Outcome::Ambiguous,
        _ => Outcome::Unknown,
    }
}

fn state(state: &LockState) -> State {
    match state {
        LockState::Unlocked => State::Unlocked,
        LockState::Locked => State::Locked,
        LockState::Unavailable => State::Unavailable,
        _ => State::Unknown,
    }
}

fn seconds(seconds: Option<u64>) -> Option<u32> {
    seconds.map(|s| u32::try_from(s).unwrap_or(u32::MAX))
}

fn action(info: &ActionInfo) -> Action {
    Action {
        name: info.name.clone(),
        title: info.title.clone(),
        form: info.form.clone(),
        needs_approval: info.needs_approval,
    }
}

fn reference_of(instance: &str, id: &str) -> String {
    Reference::new(instance, id).map_or_else(|_| String::new(), |reference| reference.to_string())
}

fn item(instance: &str, info: &ItemInfo, leased: bool) -> Item {
    Item {
        reference: reference_of(instance, &info.id),
        id: info.id.clone(),
        title: info.title.clone(),
        kind: info.kind.clone(),
        hosts: info.hosts.clone(),
        places: info.places.iter().map(spot).collect(),
        fields: info
            .fields
            .iter()
            .map(|field| FieldRow {
                name: field.name.clone(),
                kind: field.kind.clone(),
                public: field.public,
                main: field.main,
            })
            .collect(),
        revision: info.revision.clone(),
        status: info.status.clone(),
        status_ends_in: seconds(info.status_ends_in),
        actions: info.actions.iter().map(action).collect(),
        leased,
    }
}

fn spot(place: &Place) -> Spot {
    Spot {
        text: place.to_string(),
        segments: place.segments.clone(),
    }
}

/// Puts back, where `redacted` holds the placeholder, each setting of `stored` that is a reference: it names where a
/// secret is kept and is no secret itself, so the form shows it as it is.
fn show_references(redacted: &mut Value, stored: &Value) {
    if TryAsRef::<str>::try_as_ref(&*redacted) == Some(PLACEHOLDER) {
        if let Some(text) = TryAsRef::<str>::try_as_ref(stored)
            && text.parse::<Reference>().is_ok()
        {
            *redacted = Value::from(text);
        }
        return;
    }
    if let (Some(map), Some(kept)) = (
        TryAsMut::<Map>::try_as_mut(redacted),
        TryAsRef::<Map>::try_as_ref(stored),
    ) {
        for (key, member) in map.iter_mut() {
            if let Some(other) = kept.get(key) {
                show_references(member, other);
            }
        }
    } else if let (Some(list), Some(kept)) = (
        TryAsMut::<List>::try_as_mut(redacted),
        TryAsRef::<List>::try_as_ref(stored),
    ) {
        for (member, other) in list.iter_mut().zip(kept.iter()) {
            show_references(member, other);
        }
    }
}

fn parse(reference: &str) -> Result<Reference, ProviderError> {
    reference
        .parse()
        .map_err(|_| ProviderError::bad_value("not a reference (secret:<instance>/<item>#<field>)"))
}

impl AppProvider {
    fn read(&self) -> RwLockReadGuard<'_, Opened> {
        self.opened.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_opened(&self) -> RwLockWriteGuard<'_, Opened> {
        self.opened.write().unwrap_or_else(PoisonError::into_inner)
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lease(&self, instance: &str, item: &str) -> Option<Secret<String>> {
        self.held()
            .leases
            .get(&(instance.to_owned(), item.to_owned()))
            .cloned()
    }

    fn row(&self, guacara: &Guacara, name: &str) -> Result<InstanceRow, ProviderError> {
        let settings = guacara
            .instance_settings(name)
            .ok_or_else(|| ProviderError::not_found(&format!("no instance named {name:?}")))?;
        let provider_name = guacara
            .providers()
            .into_iter()
            .find(|entry| entry.id == settings.provider)
            .map_or_else(|| settings.provider.clone(), |entry| entry.name);
        let mut row = InstanceRow {
            name: name.to_owned(),
            provider: settings.provider.clone(),
            provider_name,
            title: None,
            state: State::Broken,
            why: None,
            takes_secret: false,
            can_list: false,
            can_write: false,
            can_lock: false,
            can_act: false,
            can_place: false,
            can_write_places: false,
            locks_in: None,
            actions: Vec::new(),
            pending: self.held().unlock.contains_key(name),
        };
        let caller = caller();
        match guacara.describe(name, &caller) {
            Err(error) => row.why = Some(error.to_string()),
            Ok(info) => {
                row.title = Some(info.title);
                row.can_list = info.can_list;
                row.can_write = info.can_write;
                row.can_lock = info.can_lock;
                row.can_act = info.can_act;
                row.can_place = info.can_place;
                row.can_write_places = info.can_write_places;
                match guacara.state(name, &caller) {
                    Ok(lock) => {
                        row.state = state(&lock.state);
                        row.why = lock.why;
                        row.takes_secret = lock.takes_secret;
                        row.locks_in = seconds(lock.locks_in);
                        row.actions = lock.actions.iter().map(action).collect();
                    }
                    Err(error) => {
                        row.state = State::Unknown;
                        row.why = Some(error.to_string());
                    }
                }
            }
        }
        Ok(row)
    }

    /// The settings `request` asks to keep, with what the file holds put back where the form left the placeholder.
    fn merged(
        &self,
        opened: &Opened,
        request: &SavingInstance,
    ) -> Result<InstanceSettings, String> {
        let stored = request
            .previous
            .as_deref()
            .and_then(|previous| opened.settings.instances.get(previous))
            .filter(|stored| stored.provider == request.provider)
            .map(|stored| stored.settings.clone_in(Alloc::wiping()))
            .transpose()
            .map_err(|_| "the stored settings could not be copied".to_owned())?
            .unwrap_or_else(|| Map::new_in(Alloc::wiping()));
        let submitted = match &request.settings {
            Some(value) => value
                .clone_in(Alloc::wiping())
                .map_err(|_| "the settings could not be copied".to_owned())?,
            None => Value::from(Map::new_in(Alloc::wiping())),
        };
        let merged = match opened.guacara.settings_schema(&request.provider) {
            Some(schema) => {
                let inlined = inline_refs(&schema)
                    .map_err(|_| "the provider's schema could not be read".to_owned())?;
                match SchemaRef::new(&inlined) {
                    Some(reader) => unredact(reader, &submitted, &Value::from(stored), PLACEHOLDER)
                        .map_err(|_| {
                            "a secret left as it was has nothing kept for it: type it again"
                                .to_owned()
                        })?,
                    None => submitted,
                }
            }
            None => submitted,
        };
        let map = Map::from_value(&merged).map_err(|_| "the settings are not a map".to_owned())?;
        let unlock_with = match request.unlock_with.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(text) => Some(
                text.parse::<Reference>()
                    .map_err(|_| "`unlock_with` is not a reference".to_owned())?,
            ),
        };
        Ok(InstanceSettings {
            provider: request.provider.clone(),
            settings: map,
            unlock_with,
        })
    }
}

fn saved(outcome: Outcome, why: impl Into<String>) -> Saved {
    Saved {
        outcome,
        why: Some(why.into()),
    }
}

impl App for AppProvider {
    fn config(&self) -> Result<Config, ProviderError> {
        let opened = self.read();
        Ok(Config {
            path: opened.path.display().to_string(),
            problem: opened.problem.clone(),
            failed: opened
                .guacara
                .report()
                .failed
                .iter()
                .map(|line| format!("{}: {}", line.source, line.what))
                .collect(),
        })
    }

    fn providers(&self) -> Result<Providers, ProviderError> {
        let opened = self.read();
        let providers = opened
            .guacara
            .providers()
            .into_iter()
            .map(|entry| ProviderRow {
                // Inlined: a form reads one schema with no references in it.
                settings: opened
                    .guacara
                    .settings_schema(&entry.id)
                    .and_then(|schema| inline_refs(&schema).ok()),
                id: entry.id,
                name: entry.name,
                available: entry.available,
                why: entry.why,
            })
            .collect();
        Ok(Providers { providers })
    }

    fn instances(&self) -> Result<Instances, ProviderError> {
        let opened = self.read();
        let names: Vec<String> = opened.settings.instances.keys().cloned().collect();
        let instances = names
            .iter()
            .map(|name| self.row(&opened.guacara, name))
            .collect::<Result<_, _>>()?;
        Ok(Instances { instances })
    }

    fn state(&self, instance: &str) -> Result<InstanceRow, ProviderError> {
        self.row(&self.read().guacara, instance)
    }

    fn unlock(&self, instance: &str, request: Unlocking) -> Result<Value, ProviderError> {
        let opened = self.read();
        let token = self.held().unlock.remove(instance);
        let mut unlocking = guacara_api::Unlocking::default();
        unlocking.secret = request.secret;
        unlocking.input = request.input;
        unlocking.token = token;
        unlocking.caller = caller();
        let answer = match opened.guacara.unlock(instance, unlocking) {
            Ok(unlocked) => {
                if let Some(token) = unlocked.token {
                    self.held().unlock.insert(instance.to_owned(), token);
                }
                Unlocked {
                    outcome: outcome(&unlocked.outcome),
                    why: unlocked.why,
                    form: unlocked.form,
                    instance: self.row(&opened.guacara, instance).ok(),
                }
            }
            Err(error) => Unlocked {
                outcome: if matches!(error, Error::UnknownInstance { .. }) {
                    Outcome::Missing
                } else {
                    Outcome::Unavailable
                },
                why: Some(error.to_string()),
                form: None,
                instance: self.row(&opened.guacara, instance).ok(),
            },
        };
        wiped(&answer)
    }

    fn lock(&self, instance: &str) -> Result<InstanceRow, ProviderError> {
        let opened = self.read();
        self.held().forget(instance);
        opened
            .guacara
            .lock(instance, &caller())
            .map_err(|error| refused(&error))?;
        self.row(&opened.guacara, instance)
    }

    fn list(&self, instance: &str, request: Listing) -> Result<Items, ProviderError> {
        let opened = self.read();
        let mut items = Vec::new();
        let mut after: Option<String> = None;
        let mut more = false;
        for page in 0..PAGES {
            let mut listing = guacara_api::Listing::default();
            listing.query = request.query.clone().filter(|query| !query.is_empty());
            listing.under = request.under.as_deref().map(Place::parse);
            listing.deep = request.deep;
            listing.after = after.clone();
            listing.limit = Some(PAGE);
            listing.caller = caller();
            let listed = match opened.guacara.list(instance, listing) {
                Ok(listed) => listed,
                Err(error) => {
                    return Ok(Items {
                        outcome: Outcome::Unavailable,
                        why: Some(error.to_string()),
                        needs_person: false,
                        items: Vec::new(),
                        more: false,
                    });
                }
            };
            if !listed.outcome.is_done() {
                return Ok(Items {
                    outcome: outcome(&listed.outcome),
                    why: listed.why,
                    needs_person: listed.needs_person,
                    items: Vec::new(),
                    more: false,
                });
            }
            let held = self.held();
            items.extend(listed.items.iter().map(|info| {
                let leased = held
                    .leases
                    .contains_key(&(instance.to_owned(), info.id.clone()));
                item(instance, info, leased)
            }));
            drop(held);
            match listed.next {
                Some(next) if after.as_deref() != Some(next.as_str()) => {
                    after = Some(next);
                    more = page + 1 == PAGES;
                }
                _ => {
                    more = false;
                    break;
                }
            }
        }
        Ok(Items {
            outcome: Outcome::Done,
            why: None,
            needs_person: false,
            items,
            more,
        })
    }

    fn places(&self, instance: &str) -> Result<Places, ProviderError> {
        let opened = self.read();
        let mut placing = Placing::new(caller());
        placing.deep = true;
        let not = |outcome, why, needs_person| Places {
            outcome,
            why,
            needs_person,
            places: Vec::new(),
        };
        Ok(match opened.guacara.places(instance, placing) {
            Err(error) => not(Outcome::Unavailable, Some(error.to_string()), false),
            Ok(placed) if !placed.outcome.is_done() => {
                not(outcome(&placed.outcome), placed.why, placed.needs_person)
            }
            Ok(placed) => Places {
                outcome: Outcome::Done,
                why: None,
                needs_person: false,
                places: placed
                    .places
                    .iter()
                    .map(|info| PlaceRow {
                        text: info.place.to_string(),
                        segments: info.place.segments.clone(),
                        title: info.title.clone(),
                        kind: info.kind.clone(),
                        writable: info.writable,
                        items: info.items.map(|n| u32::try_from(n).unwrap_or(u32::MAX)),
                    })
                    .collect(),
            },
        })
    }

    fn look(&self, reference: &str) -> Result<Looked, ProviderError> {
        let reference = parse(reference)?;
        let (instance, id) = (reference.instance(), reference.item());
        let opened = self.read();
        let mut looking = Looking::default();
        looking.item = id.to_owned();
        looking.caller = caller();
        let looked = match opened.guacara.look(instance, looking) {
            Ok(looked) => looked,
            Err(error) => {
                return Ok(Looked {
                    outcome: Outcome::Unavailable,
                    why: Some(error.to_string()),
                    needs_person: false,
                    item: None,
                    public: Vec::new(),
                });
            }
        };
        let Some(info) = looked.item.filter(|_| looked.outcome.is_done()) else {
            return Ok(Looked {
                outcome: outcome(&looked.outcome),
                why: looked.why,
                needs_person: looked.needs_person,
                item: None,
                public: Vec::new(),
            });
        };
        let lease = self.lease(instance, id);
        let names: Vec<String> = info
            .fields
            .iter()
            .filter(|field| field.public)
            .map(|field| field.name.clone())
            .collect();
        let mut public = Vec::new();
        if !names.is_empty() {
            let mut reading = Reading::default();
            reading.item = id.to_owned();
            reading.fields = names.clone();
            reading.lease = lease.clone();
            reading.caller = caller();
            if let Ok(read) = opened.guacara.read(instance, reading)
                && read.outcome.is_done()
            {
                // Only what the provider calls public in both its listing and its answer, and only text.
                public = read
                    .fields
                    .iter()
                    .filter(|field| field.public && field.encoding.is_none())
                    .filter(|field| names.contains(&field.name))
                    .map(|field| PublicField {
                        name: field.name.clone(),
                        value: field.value.expose().clone(),
                    })
                    .collect();
            }
        }
        Ok(Looked {
            outcome: Outcome::Done,
            why: None,
            needs_person: false,
            item: Some(item(instance, &info, lease.is_some())),
            public,
        })
    }

    fn read_field(&self, reference: &str) -> Result<Value, ProviderError> {
        let reference = parse(reference)?;
        let (instance, id) = (reference.instance(), reference.item());
        let opened = self.read();
        let mut reading = Reading::default();
        reading.item = id.to_owned();
        reading.fields = reference.field().map(str::to_owned).into_iter().collect();
        reading.lease = self.lease(instance, id);
        reading.caller = caller();
        let not = |outcome, why: Option<String>, needs_person| Revealed {
            outcome,
            why,
            needs_person,
            value: None,
            kind: None,
            encoding: None,
            expires_in: None,
        };
        let answer = match opened.guacara.read(instance, reading) {
            Err(error) => not(Outcome::Unavailable, Some(error.to_string()), false),
            Ok(read) if !read.outcome.is_done() => {
                not(outcome(&read.outcome), read.why, read.needs_person)
            }
            Ok(read) => {
                let found: Option<&Field> = match reference.field() {
                    Some(name) => read.fields.iter().find(|field| field.name == name),
                    None => read.fields.first(),
                };
                match found {
                    None => not(
                        Outcome::Missing,
                        Some("the item has no such field".to_owned()),
                        false,
                    ),
                    Some(field) => Revealed {
                        outcome: Outcome::Done,
                        why: None,
                        needs_person: false,
                        value: Some(field.value.clone()),
                        kind: field.kind.clone(),
                        encoding: field.encoding.clone(),
                        expires_in: seconds(field.expires_in.or(read.expires_in)),
                    },
                }
            }
        };
        wiped(&answer)
    }

    fn write(&self, instance: &str, request: Writing) -> Result<Value, ProviderError> {
        let opened = self.read();
        let mut writing = guacara_api::Writing::default();
        writing.item = request.item;
        writing.title = request.title;
        writing.kind = request.kind;
        writing.hosts = request.hosts;
        writing.places = request
            .places
            .map(|places| places.iter().map(|text| Place::parse(text)).collect());
        writing.fields = request
            .fields
            .into_iter()
            .map(|new| {
                let mut field = Field::new(new.name, String::new());
                field.value = new.value;
                field.public = new.public;
                field.kind = new.kind;
                field
            })
            .collect();
        writing.drop = request.drop;
        writing.expect = request.expect;
        writing.create_only = request.create_only;
        writing.caller = caller();
        let answer = match opened.guacara.write(instance, writing) {
            Ok(written) => Written {
                outcome: outcome(&written.outcome),
                why: written.why,
                needs_person: written.needs_person,
                item: written.item,
                revision: written.revision,
            },
            Err(error) => Written {
                outcome: Outcome::Unavailable,
                why: Some(error.to_string()),
                needs_person: false,
                item: None,
                revision: None,
            },
        };
        wiped(&answer)
    }

    fn remove(&self, reference: &str, request: Removing) -> Result<Written, ProviderError> {
        let reference = parse(reference)?;
        let (instance, id) = (reference.instance(), reference.item());
        let opened = self.read();
        let mut removing = guacara_api::Removing::default();
        removing.item = id.to_owned();
        removing.expect = request.expect;
        removing.caller = caller();
        Ok(match opened.guacara.remove(instance, removing) {
            Ok(written) => {
                if written.outcome.is_done() {
                    self.held()
                        .leases
                        .remove(&(instance.to_owned(), id.to_owned()));
                }
                Written {
                    outcome: outcome(&written.outcome),
                    why: written.why,
                    needs_person: written.needs_person,
                    item: written.item,
                    revision: written.revision,
                }
            }
            Err(error) => Written {
                outcome: Outcome::Unavailable,
                why: Some(error.to_string()),
                needs_person: false,
                item: None,
                revision: None,
            },
        })
    }

    fn act(&self, instance: &str, request: Acting) -> Result<Value, ProviderError> {
        let opened = self.read();
        let item_id = request.item.clone().unwrap_or_default();
        let token_key = (instance.to_owned(), item_id.clone(), request.action.clone());
        let lease_key = (instance.to_owned(), item_id.clone());
        let (token, lease) = {
            let mut held = self.held();
            (
                held.act.remove(&token_key),
                held.leases.get(&lease_key).cloned(),
            )
        };
        let gave_lease = lease.is_some();
        let mut acting = guacara_api::Acting::default();
        acting.item = request.item.clone();
        acting.action = request.action;
        acting.input = request.input;
        acting.token = token;
        acting.lease = lease;
        acting.caller = caller();
        let answer = match opened.guacara.act(instance, acting, &caller()) {
            Ok(acted) => {
                let mut held = self.held();
                if let Some(token) = acted.token {
                    held.act.insert(token_key, token);
                }
                if let Some(lease) = acted.lease {
                    held.leases.insert(lease_key.clone(), lease);
                } else if gave_lease && acted.outcome.is_done() {
                    held.leases.remove(&lease_key);
                }
                let leased = request.item.is_some() && held.leases.contains_key(&lease_key);
                drop(held);
                Acted {
                    outcome: outcome(&acted.outcome),
                    why: acted.why,
                    needs_person: acted.needs_person,
                    item: acted.item.as_ref().map(|info| item(instance, info, leased)),
                    form: acted.form,
                    leased,
                    lease_ends_in: seconds(acted.lease_ends_in),
                }
            }
            Err(error) => Acted {
                outcome: Outcome::Unavailable,
                why: Some(error.to_string()),
                needs_person: false,
                item: None,
                form: None,
                leased: false,
                lease_ends_in: None,
            },
        };
        wiped(&answer)
    }

    fn generate(&self, request: Generating) -> Result<Value, ProviderError> {
        let value = generate::password(&request).map_err(|refusal| {
            ProviderError::bad_value(match refusal {
                generate::Refusal::Length => "a password has 4 to 128 characters",
                generate::Refusal::NoClass => "choose at least one kind of character",
                generate::Refusal::NoRandomness => "the system gave no randomness",
            })
        })?;
        wiped(&Generated { value })
    }

    fn instance_settings(&self, name: &str) -> Result<InstanceForm, ProviderError> {
        let opened = self.read();
        let stored = opened
            .guacara
            .instance_settings(name)
            .ok_or_else(|| ProviderError::not_found(&format!("no instance named {name:?}")))?;
        let empty = || Value::from(Map::new());
        let settings = match opened.guacara.settings_schema(&stored.provider) {
            None => empty(),
            Some(schema) => {
                let value = stored
                    .settings
                    .clone_in(Alloc::wiping())
                    .map(Value::from)
                    .map_err(|_| ProviderError::internal("the settings could not be copied"))?;
                let inlined = inline_refs(&schema).map_err(|_| {
                    ProviderError::internal("the provider's schema could not be read")
                })?;
                match SchemaRef::new(&inlined) {
                    Some(reader) => {
                        let mut redacted = redact(reader, &value, PLACEHOLDER).map_err(|_| {
                            ProviderError::internal("the settings could not be redacted")
                        })?;
                        show_references(&mut redacted, &value);
                        redacted
                    }
                    None => empty(),
                }
            }
        };
        Ok(InstanceForm {
            name: name.to_owned(),
            provider: stored.provider.clone(),
            settings,
            placeholder: PLACEHOLDER.to_owned(),
            unlock_with: stored.unlock_with.as_ref().map(ToString::to_string),
        })
    }

    fn save_instance(&self, request: SavingInstance) -> Result<Value, ProviderError> {
        let name = request.name.trim().to_owned();
        let answer = (|| {
            let mut opened = self.write_opened();
            if let Some(problem) = &opened.problem {
                return saved(
                    Outcome::Unavailable,
                    format!("the configuration could not be read, so it is not written: {problem}"),
                );
            }
            if name.is_empty() {
                return saved(Outcome::Refused, "an instance needs a name");
            }
            let previous = request.previous.as_deref().filter(|p| !p.is_empty());
            if previous != Some(name.as_str()) && opened.settings.instances.contains_key(&name) {
                return saved(
                    Outcome::Conflict,
                    format!("an instance named {name:?} is there already"),
                );
            }
            let settings = match self.merged(&opened, &request) {
                Ok(settings) => settings,
                Err(why) => return saved(Outcome::Refused, why),
            };
            if let Err(error) = opened.guacara.check_instance(&name, &settings) {
                return saved(Outcome::Refused, error.to_string());
            }
            let mut next = opened.settings.clone();
            if let Some(previous) = previous {
                next.instances.remove(previous);
            }
            next.instances.insert(name.clone(), settings.clone());
            if let Err(error) = next.write_file(&opened.path) {
                return saved(Outcome::Unavailable, error.to_string());
            }
            if let Err(error) = opened.guacara.set_instance(&name, settings) {
                return saved(Outcome::Refused, error.to_string());
            }
            if let Some(previous) = previous.filter(|previous| *previous != name) {
                let _ = opened.guacara.remove_instance(previous);
                self.held().forget(previous);
            }
            opened.settings = next;
            self.held().forget(&name);
            Saved {
                outcome: Outcome::Done,
                why: None,
            }
        })();
        wiped(&answer)
    }

    fn remove_instance(&self, name: &str) -> Result<Saved, ProviderError> {
        let mut opened = self.write_opened();
        if let Some(problem) = &opened.problem {
            return Ok(saved(
                Outcome::Unavailable,
                format!("the configuration could not be read, so it is not written: {problem}"),
            ));
        }
        if !opened.settings.instances.contains_key(name) {
            return Ok(saved(
                Outcome::Missing,
                format!("no instance named {name:?}"),
            ));
        }
        let mut next = opened.settings.clone();
        next.instances.remove(name);
        if let Err(error) = next.write_file(&opened.path) {
            return Ok(saved(Outcome::Unavailable, error.to_string()));
        }
        let _ = opened.guacara.remove_instance(name);
        opened.settings = next;
        self.held().forget(name);
        Ok(Saved {
            outcome: Outcome::Done,
            why: None,
        })
    }

    fn browsers(&self) -> Result<Browsers, ProviderError> {
        Ok(self.link.browsers())
    }

    fn serve_browsers(&self, on: bool) -> Result<Browsers, ProviderError> {
        self.link.serve(on, &self.opened);
        Ok(self.link.browsers())
    }

    fn answer_browser(&self, question: u32, yes: bool) -> Result<Browsers, ProviderError> {
        self.link.answer(question, yes);
        Ok(self.link.browsers())
    }

    fn forget_browser(&self, peer: &str) -> Result<Browsers, ProviderError> {
        self.link
            .forget(peer)
            .map_err(|error| ProviderError::refused(&error.to_string()))?;
        Ok(self.link.browsers())
    }
}
