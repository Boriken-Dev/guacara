//! The library behind the app's kind.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use core::sync::atomic::{AtomicU32, Ordering};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use guacara::serve::Given;
use guacara::{
    Access, Changes, Error, Guacara, InstanceSettings, ProgramSettings, RouteSettings, Settings,
    rest,
};
use guacara_api::{
    ActionInfo, Caller, Field, ItemInfo, LockState, Looking, Place, Placing, Reading, Reference,
    SettingUse,
};
use guatiao::library::ProviderError;
use guatiao::schema::{SchemaRef, UnredactError, inline_refs, redact, unredact};
use guatiao::{Alloc, FromValue, List, Map, Provider, Secret, ToValue, TryAsMut, TryAsRef, Value};

use crate::browsers::Link;
use crate::generate;
use crate::grants;
use crate::kinds::App;
use crate::model::{
    Acted, Acting, Action, Agents, AppSettings, BrowserSetup, Browsers, Config, FieldRow,
    Generated, Generating, InstanceForm, InstanceRow, Instances, Item, Items, KeyMade, Listing,
    Looked, Machine, MachineSettings, Machines, Nearby, Outcome, PairingRequest, PlaceRow, Places,
    Program, Programs, ProviderRow, Providers, PublicField, Removing, Revealed, RouteKindRow,
    RouteRow, Routes, SameVault, Saved, SavingInstance, SavingRoute, Serving, Sharing, Spot,
    SshKeys, State, Unlocked, Unlocking, WayTo, Ways, Web, Writing, Written,
};
use crate::registering::Registering;
use crate::serving::{Sharer, WEB, is_name, machine_id, own_id};

/// Who every call is made for.
pub const CALLER: &str = "guacara-app";

/// What stands where an instance's settings keep a secret, in [`InstanceForm`].
pub const PLACEHOLDER: &str = "\u{1}guacara-held\u{1}";

/// The most pages of a listing taken in one `list`.
pub(crate) const PAGES: usize = 50;

/// One page of a listing.
pub(crate) const PAGE: u32 = 1000;

/// What the file with the id of this installation ends in: the command's name for it too, so both are one device to a server.
const INSTALLATION: &str = "installation";
/// What the folder with what providers keep ends in, the command's too: a login is remembered for both.
const KEPT: &str = "kept";

/// The library over every provider the app has built in.
/// `config` is the configuration's file, beside which the id of this installation and what providers keep are.
fn builder(config: &Path) -> guacara::Builder {
    Guacara::builder()
        .libraries(guacara_providers::all())
        .installation(config.with_extension(INSTALLATION))
        .keeps(config.with_extension(KEPT))
}

fn caller() -> Caller {
    let mut caller = Caller::new(CALLER);
    caller.attended = true;
    caller
}

/// What the configuration holds, and the library built from it.
pub(crate) struct Opened {
    path: PathBuf,
    pub(crate) settings: Settings,
    problem: Option<String>,
    pub(crate) guacara: Guacara,
}

impl Opened {
    /// The instances that take the route `name`.
    fn taking(&self, name: &str) -> Vec<String> {
        let instances = self.settings.instances.iter();
        instances
            .filter(|(_, settings)| settings.route.as_deref() == Some(name))
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// The name of the setting that `provider` says is for `what`.
    fn setting(&self, provider: &str, what: SettingUse) -> Option<String> {
        what.find(&self.guacara.settings_schema(provider)?)
    }

    /// Whether the configuration may be written: not over a file that could not be read.
    pub(crate) fn writable(&self) -> Result<(), String> {
        match &self.problem {
            None => Ok(()),
            Some(problem) => Err(format!(
                "the configuration could not be read, so it is not written: {problem}"
            )),
        }
    }

    /// Changes the settings in the file and then here. An instance whose settings change is given to the library by the
    /// caller.
    pub(crate) fn change(
        &mut self,
        change: impl FnOnce(&mut Settings) -> Result<(), String>,
    ) -> Result<(), (Outcome, String)> {
        self.writable().map_err(|why| (Outcome::Unavailable, why))?;
        let mut next = self.settings.clone();
        change(&mut next).map_err(|why| (Outcome::Refused, why))?;
        next.write_file(&self.path)
            .map_err(|error| (Outcome::Unavailable, error.to_string()))?;
        self.settings = next;
        Ok(())
    }
}

impl Opened {
    /// [`Opened::change`] for what the person decides about others: it holds here from now on, also when the file cannot be
    /// written, so that what they take away is taken away.
    pub(crate) fn decide(
        &mut self,
        change: impl FnOnce(&mut Settings) -> Result<(), String>,
    ) -> Result<(), (Outcome, String)> {
        let mut next = self.settings.clone();
        change(&mut next).map_err(|why| (Outcome::Refused, why))?;
        self.settings = next;
        self.writable()
            .and_then(|()| {
                let written = self.settings.write_file(&self.path);
                written.map_err(|error| error.to_string())
            })
            .map_err(|why| {
                let why = format!("this holds until the app is closed, and was not kept: {why}");
                (Outcome::Unavailable, why)
            })
    }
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
    registering: Registering,
    sharer: Sharer,
    /// Read without the lock of `opened`, which a call that waits for a person may hold.
    changes: Changes,
    /// How many of the changes are the app's own.
    own: AtomicU32,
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

    /// Reads the file, builds the library and begins to serve what the file says the app serves. A file that cannot be
    /// read opens no instance and is told by [`App::config`]; nothing is written to it then.
    fn try_from(settings: AppSettings) -> Result<Self, ProviderError> {
        #[cfg(unix)]
        crate::files::allow_enough();
        let path = match settings.config {
            Some(path) => PathBuf::from(path),
            None => Settings::default_path().map_err(|error| refused(&error))?,
        };
        let link = Link::new(&path, settings.link);
        let registering = Registering::new(settings.command, settings.browser_profile);
        let (settings, mut problem) = if path.exists() {
            match Settings::from_file(&path) {
                Ok(settings) => (settings, None),
                Err(error) => (Settings::default(), Some(error.to_string())),
            }
        } else {
            (Settings::default(), None)
        };
        let guacara = match builder(&path).settings(settings.clone()).build() {
            Ok(guacara) => guacara,
            Err(error) => {
                problem = Some(error.to_string());
                builder(&path).build().map_err(|error| refused(&error))?
            }
        };
        let opened = Arc::new(RwLock::new(Opened {
            path,
            settings,
            problem,
            guacara,
        }));
        let changes = opened
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .guacara
            .changes();
        let sharer = Sharer::new(&opened);
        sharer.follow();
        Ok(Self {
            opened,
            held: Mutex::default(),
            link,
            registering,
            sharer,
            changes,
            own: AtomicU32::new(0),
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
        O::Unsupported => Outcome::Unsupported,
        O::Sealed => Outcome::Sealed,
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
        username: info.username.clone(),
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
        foreign: info.foreign,
        sealed_for: info.sealed_for.clone(),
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

fn text_of<'a>(settings: &'a Map, key: &str) -> Option<&'a str> {
    settings.get(key).and_then(TryAsRef::<str>::try_as_ref)
}

fn not_paired(name: &str) -> Saved {
    saved(
        Outcome::Missing,
        format!("no machine named {name:?} is paired"),
    )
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

    /// Turns something served on as [`Opened::change`] does, and off as [`Opened::decide`].
    fn switch(
        &self,
        on: bool,
        change: impl FnOnce(&mut Settings) -> Result<(), String>,
    ) -> Result<(), (Outcome, String)> {
        let mut opened = self.write_opened();
        if on {
            opened.change(change)
        } else {
            opened.decide(change)
        }
    }

    fn write_opened(&self) -> RwLockWriteGuard<'_, Opened> {
        self.opened.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many items were written or removed by something other than the app.
    fn others(&self) -> u32 {
        self.changes
            .count()
            .wrapping_sub(self.own.load(Ordering::SeqCst))
    }

    fn browsers_now(&self) -> Browsers {
        Browsers {
            changes: self.others(),
            ..self.link.browsers()
        }
    }

    fn sharing_now(&self) -> Sharing {
        Sharing {
            changes: self.others(),
            ..self.sharer.sharing()
        }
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
            relays: false,
            passes_on: settings.passes_on,
            passes_on_keys: settings.passes_on_keys,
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
                row.relays = info.relays;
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
            .filter(|stored| stored.provider == request.provider);
        let kept = |said: Option<bool>, held: fn(&InstanceSettings) -> bool| {
            said.unwrap_or_else(|| stored.is_some_and(held))
        };
        let passes_on = kept(request.passes_on, |stored| stored.passes_on);
        let passes_on_keys = kept(request.passes_on_keys, |stored| stored.passes_on_keys);
        let signs_sha1 = kept(request.signs_sha1, |stored| stored.signs_sha1);
        let route = match request.route.as_deref().map(str::trim) {
            None => stored.and_then(|stored| stored.route.clone()),
            Some(named) => Some(named.to_owned()).filter(|named| !named.is_empty()),
        };
        let schema = opened.guacara.settings_schema(&request.provider);
        let stored = stored.map(|stored| &stored.settings);
        let map = put_back(schema.as_ref(), request.settings.as_ref(), stored)?;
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
            route,
            passes_on,
            passes_on_keys,
            signs_sha1,
        })
    }
}

/// The settings a form gave, with what is `stored` put back where it left the placeholder.
fn put_back(
    schema: Option<&Value>,
    submitted: Option<&Value>,
    stored: Option<&Map>,
) -> Result<Map, String> {
    let copied = |_| "the settings could not be copied".to_owned();
    let empty = || Map::new_in(Alloc::wiping());
    let stored = stored.map(|stored| stored.clone_in(Alloc::wiping()));
    let stored = stored.transpose().map_err(copied)?.unwrap_or_else(empty);
    let submitted = submitted.map(|given| given.clone_in(Alloc::wiping()));
    let submitted = submitted.transpose().map_err(copied)?;
    let submitted = submitted.unwrap_or_else(|| Value::from(empty()));
    let inlined = schema.map(inline_refs).transpose();
    let inlined = inlined.map_err(|_| "the schema could not be read".to_owned())?;
    let merged = match inlined.as_ref().and_then(SchemaRef::new) {
        Some(reader) => unredact(reader, &submitted, &Value::from(stored), PLACEHOLDER)
            .map_err(|error| to_type_again(reader, &error))?,
        None => submitted,
    };
    Map::from_value(&merged).map_err(|_| "the settings are not a map".to_owned())
}

/// Settings for a form: every place the schema marks secret holds the placeholder, or the reference that is written there.
fn shown(schema: Option<&Value>, settings: &Map) -> Result<Value, ProviderError> {
    let failed = |what: &str| ProviderError::internal(what);
    let empty = || Value::from(Map::new());
    let Some(schema) = schema else {
        return Ok(empty());
    };
    let value = settings.clone_in(Alloc::wiping()).map(Value::from);
    let value = value.map_err(|_| failed("the settings could not be copied"))?;
    let inlined = inline_refs(schema).map_err(|_| failed("the schema could not be read"))?;
    let Some(reader) = SchemaRef::new(&inlined) else {
        return Ok(empty());
    };
    let mut redacted = redact(reader, &value, PLACEHOLDER)
        .map_err(|_| failed("the settings could not be redacted"))?;
    show_references(&mut redacted, &value);
    Ok(redacted)
}

/// Which secrets the form must bring again, by the titles the person sees: one kept for an address that changed is not
/// sent to the new one.
fn to_type_again(schema: SchemaRef<'_>, error: &UnredactError) -> String {
    let title = |key: &str| match schema.find(key).map(|field| field.title()) {
        Some(title) if !title.is_empty() => title.to_owned(),
        _ => key.to_owned(),
    };
    let UnredactError::Refused(bound) = error else {
        return "the settings could not be read".to_owned();
    };
    let each: Vec<String> = bound
        .iter()
        .map(|bound| match &bound.by {
            Some(by) => format!("{} (because {} changed)", title(&bound.key), title(by)),
            None => format!("{} (nothing is kept for it)", title(&bound.key)),
        })
        .collect();
    format!("type these again: {}", each.join(", "))
}

fn saved(outcome: Outcome, why: impl Into<String>) -> Saved {
    Saved {
        outcome,
        why: Some(why.into()),
    }
}

fn ended(changed: Result<(), (Outcome, String)>) -> Saved {
    match changed {
        Ok(()) => Saved {
            outcome: Outcome::Done,
            why: None,
        },
        Err((outcome, why)) => saved(outcome, why),
    }
}

impl App for AppProvider {
    fn config(&self) -> Result<Config, ProviderError> {
        let opened = self.read();
        Ok(Config {
            path: opened.path.display().to_string(),
            problem: opened.problem.clone(),
            libraries: opened
                .settings
                .libraries
                .iter()
                .map(|place| place.display().to_string())
                .collect(),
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
            .map(|entry| {
                let schema = opened.guacara.settings_schema(&entry.id);
                let setting =
                    |what: SettingUse| schema.as_ref().and_then(|schema| what.find(schema));
                ProviderRow {
                    machine: setting(SettingUse::MachineId)
                        .zip(setting(SettingUse::MachineAddress))
                        .map(|(id, address)| MachineSettings {
                            id,
                            certificate: setting(SettingUse::MachineCertificate),
                            address,
                        }),
                    makes_store: setting(SettingUse::MakesStore),
                    demonstration: setting(SettingUse::DemonstrationItems).is_some(),
                    // Inlined: a form reads one schema with no references in it.
                    settings: schema.as_ref().and_then(|schema| inline_refs(schema).ok()),
                    id: entry.id,
                    name: entry.name,
                    available: entry.available,
                    why: entry.why,
                }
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
            Ok(written) => {
                if written.outcome.is_done() {
                    self.own.fetch_add(1, Ordering::SeqCst);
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
                    self.own.fetch_add(1, Ordering::SeqCst);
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
        let schema = opened.guacara.settings_schema(&stored.provider);
        let settings = shown(schema.as_ref(), &stored.settings)?;
        Ok(InstanceForm {
            name: name.to_owned(),
            provider: stored.provider.clone(),
            settings,
            placeholder: PLACEHOLDER.to_owned(),
            unlock_with: stored.unlock_with.as_ref().map(ToString::to_string),
            route: stored.route.clone(),
            passes_on: stored.passes_on,
            passes_on_keys: stored.passes_on_keys,
            signs_sha1: stored.signs_sha1,
        })
    }

    fn save_instance(&self, request: SavingInstance) -> Result<Value, ProviderError> {
        let name = request.name.trim().to_owned();
        let answer = (|| {
            let mut opened = self.write_opened();
            if let Err(why) = opened.writable() {
                return saved(Outcome::Unavailable, why);
            }
            if name.is_empty() {
                return saved(Outcome::Refused, "an instance needs a name");
            }
            if name.contains('/') {
                return saved(Outcome::Refused, "a vault's name cannot hold a slash");
            }
            let previous = request.previous.as_deref().filter(|p| !p.is_empty());
            if previous != Some(name.as_str()) && opened.settings.instances.contains_key(&name) {
                return saved(
                    Outcome::Conflict,
                    format!("an instance named {name:?} is there already"),
                );
            }
            let mut settings = match self.merged(&opened, &request) {
                Ok(settings) => settings,
                Err(why) => return saved(Outcome::Refused, why),
            };
            // Another machine lets in the key it was paired with, which `serve.identity` may keep in a file of its own.
            if let Some(identity) = &opened.settings.serve.identity
                && let Some(key) = opened.setting(&settings.provider, SettingUse::MachineIdentity)
                && settings.settings.get(&key).is_none()
            {
                let identity = identity.display().to_string();
                settings.settings.set(&key, identity.as_str());
            }
            if let Err(error) = opened.guacara.check_instance(&name, &settings) {
                return saved(Outcome::Refused, error.to_string());
            }
            let mut next = opened.settings.clone();
            if let Some(previous) = previous {
                let was = next.instances.remove(previous);
                // What was granted of the vault goes with it, unless another vault takes its place.
                let same = was.is_some_and(|was| was.provider == settings.provider);
                grants::moved(&mut next, previous, same.then_some(name.as_str()));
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
        if let Err(why) = opened.writable() {
            return Ok(saved(Outcome::Unavailable, why));
        }
        if !opened.settings.instances.contains_key(name) {
            return Ok(saved(
                Outcome::Missing,
                format!("no instance named {name:?}"),
            ));
        }
        let mut next = opened.settings.clone();
        next.instances.remove(name);
        grants::moved(&mut next, name, None);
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

    fn add_library(&self, path: &str) -> Result<Saved, ProviderError> {
        let place = PathBuf::from(path);
        let mut opened = self.write_opened();
        if let Err(why) = opened.writable() {
            return Ok(saved(Outcome::Unavailable, why));
        }
        if !place.is_absolute() {
            return Ok(saved(Outcome::Refused, "give its whole path"));
        }
        if opened.settings.libraries.contains(&place) {
            return Ok(saved(Outcome::Conflict, "it is there already"));
        }
        let report = match opened.guacara.load_libraries(&place) {
            Ok(report) => report,
            Err(error) => return Ok(saved(Outcome::Refused, error.to_string())),
        };
        // One taken out and added again is still loaded.
        let loaded = |line: &guacara::Line| Path::new(&line.source).starts_with(&place);
        if !opened.guacara.report().loaded.iter().any(loaded) {
            let why = report.failed.first().or(report.skipped.first());
            return Ok(saved(
                Outcome::Refused,
                why.map_or_else(
                    || "there is no provider library there".to_owned(),
                    |line| line.what.clone(),
                ),
            ));
        }
        Ok(ended(opened.change(|settings| {
            settings.libraries.push(place);
            Ok(())
        })))
    }

    fn remove_library(&self, path: &str) -> Result<Saved, ProviderError> {
        Ok(ended(self.write_opened().change(|settings| {
            settings.libraries.retain(|place| place != Path::new(path));
            Ok(())
        })))
    }

    fn browsers(&self) -> Result<Browsers, ProviderError> {
        Ok(self.browsers_now())
    }

    fn serve_browsers(&self, on: bool) -> Result<Browsers, ProviderError> {
        self.link.serve(on, &self.opened);
        Ok(self.browsers_now())
    }

    fn answer_browser(&self, question: u32, yes: bool) -> Result<Browsers, ProviderError> {
        self.link.answer(question, yes);
        Ok(self.browsers_now())
    }

    fn answer_browser_save(&self, question: u32, choice: u32) -> Result<Browsers, ProviderError> {
        self.link.answer_save(question, choice);
        Ok(self.browsers_now())
    }

    fn forget_browser(&self, peer: &str) -> Result<Browsers, ProviderError> {
        self.link
            .forget(peer)
            .map_err(|error| ProviderError::refused(&error.to_string()))?;
        Ok(self.browsers_now())
    }

    fn browser_setup(&self) -> Result<BrowserSetup, ProviderError> {
        Ok(self.registering.setup())
    }

    fn set_up_browsers(&self, on: bool) -> Result<BrowserSetup, ProviderError> {
        Ok(self.registering.set_up(on))
    }

    fn sharing(&self) -> Result<Sharing, ProviderError> {
        Ok(self.sharing_now())
    }

    fn answer_request(&self, request: u32, yes: bool) -> Result<Sharing, ProviderError> {
        self.sharer.answer(request, yes);
        Ok(self.sharing_now())
    }

    fn refuse_requests(&self, request: u32) -> Result<Sharing, ProviderError> {
        self.sharer.refuse_all(request);
        Ok(self.sharing_now())
    }

    fn serve_keys(&self, on: bool) -> Result<Saved, ProviderError> {
        let changed = self.switch(on, |settings| {
            settings.ssh_agent.in_app = on;
            Ok(())
        });
        if changed.is_ok() || !on {
            let settings = self.read().settings.clone();
            self.sharer.run_agent(&settings);
        }
        Ok(ended(changed))
    }

    fn ssh_keys(&self) -> Result<SshKeys, ProviderError> {
        let settings = &self.read().settings;
        Ok(grants::offered(&settings.ssh_agent, |vault| {
            settings.instances.contains_key(vault)
        }))
    }

    fn save_ssh_keys(&self, request: SshKeys) -> Result<Saved, ProviderError> {
        Ok(ended(self.write_opened().decide(|settings| {
            grants::offer(&mut settings.ssh_agent, &request)
        })))
    }

    fn serve_machines(&self, on: bool, listen: &str) -> Result<Saved, ProviderError> {
        let listen = listen.trim();
        let changed = self.switch(on, |settings| {
            if !listen.is_empty() {
                settings.serve.listen = Some(listen.to_owned());
            } else if on && settings.serve.listen.is_none() {
                return Err("an address to listen on is needed".to_owned());
            }
            settings.serve.in_app = on;
            Ok(())
        });
        if changed.is_ok() || !on {
            let settings = self.read().settings.clone();
            self.sharer.run_machines(&settings);
        }
        Ok(ended(changed))
    }

    fn announce_machines(&self, on: bool) -> Result<Saved, ProviderError> {
        let changed = self.switch(on, |settings| {
            settings.serve.announce = on;
            Ok(())
        });
        if changed.is_ok() || !on {
            let settings = self.read().settings.clone();
            self.sharer.announce(&settings);
        }
        Ok(ended(changed))
    }

    fn save_serving(&self, request: Serving) -> Result<Saved, ProviderError> {
        let changed = self
            .write_opened()
            .change(|settings| grants::serve(&mut settings.serve, &request));
        if changed.is_ok() {
            let settings = self.read().settings.clone();
            self.sharer.run_machines(&settings);
        }
        Ok(ended(changed))
    }

    fn ways(&self) -> Result<Ways, ProviderError> {
        let opened = self.read();
        let same = opened.guacara.ways(&caller()).into_iter();
        Ok(Ways {
            same: same
                .map(|ways| SameVault {
                    ways: ways
                        .into_iter()
                        .map(|way| WayTo {
                            vault: way.instance,
                            within: way.within,
                        })
                        .collect(),
                })
                .collect(),
        })
    }

    fn routes(&self) -> Result<Routes, ProviderError> {
        let opened = self.read();
        let guacara = &opened.guacara;
        let kinds = guacara.route_kinds();
        let schema = |id: &str| kinds.iter().find(|kind| kind.id == id)?.settings.as_ref();
        let routes = guacara.routes().iter().map(|(name, route)| {
            Ok(RouteRow {
                name: name.clone(),
                kind: route.provider.clone(),
                settings: shown(schema(&route.provider), &route.settings)?,
                used_by: opened.taking(name),
                why: guacara
                    .check_route(name, route)
                    .err()
                    .map(|error| error.to_string()),
            })
        });
        let routes = routes.collect::<Result<_, ProviderError>>()?;
        let kinds = kinds.into_iter().map(|kind| RouteKindRow {
            // What the app does for a vault that names no route.
            ready: kind.ready && kind.id != "system",
            settings: kind
                .settings
                .as_ref()
                .and_then(|schema| inline_refs(schema).ok()),
            id: kind.id,
            name: kind.title,
            description: kind.description,
            references: kind.references,
        });
        Ok(Routes {
            kinds: kinds.collect(),
            routes,
            placeholder: PLACEHOLDER.to_owned(),
        })
    }

    fn save_route(&self, request: SavingRoute) -> Result<Saved, ProviderError> {
        let name = request.name.trim().to_owned();
        let mut opened = self.write_opened();
        let previous = request.previous.as_deref().filter(|name| !name.is_empty());
        if name.is_empty() {
            return Ok(saved(Outcome::Refused, "a route needs a name"));
        }
        let kinds = opened.guacara.route_kinds();
        // A vault that names a kind would mean the route from then on.
        let taken =
            opened.settings.routes.contains_key(&name) || kinds.iter().any(|kind| kind.id == name);
        if previous != Some(name.as_str()) && taken {
            let why = format!("a route named {name:?} is there already");
            return Ok(saved(Outcome::Conflict, why));
        }
        let stored = previous.and_then(|previous| opened.settings.routes.get(previous));
        let stored = stored.filter(|stored| stored.provider == request.kind);
        let schema = kinds.iter().find(|kind| kind.id == request.kind);
        let settings = put_back(
            schema.and_then(|kind| kind.settings.as_ref()),
            request.settings.as_ref(),
            stored.map(|stored| &stored.settings),
        );
        let settings = match settings {
            Ok(settings) => settings,
            Err(why) => return Ok(saved(Outcome::Refused, why)),
        };
        let route = RouteSettings {
            provider: request.kind,
            settings,
        };
        let mut routes = opened.settings.routes.clone();
        routes.insert(name.clone(), route);
        let renamed = previous.filter(|previous| *previous != name);
        let takers = renamed.map_or_else(Vec::new, |previous| opened.taking(previous));
        let before = opened.settings.routes.clone();
        // The old name stays until the vaults that take it have the new one.
        if let Err(error) = opened.guacara.set_routes(routes.clone()) {
            return Ok(saved(Outcome::Refused, error.to_string()));
        }
        if let Some(previous) = renamed {
            routes.remove(previous);
        }
        let kept = opened.change(|settings| {
            settings.routes.clone_from(&routes);
            for taker in &takers {
                if let Some(instance) = settings.instances.get_mut(taker) {
                    instance.route = Some(name.clone());
                }
            }
            Ok(())
        });
        if kept.is_err() {
            let _ = opened.guacara.set_routes(before);
            return Ok(ended(kept));
        }
        for taker in &takers {
            let settings = opened.settings.instances[taker].clone();
            let _ = opened.guacara.set_instance(taker, settings);
            self.held().forget(taker);
        }
        if renamed.is_some() {
            let _ = opened.guacara.set_routes(routes);
        }
        Ok(ended(kept))
    }

    fn remove_route(&self, name: &str) -> Result<Saved, ProviderError> {
        let mut opened = self.write_opened();
        let mut routes = opened.settings.routes.clone();
        if routes.remove(name).is_none() {
            return Ok(saved(Outcome::Missing, format!("no route named {name:?}")));
        }
        let takers = opened.taking(name);
        if !takers.is_empty() {
            let why = format!(
                "it is the way of {}: give them another first",
                takers.join(", ")
            );
            return Ok(saved(Outcome::Refused, why));
        }
        let kept = opened.change(|settings| {
            settings.routes.clone_from(&routes);
            Ok(())
        });
        if kept.is_ok() {
            let _ = opened.guacara.set_routes(routes);
        }
        Ok(ended(kept))
    }

    fn near(&self, listen: bool) -> Result<Nearby, ProviderError> {
        Ok(self.sharer.near(listen))
    }

    fn machines(&self) -> Result<Machines, ProviderError> {
        let settings = self.read().settings.clone();
        Ok(Machines {
            name: ["COMPUTERNAME", "HOSTNAME"]
                .iter()
                .find_map(|name| std::env::var(name).ok())
                .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty()),
            id: machine_id(&settings.serve),
            announces: settings.serve.announce,
            not_announced: self.sharer.not_announced(),
            listen: settings.serve.listen.clone(),
            machines: settings
                .peers
                .iter()
                .map(|(name, peer)| grants::machine(name, peer))
                .collect(),
            serving: grants::serving(&settings.serve),
        })
    }

    fn save_machine(&self, request: Machine) -> Result<Saved, ProviderError> {
        let address = request
            .address
            .as_deref()
            .map(str::trim)
            .filter(|address| !address.is_empty())
            .map(str::to_owned);
        let mut opened = self.write_opened();
        let Some(held) = opened.settings.peers.get(&request.name) else {
            return Ok(not_paired(&request.name));
        };
        let id = held.id.clone();
        let certificate = match request.certificate.as_deref().map(str::trim) {
            None => held.certificate.clone(),
            Some("") => None,
            Some(hash) => Some(hash.to_owned()),
        };
        // The vaults that machine keeps are asked for where it listens now.
        let moved: Vec<(String, InstanceSettings)> = opened
            .settings
            .instances
            .iter()
            .filter_map(|(name, held)| {
                let address = address.as_deref()?;
                let machine = opened.setting(&held.provider, SettingUse::MachineId)?;
                let listens = opened.setting(&held.provider, SettingUse::MachineAddress)?;
                let shows = opened.setting(&held.provider, SettingUse::MachineCertificate);
                let there = text_of(&held.settings, &machine) == Some(id.as_str());
                let same = text_of(&held.settings, &listens) == Some(address)
                    && shows.as_ref().is_none_or(|shows| {
                        text_of(&held.settings, shows) == certificate.as_deref()
                    });
                (there && !same).then(|| {
                    let mut held = held.clone();
                    held.settings.set(&listens, address);
                    if let Some(shows) = &shows {
                        match &certificate {
                            Some(hash) => held.settings.set(shows, hash.as_str()),
                            None => drop(held.settings.remove(shows)),
                        }
                    }
                    (name.clone(), held)
                })
            })
            .collect();
        let grant = |settings: &mut Settings| {
            if let Some(peer) = settings.peers.get_mut(&request.name) {
                peer.keys = grants::entries(&request.keys)?;
                peer.secrets = grants::entries(&request.secrets)?;
                peer.write = grants::entries(&request.write)?;
                peer.rules = grants::rules(
                    &peer.rules,
                    request.kept_from.as_deref(),
                    request.beyond.as_deref(),
                    request.folders.as_deref(),
                )?;
                peer.access = request.access;
                peer.confirm = request.ask;
                peer.address = address;
                peer.certificate = certificate;
            }
            settings.instances.extend(moved.iter().cloned());
            Ok(())
        };
        // An instance's settings are the file's: with those to change, nothing changes unless it is written.
        let changed = if moved.is_empty() {
            opened.decide(grant)
        } else {
            opened.change(grant)
        };
        if changed.is_ok() {
            for (name, held) in moved {
                if let Err(error) = opened.guacara.set_instance(&name, held) {
                    return Ok(saved(Outcome::Refused, error.to_string()));
                }
            }
        }
        Ok(ended(changed))
    }

    fn remove_machine(&self, name: &str) -> Result<Saved, ProviderError> {
        let mut opened = self.write_opened();
        if !opened.settings.peers.contains_key(name) {
            return Ok(not_paired(name));
        }
        Ok(ended(opened.decide(|settings| {
            settings.peers.remove(name);
            Ok(())
        })))
    }

    fn serve_programs(&self, on: bool) -> Result<Saved, ProviderError> {
        let changed = self.switch(on, |settings| {
            settings.serve.programs_in_app = on;
            if on {
                settings.serve.programs_id = Some(own_id(&settings.serve)?);
            }
            Ok(())
        });
        if changed.is_ok() || !on {
            let settings = self.read().settings.clone();
            self.sharer.run_programs(&settings);
        }
        Ok(ended(changed))
    }

    fn allow_program(
        &self,
        request: u32,
        access: Access,
        ask: bool,
    ) -> Result<Sharing, ProviderError> {
        let given = Given {
            access,
            confirm: ask,
        };
        self.sharer.allow(request, given);
        Ok(self.sharing_now())
    }

    fn programs(&self) -> Result<Programs, ProviderError> {
        let opened = self.read();
        let programs = opened.settings.programs.iter();
        Ok(Programs {
            programs: programs
                .map(|(name, program)| grants::program(name, program))
                .collect(),
        })
    }

    fn save_program(&self, request: Program) -> Result<Saved, ProviderError> {
        let changed = self.write_opened().decide(|settings| {
            let program = settings
                .programs
                .get_mut(&request.name)
                .ok_or_else(|| format!("no program named {:?} is known", request.name))?;
            program.secrets = grants::entries(&request.secrets)?;
            program.write = grants::entries(&request.write)?;
            program.rules = grants::rules(
                &program.rules,
                request.kept_from.as_deref(),
                request.beyond.as_deref(),
                request.folders.as_deref(),
            )?;
            program.access = request.access;
            program.confirm = request.ask;
            if let Some(runs) = request.runs_programs {
                program.runs_programs = runs;
            }
            Ok(())
        });
        Ok(ended(changed))
    }

    fn remove_program(&self, name: &str) -> Result<Saved, ProviderError> {
        let mut held = None;
        let removed = self.write_opened().decide(|settings| {
            held = settings.programs.remove(name);
            match held {
                Some(_) => Ok(()),
                None => Err(format!("no program named {name:?} is known")),
            }
        });
        if let Some(held) = held {
            self.sharer.forget_program(held.path.as_deref());
        }
        Ok(ended(removed))
    }

    fn web(&self) -> Result<Web, ProviderError> {
        let serve = &self.read().settings.serve;
        Ok(Web {
            on: serve.http_in_app,
            address: serve.http.clone().unwrap_or_else(|| WEB.to_owned()),
            hosts: serve.http_hosts.clone(),
            origins: serve.http_origins.clone(),
        })
    }

    fn serve_web(&self, request: Web) -> Result<Saved, ProviderError> {
        let words = |lines: Vec<String>| -> Vec<String> {
            let lines = lines.iter().map(|line| line.trim().to_owned());
            lines.filter(|line| !line.is_empty()).collect()
        };
        let on = request.on;
        let changed = self.switch(on, |settings| {
            let address = request.address.trim();
            settings.serve.http_in_app = on;
            if !address.is_empty() && (address != WEB || settings.serve.http.is_some()) {
                settings.serve.http = Some(address.to_owned());
            }
            settings.serve.http_hosts = words(request.hosts);
            settings.serve.http_origins = words(request.origins);
            Ok(())
        });
        if changed.is_ok() || !on {
            let settings = self.read().settings.clone();
            self.sharer.run_web(&settings);
        }
        Ok(ended(changed))
    }

    fn add_key(&self, name: &str, access: Access, ask: bool) -> Result<Value, ProviderError> {
        let mut made = KeyMade {
            outcome: Outcome::Unavailable,
            why: None,
            key: None,
        };
        let (key, id) = match rest::new_key() {
            Ok(new) => new,
            Err(error) => {
                made.why = Some(error.to_string());
                return wiped(&made);
            }
        };
        let program = ProgramSettings {
            id: id.to_string(),
            by_key: true,
            access,
            confirm: ask,
            ..ProgramSettings::default()
        };
        let mut opened = self.write_opened();
        // The key is told once, so it is worth something only if its line is in the file.
        let changed = if opened.settings.programs.contains_key(name) {
            Err((
                Outcome::Conflict,
                format!("there is a program named {name:?} already"),
            ))
        } else if !is_name(name) {
            let why = "a name is letters, digits, - and _, at most 64";
            Err((Outcome::Refused, why.to_owned()))
        } else {
            opened.change(|settings| {
                settings.programs.insert(name.to_owned(), program);
                Ok(())
            })
        };
        match changed {
            Ok(()) => (made.outcome, made.key) = (Outcome::Done, Some(key)),
            Err((outcome, why)) => (made.outcome, made.why) = (outcome, Some(why)),
        }
        wiped(&made)
    }

    fn pair_machine(&self, request: PairingRequest) -> Result<Value, ProviderError> {
        let to = request
            .to
            .map(|to| to.trim().to_owned())
            .filter(|to| !to.is_empty());
        let given = Given {
            access: request.access,
            confirm: request.ask.unwrap_or(true),
        };
        let certificate = request
            .certificate
            .map(|hash| hash.trim().to_owned())
            .filter(|hash| !hash.is_empty());
        let to = to.map(|to| (to, certificate));
        self.sharer
            .pair(request.name.trim(), given, to, request.pin);
        wiped(&self.sharer.pairing())
    }

    fn pairing(&self) -> Result<Value, ProviderError> {
        wiped(&self.sharer.pairing())
    }

    fn stop_pairing(&self) -> Result<Value, ProviderError> {
        self.sharer.stop_pairing();
        wiped(&self.sharer.pairing())
    }

    fn agents(&self) -> Result<Agents, ProviderError> {
        let opened = self.read();
        let mut agents = grants::agents(&opened.settings.agents);
        if Settings::default_path().ok().as_ref() != Some(&opened.path) {
            agents.arguments = vec!["--config".to_owned(), opened.path.display().to_string()];
        }
        agents.arguments.push("mcp".to_owned());
        let command = self.registering.command();
        agents.command = command.map(|path| path.display().to_string());
        Ok(agents)
    }

    fn save_agents(&self, request: Agents) -> Result<Saved, ProviderError> {
        Ok(ended(self.write_opened().change(|settings| {
            grants::allow(&mut settings.agents, &request)
        })))
    }
}
