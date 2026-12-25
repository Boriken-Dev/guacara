//! What an instance holds and the rules that act on it, as plain Rust with no kind in sight.

use alloc::collections::BTreeMap;
use core::ops::Bound;
use core::time::Duration;
use std::time::Instant;

use guacara_api::error::bad_value;
use guacara_api::guatiao::Secret;
use guacara_api::guatiao::library::ProviderError;
use guacara_api::{
    Acted, Acting, ActionInfo, Field, FieldInfo, ItemInfo, Listed, Listing, Lock, Outcome, Read,
    Reading, Removing, Unlocking, Writing, Written,
};

use crate::settings::MemorySettings;

/// The action that lends an item.
pub const CHECK_OUT: &str = "check_out";
/// The action that gives a lent item back.
pub const CHECK_IN: &str = "check_in";
/// The status of an item that is lent.
pub const CHECKED_OUT: &str = "checked_out";

/// The most items one page holds when the caller names no limit.
const PAGE: usize = 100;
/// The most items one page holds.
const MOST: usize = 1000;

/// Fields a write makes that hold no secret.
const PLAIN: [&str; 3] = ["username", "user", "url"];

#[derive(Debug)]
struct Stored {
    title: Option<String>,
    kind: String,
    fields: Vec<StoredField>,
    hosts: Vec<String>,
    revision: u64,
    lendable: bool,
    lent: Option<Lent>,
}

#[derive(Debug)]
struct StoredField {
    name: String,
    value: Secret<String>,
    kind: String,
    secret: bool,
}

#[derive(Debug)]
struct Lent {
    by: String,
    until: Instant,
}

/// Everything one instance holds.
#[derive(Debug)]
pub struct Store {
    items: BTreeMap<String, Stored>,
    /// The last revision handed out: one counter for the whole instance, so a removed item that is written again
    /// never repeats a revision.
    revisions: u64,
    password: Option<Secret<String>>,
    locked: bool,
    lend: Duration,
}

impl Store {
    /// An empty store that is never locked.
    pub fn empty() -> Self {
        Self {
            items: BTreeMap::new(),
            revisions: 0,
            password: None,
            locked: false,
            lend: Duration::from_secs(3600),
        }
    }

    /// The store `settings` describe.
    ///
    /// # Errors
    ///
    /// A bad value for an item with no id, two with one id, a field with no name, or a lease of no time.
    pub fn from_settings(settings: MemorySettings) -> Result<Self, ProviderError> {
        if settings.lend_seconds == 0 {
            return Err(bad_value("lend_seconds must be at least 1"));
        }
        let mut store = Self::empty();
        store.lend = Duration::from_secs(settings.lend_seconds);
        store.locked = settings.password.is_some();
        store.password = settings.password;
        for seed in settings.items {
            if seed.id.is_empty() {
                return Err(bad_value("an item needs an id"));
            }
            if store.items.contains_key(&seed.id) {
                return Err(bad_value("two items have the same id"));
            }
            let mut fields = Vec::new();
            for field in seed.fields {
                if field.name.is_empty() {
                    return Err(bad_value("a field needs a name"));
                }
                fields.push(StoredField {
                    kind: field_kind(&field.name),
                    name: field.name,
                    value: field.value,
                    secret: field.secret,
                });
            }
            store.revisions += 1;
            store.items.insert(
                seed.id,
                Stored {
                    title: seed.title,
                    kind: if seed.kind.is_empty() {
                        "login".to_owned()
                    } else {
                        seed.kind
                    },
                    fields,
                    hosts: seed.hosts,
                    revision: store.revisions,
                    lendable: seed.lendable,
                    lent: None,
                },
            );
        }
        Ok(store)
    }

    /// Whether any item can be checked out.
    pub fn has_lendable(&self) -> bool {
        self.items.values().any(|item| item.lendable)
    }

    /// Whether it can be locked.
    pub fn can_lock(&self) -> bool {
        self.password.is_some()
    }

    /// How it stands.
    pub fn state(&self) -> Lock {
        if self.locked {
            Lock::locked("locked with a password", true)
        } else {
            Lock::unlocked()
        }
    }

    /// Opens it for `request`'s secret.
    ///
    /// # Errors
    ///
    /// Unsupported when it has no password; a bad value, leaving it locked, for a secret that is not the password.
    pub fn unlock(&mut self, request: Unlocking) -> Result<(), ProviderError> {
        let Some(password) = &self.password else {
            return Err(guacara_api::error::unsupported(
                "this instance has no password",
            ));
        };
        let given = request
            .secret
            .as_ref()
            .map(|secret| secret.expose().as_bytes());
        if !same(password.expose().as_bytes(), given) {
            return Err(bad_value("the secret does not unlock it"));
        }
        self.locked = false;
        Ok(())
    }

    /// Closes it.
    ///
    /// # Errors
    ///
    /// Unsupported when it has no password.
    pub fn lock(&mut self) -> Result<Lock, ProviderError> {
        if self.password.is_none() {
            return Err(guacara_api::error::unsupported(
                "this instance has no password",
            ));
        }
        self.locked = true;
        Ok(self.state())
    }

    /// What `request` asks for, or why it cannot be had.
    pub fn read(&mut self, request: &Reading) -> Read {
        if self.locked {
            return locked_read();
        }
        self.expire();
        let Some(item) = self.items.get(&request.item) else {
            return Read::not(Outcome::Missing, "no such item");
        };
        let mut fields = Vec::new();
        if request.fields.is_empty() {
            for stored in &item.fields {
                fields.push(copy(stored));
            }
        } else {
            for name in &request.fields {
                match item.fields.iter().find(|stored| &stored.name == name) {
                    Some(stored) => fields.push(copy(stored)),
                    None => return Read::not(Outcome::Missing, "the item has no such field"),
                }
            }
        }
        let mut read = Read::of(fields);
        read.revision = Some(item.revision.to_string());
        read.expires_in = item
            .lent
            .as_ref()
            .filter(|lent| lent.by == request.caller.who)
            .map(|lent| seconds_until(lent.until));
        read
    }

    /// A page of what it holds.
    pub fn list(&mut self, request: &Listing) -> Listed {
        let mut listed = Listed::default();
        if self.locked {
            listed.outcome = Outcome::Locked;
            listed.why = Some("locked".to_owned());
            return listed;
        }
        self.expire();
        let limit = request
            .limit
            .map_or(PAGE, |limit| usize::try_from(limit).unwrap_or(MOST))
            .clamp(1, MOST);
        let start = match &request.after {
            Some(after) => Bound::Excluded(after.as_str()),
            None => Bound::Unbounded,
        };
        for (id, item) in self.items.range::<str, _>((start, Bound::Unbounded)) {
            if !request
                .query
                .as_deref()
                .is_none_or(|query| holds(id, item, query))
            {
                continue;
            }
            if listed.items.len() == limit {
                listed.next = listed.items.last().map(|last| last.id.clone());
                break;
            }
            listed.items.push(info(id, item));
        }
        listed
    }

    /// Keeps what `request` names.
    ///
    /// # Errors
    ///
    /// A bad value for an item with no id or a field with no name.
    pub fn write(&mut self, request: Writing) -> Result<Written, ProviderError> {
        if self.locked {
            return Ok(not_written(Outcome::Locked, "locked", None));
        }
        if request.item.is_empty() {
            return Err(bad_value("an item needs an id"));
        }
        if request.fields.iter().any(|field| field.name.is_empty()) {
            return Err(bad_value("a field needs a name"));
        }
        self.expire();
        let current = self.items.get(&request.item).map(|item| item.revision);
        if let Some(expect) = &request.expect
            && current.map(|revision| revision.to_string()).as_deref() != Some(expect.as_str())
        {
            return Ok(not_written(
                Outcome::Conflict,
                "the item is not at the revision named",
                current,
            ));
        }
        self.revisions += 1;
        let revision = self.revisions;
        let item = self.items.entry(request.item).or_insert_with(|| Stored {
            title: None,
            kind: "login".to_owned(),
            fields: Vec::new(),
            hosts: Vec::new(),
            revision,
            lendable: false,
            lent: None,
        });
        item.revision = revision;
        for field in request.fields {
            let Field { name, value, .. } = field;
            match item.fields.iter_mut().find(|stored| stored.name == name) {
                Some(stored) => stored.value = value,
                None => item.fields.push(StoredField {
                    kind: field_kind(&name),
                    secret: !PLAIN.contains(&name.as_str()),
                    name,
                    value,
                }),
            }
        }
        let mut written = Written::default();
        written.revision = Some(revision.to_string());
        Ok(written)
    }

    /// Removes the item `request` names.
    pub fn remove(&mut self, request: &Removing) -> Written {
        if self.locked {
            return not_written(Outcome::Locked, "locked", None);
        }
        let Some(item) = self.items.get(&request.item) else {
            return not_written(Outcome::Missing, "no such item", None);
        };
        if let Some(expect) = &request.expect
            && item.revision.to_string() != *expect
        {
            return not_written(
                Outcome::Conflict,
                "the item is not at the revision named",
                Some(item.revision),
            );
        }
        self.items.remove(&request.item);
        Written::default()
    }

    /// Does the action `request` names.
    ///
    /// # Errors
    ///
    /// A bad value for an action the instance does not have.
    pub fn act(&mut self, request: &Acting) -> Result<Acted, ProviderError> {
        if self.locked {
            return Ok(not_acted(Outcome::Locked, "locked", None));
        }
        if request.action != CHECK_OUT && request.action != CHECK_IN {
            return Err(bad_value("the actions are check_out and check_in"));
        }
        self.expire();
        let lend = self.lend;
        let Some(item) = self.items.get_mut(&request.item) else {
            return Ok(not_acted(Outcome::Missing, "no such item", None));
        };
        let who = request.caller.who.as_str();
        if !item.lendable {
            return Ok(not_acted(Outcome::Refused, "the item is not lent", None));
        }
        let holder = item.lent.as_ref().map(|lent| lent.by.as_str());
        if request.action == CHECK_OUT {
            if holder.is_some_and(|holder| holder != who) {
                return Ok(not_acted(
                    Outcome::Waiting,
                    "it is checked out by another caller",
                    Some(info(&request.item, item)),
                ));
            }
            let held = request.caller.seconds.map_or(lend, |seconds| {
                Duration::from_secs(seconds.max(1)).min(lend)
            });
            item.lent = Some(Lent {
                by: who.to_owned(),
                until: Instant::now() + held,
            });
        } else {
            if holder.is_some_and(|holder| holder != who) {
                return Ok(not_acted(
                    Outcome::Refused,
                    "it is checked out by another caller",
                    Some(info(&request.item, item)),
                ));
            }
            item.lent = None;
        }
        let mut acted = Acted::default();
        acted.item = Some(info(&request.item, item));
        Ok(acted)
    }

    /// Ends the check outs whose time has run out.
    fn expire(&mut self) {
        let now = Instant::now();
        for item in self.items.values_mut() {
            if item.lent.as_ref().is_some_and(|lent| lent.until <= now) {
                item.lent = None;
            }
        }
    }
}

fn field_kind(name: &str) -> String {
    match name {
        "password" => "password",
        "url" => "url",
        _ => "text",
    }
    .to_owned()
}

fn copy(stored: &StoredField) -> Field {
    Field::new(stored.name.as_str(), stored.value.expose().as_str())
}

fn locked_read() -> Read {
    let mut read = Read::not(Outcome::Locked, "locked");
    read.needs_person = true;
    read
}

fn not_written(outcome: Outcome, why: &str, revision: Option<u64>) -> Written {
    let mut written = Written::default();
    written.outcome = outcome;
    written.why = Some(why.to_owned());
    written.revision = revision.map(|revision| revision.to_string());
    written
}

fn not_acted(outcome: Outcome, why: &str, item: Option<ItemInfo>) -> Acted {
    let mut acted = Acted::default();
    acted.outcome = outcome;
    acted.why = Some(why.to_owned());
    acted.item = item;
    acted
}

fn holds(id: &str, item: &Stored, query: &str) -> bool {
    let query = query.to_lowercase();
    id.to_lowercase().contains(&query)
        || item
            .title
            .as_ref()
            .is_some_and(|title| title.to_lowercase().contains(&query))
        || item
            .hosts
            .iter()
            .any(|host| host.to_lowercase().contains(&query))
}

fn info(id: &str, item: &Stored) -> ItemInfo {
    let mut info = ItemInfo::new(id, item.kind.as_str());
    info.title = item.title.clone();
    info.fields = item
        .fields
        .iter()
        .map(|field| FieldInfo::new(field.name.as_str(), field.kind.as_str(), field.secret))
        .collect();
    info.hosts = item.hosts.clone();
    info.revision = Some(item.revision.to_string());
    if item.lendable {
        let mut action = ActionInfo::default();
        match &item.lent {
            Some(lent) => {
                info.status = Some(CHECKED_OUT.to_owned());
                info.status_ends_in = Some(seconds_until(lent.until));
                action.name = CHECK_IN.to_owned();
                action.title = Some("Check in".to_owned());
            }
            None => {
                action.name = CHECK_OUT.to_owned();
                action.title = Some("Check out".to_owned());
            }
        }
        info.actions = vec![action];
    }
    info
}

/// Whole seconds from now to `end`, rounded up.
fn seconds_until(end: Instant) -> u64 {
    let left = end.saturating_duration_since(Instant::now());
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}

/// Whether `given` is `password`, without stopping at the first byte that differs.
fn same(password: &[u8], given: Option<&[u8]>) -> bool {
    let Some(given) = given else { return false };
    let mut differs = password.len() ^ given.len();
    for (at, byte) in password.iter().enumerate() {
        differs |= usize::from(*byte ^ given.get(at).copied().unwrap_or(0));
    }
    differs == 0
}
