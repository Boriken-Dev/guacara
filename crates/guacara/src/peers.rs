//! What this machine lets paired machines use: the SSH agent and reads of secrets over a proven link.
//!
//! Pairing says who may connect and nothing else. What a peer may use is its [`PeerSettings`], looked up from the key
//! its link proved for every request, never from a name in a message; empty settings give nothing. Nothing is relayed:
//! an instance whose items are another machine's is not served, and neither is an item of kind `session`.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::Arc;

use guacara_api::guatiao::{Alloc, ToValue as _, Value};
use guacara_api::{Caller, ItemInfo, Listed, Listing, Looked, Looking, Outcome, Read, Reading};
use guacara_link::{Asking, PeerId, Protocol, Serving};

use crate::agents::names;
use crate::confirm::Confirmed;
use crate::settings::{PeerSettings, SshAgentSettings};
use crate::ssh_agent::{SERVED, SshAgent, failure};
use crate::{Error, Guacara};

/// The most seconds a value may be kept by the peer it was given to. One a person was asked about may not be kept.
pub const KEPT_FOR: u64 = 300;
/// The most items in one page of a listing.
const PAGE: u32 = 100;
/// The most pages of an instance walked to fill one page of what a peer may see.
const WALKED: usize = 32;

/// The most fields one read names, and the longest name of an item or a field: a peer writes them, and they are shown to
/// a person and recorded.
const FIELDS: usize = 32;
const NAME: usize = 1024;

/// The peers as the settings name them now.
type Now = Box<dyn Fn() -> BTreeMap<String, PeerSettings> + Send + Sync>;

/// Answers paired machines from a library's instances. It is what [`guacara_link::serve`] is given.
pub struct Peers {
    guacara: Arc<Guacara>,
    caller: Caller,
    now: Now,
}

impl core::fmt::Debug for Peers {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Peers").finish_non_exhaustive()
    }
}

/// How a request ends that is not answered with what it asked for.
struct Not {
    outcome: Outcome,
    why: String,
    needs_person: bool,
}

fn refused(why: &str) -> Not {
    Not {
        outcome: Outcome::Refused,
        why: why.to_owned(),
        needs_person: false,
    }
}

/// The one refusal for what is not granted, whether or not it is there.
fn not_granted() -> Not {
    refused("nothing of that name is granted to this machine")
}

fn stopped(instance: &str, error: &Error) -> Not {
    tracing::warn!(instance, "a peer's request failed: {error}");
    Not {
        outcome: Outcome::Unavailable,
        why: "it could not be answered".to_owned(),
        needs_person: false,
    }
}

/// `<instance>/<item>`, as a peer names an item.
fn parts(name: &str) -> Option<(&str, &str)> {
    name.split_once('/')
        .filter(|_| name.len() <= NAME)
        .filter(|(instance, item)| !instance.is_empty() && !item.is_empty())
}

/// An item as a peer sees it: named with its instance, and with no action, since none is served.
fn shown(instance: &str, mut item: ItemInfo) -> ItemInfo {
    item.id = format!("{instance}/{}", item.id);
    item.actions.clear();
    item
}

const SESSION: &str = "session";

/// A peer as it is asked about: its name here, its key and what it is granted now.
struct Asked<'a> {
    name: &'a str,
    id: &'a PeerId,
    settings: &'a PeerSettings,
}

impl Peers {
    /// Answers from `guacara`, asking its providers as `caller`: a person is asked only when it is attended. `now` says
    /// what the peers may use and is called for every request, so a grant taken away counts at once.
    #[must_use]
    pub fn new(
        guacara: Arc<Guacara>,
        caller: Caller,
        now: impl Fn() -> BTreeMap<String, PeerSettings> + Send + Sync + 'static,
    ) -> Self {
        Self {
            guacara,
            caller,
            now: Box::new(now),
        }
    }

    /// The one peer configured with this key. A key under two names is refused: which grants hold would be a guess.
    fn peer(&self, id: &PeerId) -> Option<(String, PeerSettings)> {
        let mut found = (self.now)()
            .into_iter()
            .filter(|(_, peer)| peer.id.parse::<PeerId>().is_ok_and(|named| named == *id));
        let peer = found.next()?;
        if found.next().is_some() {
            tracing::warn!(peer = %id, "refused: two peers are configured with this id");
            return None;
        }
        Some(peer)
    }

    /// Whether what a request was decided on still holds once it is answered: a person may have been asked meanwhile, for
    /// a yes or to unlock.
    fn stands(&self, id: &PeerId, name: &str, settings: &PeerSettings) -> bool {
        self.peer(id)
            .is_some_and(|(now, held)| now == name && held == *settings)
    }

    fn caller(&self, peer: &str) -> Caller {
        let mut caller = self.caller.clone();
        caller.on_behalf = Some(format!("the paired machine {peer}"));
        caller
    }

    /// The item a request names, once the peer may use it.
    fn item<'n>(&self, asked: &Asked<'_>, name: &'n str) -> Result<(&'n str, ItemInfo), Not> {
        let (instance, item) = parts(name).ok_or_else(not_granted)?;
        if !names(&asked.settings.secrets, instance, item) {
            return Err(not_granted());
        }
        let caller = self.caller(asked.name);
        if self.guacara.is_relay(instance, &caller) {
            return Err(refused("what it holds is another machine's"));
        }
        let mut looking = Looking::default();
        item.clone_into(&mut looking.item);
        looking.caller = caller;
        let looked = self
            .guacara
            .look(instance, looking)
            .map_err(|error| stopped(instance, &error))?;
        let Some(found) = looked.item.filter(|_| looked.outcome.is_done()) else {
            return Err(Not {
                outcome: match looked.outcome {
                    Outcome::Done => Outcome::Missing,
                    other => other,
                },
                why: looked.why.unwrap_or_default(),
                needs_person: looked.needs_person,
            });
        };
        // A provider may take a title for an id: what is granted is the item that was found.
        if !names(&asked.settings.secrets, instance, &found.id) {
            tracing::warn!(
                instance,
                item = found.id,
                "refused: the grant names this item by something else than its id"
            );
            return Err(not_granted());
        }
        if found.kind == SESSION {
            return Err(refused("a session is not given to another machine"));
        }
        Ok((instance, found))
    }

    fn look(&self, asked: &Asked<'_>, looking: &Looking) -> Looked {
        match self.item(asked, &looking.item) {
            Ok((instance, item)) => Looked::of(shown(instance, item)),
            Err(not) => {
                let mut looked = Looked::not(not.outcome, not.why);
                looked.needs_person = not.needs_person;
                looked
            }
        }
    }

    fn read(&self, asked: &Asked<'_>, reading: Reading) -> Read {
        match self.read_granted(asked, reading) {
            Ok(read) => read,
            Err(not) => {
                let mut read = Read::not(not.outcome, not.why);
                read.needs_person = not.needs_person;
                read
            }
        }
    }

    fn read_granted(&self, asked: &Asked<'_>, mut reading: Reading) -> Result<Read, Not> {
        if reading.lease.is_some() {
            return Err(refused("no lease is given to another machine"));
        }
        if reading.fields.len() > FIELDS || reading.fields.iter().any(|field| field.len() > NAME) {
            return Err(refused("too many fields, or a name too long"));
        }
        let named = core::mem::take(&mut reading.item);
        let (instance, item) = self.item(asked, &named)?;
        let caller = self.caller(asked.name);
        if asked.settings.confirm {
            let what = match reading.fields.as_slice() {
                [] => "the main field".to_owned(),
                fields => format!("{fields:?}"),
            };
            let title = item.title.as_deref().unwrap_or(&item.id);
            let answer = self.guacara.confirm(
                &caller,
                format!(
                    "Give {what} of {title:?} in {instance:?} to the paired machine {:?}?",
                    asked.name
                ),
                instance,
                &item.id,
                format!("asked over the network by {}", asked.id),
            );
            if answer != Confirmed::Yes {
                return Err(refused(answer.why()));
            }
        }
        reading.item = item.id;
        reading.caller = caller;
        let mut read = self
            .guacara
            .read(instance, reading)
            .map_err(|error| stopped(instance, &error))?;
        read.lease = None;
        if read.outcome.is_done() {
            let most = if asked.settings.confirm { 0 } else { KEPT_FOR };
            read.expires_in = Some(read.expires_in.map_or(most, |ends| ends.min(most)));
            read.ask_again_in = read.ask_again_in.map(|again| again.min(most));
        }
        Ok(read)
    }

    /// A page of what the peer may see. The cursor is the place of an instance among the granted ones and that
    /// instance's own.
    fn list(&self, asked: &Asked<'_>, mut listing: Listing) -> Listed {
        let secrets = &asked.settings.secrets;
        let instances: BTreeSet<&str> = secrets
            .iter()
            .map(|entry| {
                entry
                    .split_once('/')
                    .map_or(entry.as_str(), |(name, _)| name)
            })
            .filter(|name| !name.is_empty())
            .collect();
        let (mut at, mut after) = match listing.after.take() {
            None => (0, None),
            Some(cursor) => match cursor
                .split_once(':')
                .and_then(|(at, rest)| Some((at.parse::<usize>().ok()?, rest.to_owned())))
            {
                Some((at, rest)) => (at, Some(rest).filter(|rest| !rest.is_empty())),
                None => return Listed::not(Outcome::Refused, "that is no place in this listing"),
            },
        };
        listing.limit = Some(listing.limit.unwrap_or(PAGE).clamp(1, PAGE));
        listing.caller = self.caller(asked.name);
        let mut shut: Option<Not> = None;
        for _ in 0..WALKED {
            let Some(instance) = instances.iter().nth(at).copied() else {
                return match shut {
                    Some(not) => {
                        let mut listed = Listed::not(not.outcome, not.why);
                        listed.needs_person = not.needs_person;
                        listed
                    }
                    None => Listed::of(Vec::new(), None),
                };
            };
            listing.after = after.take();
            let page = if self.guacara.is_relay(instance, &listing.caller) {
                Err(refused("what it holds is another machine's"))
            } else {
                match self.guacara.list(instance, listing.clone()) {
                    Ok(listed) if listed.outcome.is_done() => Ok(listed),
                    Ok(listed) => Err(Not {
                        outcome: listed.outcome,
                        why: format!("{instance}: {}", listed.why.unwrap_or_default()),
                        needs_person: listed.needs_person,
                    }),
                    Err(error) => Err(stopped(instance, &error)),
                }
            };
            let mut items = Vec::new();
            match page {
                Ok(listed) => {
                    items.extend(
                        listed
                            .items
                            .into_iter()
                            .filter(|item| {
                                item.kind != SESSION && names(secrets, instance, &item.id)
                            })
                            .map(|item| shown(instance, item)),
                    );
                    after = listed.next;
                }
                Err(not) => shut = Some(not),
            }
            if after.is_none() {
                at += 1;
            }
            if !items.is_empty() {
                let next = (at < instances.len())
                    .then(|| format!("{at}:{}", after.as_deref().unwrap_or_default()));
                return Listed::of(items, next);
            }
        }
        Listed::of(
            Vec::new(),
            Some(format!("{at}:{}", after.unwrap_or_default())),
        )
    }
}

fn record(asked: &Asked<'_>, request: &str, item: &str, outcome: &Outcome, why: Option<&str>) {
    tracing::info!(
        target: SERVED,
        peer = asked.name,
        request,
        item = item.get(..NAME.min(item.len())).unwrap_or("a long name"),
        ?outcome,
        why = why.unwrap_or_default(),
        "a peer's request"
    );
}

impl Serving for Peers {
    fn admits(&self, peer: &PeerId) -> bool {
        self.peer(peer).is_some()
    }

    fn grants(&self, peer: &PeerId, protocol: Protocol) -> bool {
        self.peer(peer).is_some_and(|(_, peer)| match protocol {
            Protocol::SshAgent => !peer.keys.is_empty(),
            Protocol::Secrets => !peer.secrets.is_empty(),
            _ => false,
        })
    }

    fn ssh_agent(&self, peer: &PeerId, request: &[u8]) -> Vec<u8> {
        let Some((name, settings)) = self.peer(peer) else {
            return failure();
        };
        let offered = SshAgentSettings {
            confirm: if settings.confirm {
                settings.keys.clone()
            } else {
                Vec::new()
            },
            keys: settings.keys.clone(),
            ..SshAgentSettings::default()
        };
        let answer = SshAgent::new(&self.guacara, offered, self.caller(&name))
            .without_relaying()
            .answer(&format!("the paired machine {name:?}, {peer}"), request);
        if self.stands(peer, &name, &settings) {
            answer
        } else {
            tracing::info!(target: SERVED, peer = name, outcome = "refused", "its grant changed meanwhile");
            failure()
        }
    }

    fn secrets(&self, peer: &PeerId, asking: Asking) -> Option<Value> {
        let (name, settings) = self.peer(peer)?;
        let asked = Asked {
            name: &name,
            id: peer,
            settings: &settings,
        };
        let answer = match (asking.list, asking.look, asking.read) {
            (Some(listing), None, None) => {
                let listed = self.list(&asked, listing);
                record(&asked, "list", "", &listed.outcome, listed.why.as_deref());
                listed.to_value_in(Alloc::wiping())
            }
            (None, Some(looking), None) => {
                let looked = self.look(&asked, &looking);
                let why = looked.why.as_deref();
                record(&asked, "look", &looking.item, &looked.outcome, why);
                looked.to_value_in(Alloc::wiping())
            }
            (None, None, Some(reading)) => {
                let item = reading.item.clone();
                let mut read = self.read(&asked, reading);
                if !self.stands(peer, &name, &settings) {
                    read = Read::not(Outcome::Refused, "what is granted changed meanwhile");
                }
                record(&asked, "read", &item, &read.outcome, read.why.as_deref());
                read.to_value_in(Alloc::wiping())
            }
            _ => {
                record(&asked, "unknown", "", &Outcome::Refused, None);
                Looked::not(
                    Outcome::Refused,
                    "that is not something this machine answers",
                )
                .to_value_in(Alloc::wiping())
            }
        };
        answer.ok()
    }
}
