//! What an instance holds and the rules that act on it, as plain Rust with no kind in sight.

use alloc::collections::BTreeMap;
use core::ops::Bound;
use core::time::Duration;
use std::hash::RandomState;
use std::time::Instant;

use guacara_api::error::{bad_value, unsupported};
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{FromValue, Schema, Secret};
use guacara_api::{
    Acted, Acting, ActionInfo, Field, FieldInfo, ItemInfo, Listed, Listing, Lock, Looked, Looking,
    Outcome, Read, Reading, Removing, Unlocked, Unlocking, Writing, Written,
};

use crate::settings::MemorySettings;

/// The action that lends an item.
pub const CHECK_OUT: &str = "check_out";
/// The action that gives a lent item back.
pub const CHECK_IN: &str = "check_in";
/// The status of an item that is lent.
pub const CHECKED_OUT: &str = "checked_out";
/// The action of the provider itself that changes its password.
pub const SET_PASSWORD: &str = "set_password";

/// The most items one page holds when the caller names no limit.
const PAGE: usize = 100;
/// The most items one page holds.
const MOST: usize = 1000;

/// What `set_password` is given.
#[derive(FromValue, Schema)]
#[map(crate = ::guacara_api::guatiao)]
struct NewPassword {
    /// The password that unlocks the instance from now on.
    password: Secret<String>,
}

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
    public: bool,
}

#[derive(Debug)]
struct Lent {
    by: String,
    lease: String,
    until: Instant,
}

/// Everything one instance holds.
#[derive(Debug)]
pub struct Store {
    items: BTreeMap<String, Stored>,
    /// The last revision handed out: one counter for the whole instance, so a removed item that is written again
    /// never repeats a revision, and a revision says nothing of the value.
    revisions: u64,
    /// How many ids and leases were made, so no two are alike.
    made: u64,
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
            made: 0,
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
                    kind: if field.kind.is_empty() {
                        field_kind(&field.name)
                    } else {
                        field.kind
                    },
                    name: field.name,
                    value: field.value,
                    public: field.public,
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

    /// How it stands, with the actions of the instance itself while it is open.
    pub fn state(&self) -> Lock {
        if self.locked {
            return Lock::locked("locked with a password", true);
        }
        if self.password.is_none() {
            return Lock::unlocked();
        }
        let mut change = ActionInfo::default();
        change.name = SET_PASSWORD.to_owned();
        change.title = Some("Change the password".to_owned());
        change.form = NewPassword::schema().ok();
        Lock::unlocked().with_actions(vec![change])
    }

    /// Opens it for `request`'s secret: refused, as data, for one that is not the password.
    ///
    /// # Errors
    ///
    /// Unsupported when it has no password.
    pub fn unlock(&mut self, request: Unlocking) -> Result<Unlocked, ProviderError> {
        let Some(password) = &self.password else {
            return Err(unsupported("this instance has no password"));
        };
        let given = request
            .secret
            .as_ref()
            .map(|secret| secret.expose().as_bytes());
        if !same(password.expose().as_bytes(), given) {
            return Ok(Unlocked::not(
                Outcome::Refused,
                "the secret does not unlock it",
            ));
        }
        self.locked = false;
        Ok(Unlocked::done(self.state()))
    }

    /// Closes it.
    ///
    /// # Errors
    ///
    /// Unsupported when it has no password.
    pub fn lock(&mut self) -> Result<Lock, ProviderError> {
        if self.password.is_none() {
            return Err(unsupported("this instance has no password"));
        }
        self.locked = true;
        Ok(self.state())
    }

    /// What `request` asks for, or why it cannot be had.
    pub fn read(&mut self, request: &Reading) -> Read {
        if self.locked {
            return Read::not(Outcome::Locked, "locked").needing_a_person();
        }
        self.expire();
        let Some(item) = self.items.get(&request.item) else {
            return Read::not(Outcome::Missing, "no such item");
        };
        let held = item.lent.as_ref().filter(|lent| match &request.lease {
            Some(lease) => &lent.lease == lease,
            None => lent.by == request.caller.who,
        });
        if request.lease.is_some() && held.is_none() {
            return Read::not(Outcome::Refused, "the lease is not current");
        }
        let revision = item.revision.to_string();
        let lease = held.map(|lent| lent.lease.clone());
        let expires_in = held.map(|lent| seconds_until(lent.until));
        if request.unless_revision.as_deref() == Some(revision.as_str()) {
            return Read::unchanged(revision.as_str()).with_revision(revision, lease, expires_in);
        }
        let main = main_field(item);
        let mut fields = Vec::new();
        if request.fields.is_empty() {
            if let Some(stored) = main.and_then(|name| item.fields.iter().find(|f| f.name == name))
            {
                fields.push(copy(stored));
            }
        } else {
            for name in &request.fields {
                if let Some(stored) = item.fields.iter().find(|stored| &stored.name == name) {
                    fields.push(copy(stored));
                }
            }
        }
        Read::of(fields).with_revision(revision, lease, expires_in)
    }

    /// A page of what it holds.
    pub fn list(&mut self, request: &Listing) -> Listed {
        if self.locked {
            let mut listed = Listed::not(Outcome::Locked, "locked");
            listed.needs_person = true;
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
        let mut items: Vec<ItemInfo> = Vec::new();
        let mut next = None;
        for (id, item) in self.items.range::<str, _>((start, Bound::Unbounded)) {
            if !request
                .query
                .as_deref()
                .is_none_or(|query| holds(id, item, query))
            {
                continue;
            }
            if !request
                .host
                .as_deref()
                .is_none_or(|host| is_for(item, host))
            {
                continue;
            }
            if items.len() == limit {
                next = items.last().map(|last| last.id.clone());
                break;
            }
            items.push(info(id, item));
        }
        Listed::of(items, next)
    }

    /// One item as it stands.
    pub fn look(&mut self, request: &Looking) -> Looked {
        if self.locked {
            let mut looked = Looked::not(Outcome::Locked, "locked");
            looked.needs_person = true;
            return looked;
        }
        self.expire();
        match self.items.get(&request.item) {
            Some(item) => Looked::of(info(&request.item, item)),
            None => Looked::not(Outcome::Missing, "no such item"),
        }
    }

    /// Keeps what `request` names.
    ///
    /// # Errors
    ///
    /// A bad value for an empty item id, a field with no name, or options, which it does not take.
    pub fn write(&mut self, request: Writing) -> Result<Written, ProviderError> {
        if self.locked {
            let mut written = Written::not(Outcome::Locked, "locked", None);
            written.needs_person = true;
            return Ok(written);
        }
        if request.item.as_deref() == Some("") {
            return Err(bad_value("an item needs an id"));
        }
        if request.fields.iter().any(|field| field.name.is_empty()) {
            return Err(bad_value("a field needs a name"));
        }
        if request.options.is_some() {
            return Err(bad_value("this provider takes no options"));
        }
        self.expire();
        let id = match request.item {
            Some(id) => id,
            None => self.fresh_id(),
        };
        let current = self.items.get(&id).map(|item| item.revision);
        if request.create_only && current.is_some() {
            return Ok(Written::not(
                Outcome::Conflict,
                "the item is already there",
                current.map(|revision| revision.to_string()),
            ));
        }
        if let Some(expect) = &request.expect
            && current.map(|revision| revision.to_string()).as_deref() != Some(expect.as_str())
        {
            return Ok(Written::not(
                Outcome::Conflict,
                "the item is not at the revision named",
                current.map(|revision| revision.to_string()),
            ));
        }
        self.revisions += 1;
        let revision = self.revisions;
        let item = self.items.entry(id.clone()).or_insert_with(|| Stored {
            title: None,
            kind: "login".to_owned(),
            fields: Vec::new(),
            hosts: Vec::new(),
            revision,
            lendable: false,
            lent: None,
        });
        item.revision = revision;
        if request.title.is_some() {
            item.title = request.title;
        }
        if let Some(kind) = request.kind {
            item.kind = kind;
        }
        if !request.hosts.is_empty() {
            item.hosts = request.hosts;
        }
        item.fields
            .retain(|field| !request.drop.contains(&field.name));
        for field in request.fields {
            let Field {
                name,
                value,
                kind,
                public,
                ..
            } = field;
            let kind = kind.unwrap_or_else(|| field_kind(&name));
            match item.fields.iter_mut().find(|stored| stored.name == name) {
                Some(stored) => {
                    stored.value = value;
                    stored.kind = kind;
                    stored.public = public;
                }
                None => item.fields.push(StoredField {
                    name,
                    value,
                    kind,
                    public,
                }),
            }
        }
        Ok(Written::done(Some(id), Some(revision.to_string())))
    }

    /// Removes the item `request` names.
    pub fn remove(&mut self, request: &Removing) -> Written {
        if self.locked {
            let mut written = Written::not(Outcome::Locked, "locked", None);
            written.needs_person = true;
            return written;
        }
        let Some(item) = self.items.get(&request.item) else {
            return Written::not(Outcome::Missing, "no such item", None);
        };
        if let Some(expect) = &request.expect
            && item.revision.to_string() != *expect
        {
            return Written::not(
                Outcome::Conflict,
                "the item is not at the revision named",
                Some(item.revision.to_string()),
            );
        }
        self.items.remove(&request.item);
        Written::done(Some(request.item.clone()), None)
    }

    /// Does the action `request` names, on an item or on the instance.
    ///
    /// # Errors
    ///
    /// A bad value for an action the instance does not have, or for input that is not what the action takes.
    pub fn act(&mut self, request: Acting) -> Result<Acted, ProviderError> {
        if self.locked {
            let mut acted = Acted::not(Outcome::Locked, "locked", None);
            acted.needs_person = true;
            return Ok(acted);
        }
        let Some(id) = request.item.clone() else {
            return self.act_on_the_instance(&request);
        };
        if request.action != CHECK_OUT && request.action != CHECK_IN {
            return Err(bad_value(
                "the actions of an item are check_out and check_in",
            ));
        }
        self.expire();
        self.made += 1;
        let (lend, made) = (self.lend, self.made);
        let Some(item) = self.items.get_mut(&id) else {
            return Ok(Acted::not(Outcome::Missing, "no such item", None));
        };
        if !item.lendable {
            return Ok(Acted::not(Outcome::Refused, "the item is not lent", None));
        }
        let who = request.caller.who.as_str();
        let holder = item.lent.as_ref().map(|lent| lent.by.as_str());
        let mut lease = None;
        if request.action == CHECK_OUT {
            if holder.is_some_and(|holder| holder != who) {
                return Ok(Acted::not(
                    Outcome::Waiting,
                    "it is checked out by another caller",
                    Some(info(&id, item)),
                ));
            }
            let held = request.caller.seconds.map_or(lend, |seconds| {
                Duration::from_secs(seconds.max(1)).min(lend)
            });
            let current = item.lent.take().map(|lent| lent.lease);
            let kept = current.unwrap_or_else(|| new_lease(made));
            item.lent = Some(Lent {
                by: who.to_owned(),
                lease: kept.clone(),
                until: Instant::now() + held,
            });
            lease = Some(kept);
        } else if let Some(named) = &request.lease {
            if item.lent.as_ref().is_some_and(|lent| &lent.lease == named) {
                item.lent = None;
            }
        } else {
            if holder.is_some_and(|holder| holder != who) {
                return Ok(Acted::not(
                    Outcome::Refused,
                    "it is checked out by another caller",
                    Some(info(&id, item)),
                ));
            }
            item.lent = None;
        }
        Ok(Acted::done(Some(info(&id, item))).with_lease(lease))
    }

    fn act_on_the_instance(&mut self, request: &Acting) -> Result<Acted, ProviderError> {
        if request.action != SET_PASSWORD {
            return Err(bad_value("the action of the instance is set_password"));
        }
        if self.password.is_none() {
            return Ok(Acted::not(
                Outcome::Refused,
                "this instance has no password",
                None,
            ));
        }
        let Some(input) = &request.input else {
            return Err(bad_value("set_password takes a password"));
        };
        let new = NewPassword::from_value(input)
            .map_err(|_| bad_value("set_password takes a password"))?;
        if new.password.expose().is_empty() {
            return Err(bad_value("a password is not empty"));
        }
        self.password = Some(new.password);
        Ok(Acted::done(None))
    }

    /// An id no item has.
    fn fresh_id(&mut self) -> String {
        loop {
            self.made += 1;
            let id = format!("item-{}", self.made);
            if !self.items.contains_key(&id) {
                return id;
            }
        }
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
        "totp" => "totp",
        "totp_seed" => "totp_seed",
        _ => "text",
    }
    .to_owned()
}

/// The field a read that names none reads: the password, else the first secret field that is no seed or key.
fn main_field(item: &Stored) -> Option<&str> {
    item.fields
        .iter()
        .find(|field| field.name == "password")
        .or_else(|| {
            item.fields
                .iter()
                .find(|field| !field.public && field.kind != "totp_seed" && field.kind != "key")
        })
        .map(|field| field.name.as_str())
}

fn copy(stored: &StoredField) -> Field {
    let mut field = Field::new(stored.name.as_str(), stored.value.expose().as_str());
    field.kind = Some(stored.kind.clone());
    field.public = stored.public;
    field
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

/// Whether one of the item's hosts is `host`, compared as names without regard to case.
fn is_for(item: &Stored, host: &str) -> bool {
    item.hosts
        .iter()
        .any(|name| name.eq_ignore_ascii_case(host))
}

fn info(id: &str, item: &Stored) -> ItemInfo {
    let main = main_field(item);
    let fields = item
        .fields
        .iter()
        .map(|field| {
            let mut info = FieldInfo::new(field.name.as_str(), field.kind.as_str());
            info.public = field.public;
            info.main = main == Some(field.name.as_str());
            info
        })
        .collect();
    let (status, ends_in, actions) = if item.lendable {
        let mut action = ActionInfo::default();
        match &item.lent {
            Some(lent) => {
                action.name = CHECK_IN.to_owned();
                action.title = Some("Check in".to_owned());
                (
                    Some(CHECKED_OUT.to_owned()),
                    Some(seconds_until(lent.until)),
                    vec![action],
                )
            }
            None => {
                action.name = CHECK_OUT.to_owned();
                action.title = Some("Check out".to_owned());
                (None, None, vec![action])
            }
        }
    } else {
        (None, None, Vec::new())
    };
    ItemInfo::new(id, item.kind.as_str())
        .with_title(item.title.clone())
        .with_fields(fields, item.hosts.clone())
        .with_revision(item.revision.to_string())
        .with_status(status, ends_in, actions)
}

/// Whole seconds from now to `end`, rounded up.
fn seconds_until(end: Instant) -> u64 {
    let left = end.saturating_duration_since(Instant::now());
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}

/// A lease no other is like: random, so a lease cannot be guessed from the one before.
fn new_lease(made: u64) -> String {
    use core::hash::BuildHasher;
    let (a, b) = (RandomState::new(), RandomState::new());
    format!("lease-{:016x}{:016x}", a.hash_one(made), b.hash_one(made))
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
