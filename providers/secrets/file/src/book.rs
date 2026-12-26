//! What the file holds once it is open: the items, as one Guatiao value in its wire encoding, and the rules that act
//! on them, as plain Rust with no kind in sight.

use alloc::collections::BTreeMap;
use core::ops::Bound;

use guacara_api::error::{bad_value, internal};
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::value::wire;
use guacara_api::guatiao::{Alloc, FromValue, List, Map, Number, Secret, ToValue, TryAsRef, Value};
use guacara_api::{
    Field, FieldInfo, ItemInfo, Listed, Listing, Looked, Outcome, Place, Placed, Placing, Read,
    Reading, Removing, Writing, Written,
};
use zeroize::Zeroizing;

/// The most items one page holds when the caller names no limit.
const PAGE: usize = 100;
/// The most items one page holds.
const MOST: usize = 1000;

/// One field of an item as it is kept.
#[derive(ToValue, FromValue, Clone)]
#[map(crate = ::guacara_api::guatiao)]
pub(crate) struct StoredField {
    name: String,
    value: Secret<String>,
    kind: String,
    public: bool,
    encoding: Option<String>,
}

/// One item as it is kept, its id being its key in [`Book::items`].
#[derive(ToValue, FromValue, Clone)]
#[map(crate = ::guacara_api::guatiao)]
pub(crate) struct Item {
    title: Option<String>,
    kind: String,
    hosts: Vec<String>,
    fields: Vec<StoredField>,
    revision: u64,
    /// Where it sits; a file written before items had places holds none, which is the top.
    #[map(default)]
    places: Vec<Place>,
}

/// Everything the file holds.
#[derive(ToValue, FromValue, Clone, Default)]
#[map(default, crate = ::guacara_api::guatiao)]
pub(crate) struct Book {
    /// The last revision handed out: one counter for the whole file, so a removed item that is written again never
    /// repeats a revision, and a revision says nothing of the value.
    revisions: u64,
    /// How many ids were made, so no two are alike.
    made: u64,
    /// The items by id.
    items: BTreeMap<String, Item>,
}

/// What a change to the book answers, and whether the book changed.
pub(crate) struct Changed<T> {
    pub answer: T,
    pub changed: bool,
}

impl Book {
    /// The book `bytes` hold: an empty payload is an empty book.
    ///
    /// # Errors
    ///
    /// A fault when the bytes are not a book.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, ProviderError> {
        if bytes.is_empty() {
            return Ok(Self::default());
        }
        let value = wire::decode_in(Alloc::wiping(), bytes)
            .map_err(|_| internal("the file holds no items this provider reads"))?;
        Self::from_value(&value)
            .map_err(|_| internal("the file holds no items this provider reads"))
    }

    /// The book in Guatiao's wire encoding, built in wiped memory into a buffer sized once, so no earlier block of it
    /// is left behind.
    ///
    /// # Errors
    ///
    /// A fault when it cannot be encoded.
    pub(crate) fn encode(&self) -> Result<Zeroizing<Vec<u8>>, ProviderError> {
        let value = self
            .to_value_in(Alloc::wiping())
            .map_err(|_| internal("the items could not be encoded"))?;
        let mut bytes = Zeroizing::new(Vec::with_capacity(most_bytes(&value)));
        wire::encode(&value, &mut bytes).map_err(|_| internal("the items could not be encoded"))?;
        Ok(bytes)
    }

    /// What `request` asks for, or why it cannot be had.
    pub(crate) fn read(&self, request: &Reading) -> Read {
        let Some(item) = self.items.get(&request.item) else {
            return Read::not(Outcome::Missing, "no such item");
        };
        if request.lease.is_some() {
            return Read::not(Outcome::Refused, "this provider lends nothing");
        }
        let revision = item.revision.to_string();
        if request.unless_revision.as_deref() == Some(revision.as_str()) {
            return Read::unchanged(revision.as_str()).with_revision(revision, None, None);
        }
        let mut fields = Vec::new();
        if request.fields.is_empty() {
            if let Some(main) = main_field(item) {
                fields.push(field_of(main));
            }
        } else {
            for name in &request.fields {
                if let Some(stored) = item.fields.iter().find(|stored| &stored.name == name) {
                    fields.push(field_of(stored));
                }
            }
        }
        Read::of(fields).with_revision(revision, None, None)
    }

    /// A page of what it holds.
    pub(crate) fn list(&self, request: &Listing) -> Listed {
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
            let info = info(id, item);
            if !request.admits(&info) {
                continue;
            }
            if items.len() == limit {
                next = items.last().map(|last| last.id.clone());
                break;
            }
            items.push(info);
        }
        Listed::of(items, next)
    }

    /// The folders its items sit in, beneath the one asked, each writable.
    pub(crate) fn places(&self, request: &Placing) -> Placed {
        let items = self.items.values().map(|item| item.places.as_slice());
        Placed::gathered(request, items, [], true)
    }

    /// One item as it stands.
    pub(crate) fn look(&self, id: &str) -> Looked {
        match self.items.get(id) {
            Some(item) => Looked::of(info(id, item)),
            None => Looked::not(Outcome::Missing, "no such item"),
        }
    }

    /// Keeps what `request` names.
    ///
    /// # Errors
    ///
    /// A bad value for an empty item id, a field with no name, or options, which it does not take.
    pub(crate) fn write(&mut self, request: &Writing) -> Result<Changed<Written>, ProviderError> {
        if request.item.as_deref() == Some("") {
            return Err(bad_value("an item needs an id"));
        }
        if request.fields.iter().any(|field| field.name.is_empty()) {
            return Err(bad_value("a field needs a name"));
        }
        if request.options.is_some() {
            return Err(bad_value("this provider takes no options"));
        }
        let id = match &request.item {
            Some(id) => id.clone(),
            None => self.fresh_id(),
        };
        let current = self.items.get(&id).map(|item| item.revision.to_string());
        if request.create_only && current.is_some() {
            return Ok(unchanged(Written::not(
                Outcome::Conflict,
                "the item is already there",
                current,
            )));
        }
        if let Some(expect) = &request.expect
            && current.as_deref() != Some(expect.as_str())
        {
            return Ok(unchanged(Written::not(
                Outcome::Conflict,
                "the item is not at the revision named",
                current,
            )));
        }
        self.revisions += 1;
        let revision = self.revisions;
        let item = self.items.entry(id.clone()).or_insert_with(|| Item {
            title: None,
            kind: "login".to_owned(),
            hosts: Vec::new(),
            fields: Vec::new(),
            revision,
            places: Vec::new(),
        });
        item.revision = revision;
        if request.title.is_some() {
            item.title.clone_from(&request.title);
        }
        if let Some(kind) = &request.kind {
            item.kind.clone_from(kind);
        }
        if let Some(hosts) = &request.hosts {
            item.hosts.clone_from(hosts);
        }
        if let Some(places) = &request.places {
            item.places = Place::tidy(places.clone());
        }
        item.fields
            .retain(|field| !request.drop.contains(&field.name));
        for field in &request.fields {
            let stored = StoredField {
                name: field.name.clone(),
                value: field.value.clone(),
                kind: field
                    .kind
                    .clone()
                    .unwrap_or_else(|| field_kind(&field.name)),
                public: field.public,
                encoding: field.encoding.clone(),
            };
            match item.fields.iter_mut().find(|kept| kept.name == field.name) {
                Some(kept) => *kept = stored,
                None => item.fields.push(stored),
            }
        }
        Ok(Changed {
            answer: Written::done(Some(id), Some(revision.to_string())),
            changed: true,
        })
    }

    /// Removes the item `request` names.
    pub(crate) fn remove(&mut self, request: &Removing) -> Changed<Written> {
        let Some(item) = self.items.get(&request.item) else {
            return unchanged(Written::not(Outcome::Missing, "no such item", None));
        };
        if let Some(expect) = &request.expect
            && item.revision.to_string() != *expect
        {
            return unchanged(Written::not(
                Outcome::Conflict,
                "the item is not at the revision named",
                Some(item.revision.to_string()),
            ));
        }
        self.items.remove(&request.item);
        Changed {
            answer: Written::done(Some(request.item.clone()), None),
            changed: true,
        }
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
}

fn unchanged<T>(answer: T) -> Changed<T> {
    Changed {
        answer,
        changed: false,
    }
}

/// At least as many bytes as the wire encoding of `value` takes: per node a tag and the longest length, and its text
/// or bytes; per map entry the longest length and the key.
fn most_bytes(value: &Value) -> usize {
    const LENGTH: usize = 10;
    let mut most = 0usize;
    let mut stack = vec![value];
    while let Some(node) = stack.pop() {
        most += 1 + LENGTH;
        if let Some(map) = TryAsRef::<Map>::try_as_ref(node) {
            for entry in map.entries() {
                most += LENGTH + entry.key().len();
                stack.push(entry.value());
            }
        } else if let Some(list) = TryAsRef::<List>::try_as_ref(node) {
            stack.extend(list.iter());
        } else if let Some(text) = TryAsRef::<str>::try_as_ref(node) {
            most += text.len();
        } else if let Some(number) = TryAsRef::<Number>::try_as_ref(node) {
            most += number.len();
        } else if let Some(bytes) = TryAsRef::<[u8]>::try_as_ref(node) {
            most += bytes.len();
        }
    }
    most
}

fn field_kind(name: &str) -> String {
    match name {
        "password" => "password",
        "url" => "url",
        "totp" => "totp",
        "totp_seed" => "totp_seed",
        "private_key" => "key",
        _ => "text",
    }
    .to_owned()
}

/// The field a read that names none reads: the password, else the first secret field that is no seed or key.
fn main_field(item: &Item) -> Option<&StoredField> {
    item.fields
        .iter()
        .find(|field| field.name == "password" && may_be_main(field))
        .or_else(|| {
            item.fields
                .iter()
                .find(|field| !field.public && may_be_main(field))
        })
}

/// Whether a read that names no field may answer `field`: never a seed or a private key.
fn may_be_main(field: &StoredField) -> bool {
    field.kind != "totp_seed" && field.kind != "key"
}

fn field_of(stored: &StoredField) -> Field {
    let mut field = Field::new(stored.name.as_str(), stored.value.expose().as_str());
    field.kind = Some(stored.kind.clone());
    field.public = stored.public;
    field.encoding.clone_from(&stored.encoding);
    field
}

fn holds(id: &str, item: &Item, query: &str) -> bool {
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
fn is_for(item: &Item, host: &str) -> bool {
    item.hosts
        .iter()
        .any(|name| name.eq_ignore_ascii_case(host))
}

fn info(id: &str, item: &Item) -> ItemInfo {
    let main = main_field(item).map(|field| field.name.as_str());
    let fields = item
        .fields
        .iter()
        .map(|field| {
            let mut info = FieldInfo::new(field.name.as_str(), field.kind.as_str());
            info.public = field.public;
            info.main = main == Some(field.name.as_str());
            info.encoding.clone_from(&field.encoding);
            info
        })
        .collect();
    ItemInfo::new(id, item.kind.as_str())
        .with_title(item.title.clone())
        .with_fields(fields, item.hosts.clone())
        .with_revision(item.revision.to_string())
        .with_places(item.places.clone())
}
