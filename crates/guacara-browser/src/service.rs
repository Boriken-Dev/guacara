//! The app's end of the link: it proves each browser's key, keeps which ones the person paired, and decides every
//! request on its own. A link that is up is no permission.

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use alloc::{format, vec};
use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use cabuya::auth::{Identity, Method, Proof, Sealed, Session, Trust, prove};
use cabuya::link::{Host as LinkHost, Options, Services, serve_with_terminal};
use cabuya::mux::{LinkStream, Side, StreamLife};
use cabuya::peers::{NoEvents, PeerRecord, PeerStore};
use coqui_transport::Channel;
use guacara_api::question::{MAX_LISTED, MAX_TEXT, first_few, plain};
use guacara_api::{ItemInfo, Looked, Read, Reference, Writing};
use guatiao::{FromWalk, Walk, value::wire};
use zeroize::Zeroizing;

use crate::asking::{Asking, Subject, Verdict};
use crate::login;
use crate::message::{
    Answer, Filled, LOGINS, Login, MAX_LOGINS, MAX_MESSAGE, Match, Outcome, PAIR, Pairing, Refusal,
    Request, Want,
};
use crate::site::{Fit, Site, judge};

/// How long a connection may take to prove its key.
const PROOF_WAIT: Duration = Duration::from_secs(2);
/// How long a stream may take to say what it asks.
const REQUEST_WAIT: Duration = Duration::from_secs(5);
/// How long an answer may wait for the other side to have read it.
const ANSWER_WAIT: Duration = Duration::from_secs(5);
/// How often a link is held against the switch and the list of paired browsers.
const RECHECK: Duration = Duration::from_millis(250);
/// How long the person has to compare a pairing's code.
const PAIR_WAIT: Duration = Duration::from_secs(180);
/// How long the person has to say yes to a login the rule does not give by itself.
const FILL_WAIT: Duration = Duration::from_secs(90);

/// The most characters of a browser's name.
const MAX_NAME: usize = 60;
/// The most characters of a page's origin: a scheme, the longest host name and a port.
const MAX_SITE: usize = 270;

/// The claims kept with a paired browser.
pub(crate) const NAME: &str = "name";
pub(crate) const PAIRED_AT: &str = "paired_at";

/// How many vaults answer now, and how many are locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Standing {
    /// Vaults that are open.
    pub open: u32,
    /// Vaults that are locked.
    pub locked: u32,
}

/// The vaults behind the service, as the app holds them. No call here may ask a person or unlock anything: a vault
/// that is locked answers locked.
pub trait Vaults: Send + Sync {
    /// How many vaults are open, and how many locked.
    fn standing(&self) -> Standing;

    /// Every item of every open vault, each with the vault's name. Never a value.
    fn items(&self) -> Vec<(String, ItemInfo)>;

    /// One item.
    fn look(&self, vault: &str, item: &str) -> Looked;

    /// Some of one item's fields.
    fn read(&self, vault: &str, item: &str, fields: Vec<String>) -> Read;

    /// The names of open, writable vaults.
    fn writable(&self) -> Vec<String> {
        Vec::new()
    }

    /// Writes to an open, writable vault, checking both again before writing.
    fn write(&self, _vault: &str, _writing: Writing) -> guacara_api::Outcome {
        guacara_api::Outcome::Refused
    }
}

/// A browser the person paired.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Paired {
    /// Its key's id.
    pub peer: String,
    /// What it called itself.
    pub name: String,
    /// When, in seconds since the Unix epoch.
    pub paired_at: Option<u64>,
}

impl From<&PeerRecord> for Paired {
    fn from(record: &PeerRecord) -> Self {
        Self {
            peer: record.peer.clone(),
            name: record.claims.get(NAME).cloned().unwrap_or_default(),
            paired_at: record.claims.get(PAIRED_AT).and_then(|at| at.parse().ok()),
        }
    }
}

/// What the streams of every link share.
struct Shared {
    vaults: Arc<dyn Vaults>,
    peers: Arc<dyn PeerStore>,
    asking: Asking,
    last_vault: Mutex<Option<String>>,
    stopped: AtomicBool,
    app: String,
}

/// The service: one for as long as the link is on.
#[derive(Clone)]
pub struct Service {
    shared: Arc<Shared>,
    identity: Identity,
}

impl fmt::Debug for Service {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Service")
            .field("app", &self.shared.app)
            .field("stopped", &self.is_stopped())
            .finish_non_exhaustive()
    }
}

/// The store as the link reads it: a paired browser may ask, and any that proved its key may ask to be paired.
struct Grants<'a>(&'a dyn PeerStore);

impl PeerStore for Grants<'_> {
    fn get(&self, peer: &str) -> Result<Option<PeerRecord>, cabuya::Error> {
        let record = self.0.get(peer)?;
        Ok(Some(
            record
                .unwrap_or_else(|| PeerRecord::new(peer))
                .granting(PAIR),
        ))
    }

    fn put(&self, record: &PeerRecord) -> Result<(), cabuya::Error> {
        self.0.put(record)
    }

    fn remove(&self, peer: &str) -> Result<(), cabuya::Error> {
        self.0.remove(peer)
    }
}

impl Service {
    /// A service over `vaults` that keeps the paired browsers in `peers` and proves itself as `identity`, a Noise key.
    #[must_use]
    pub fn new(vaults: Arc<dyn Vaults>, peers: Arc<dyn PeerStore>, identity: Identity) -> Self {
        let app = identity.peer_id().to_string();
        Self {
            shared: Arc::new(Shared {
                vaults,
                peers,
                asking: Asking::default(),
                last_vault: Mutex::default(),
                stopped: AtomicBool::new(false),
                app,
            }),
            identity,
        }
    }

    /// The question that waits for the person, and the way to answer it.
    #[must_use]
    pub fn asking(&self) -> &Asking {
        &self.shared.asking
    }

    /// Ends every link and withdraws the question that waits. Nothing is served afterwards.
    pub fn stop(&self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        self.shared.asking.close();
    }

    /// Whether it was stopped.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.shared.stopped.load(Ordering::SeqCst)
    }

    /// Serves one connection until it ends. `channel` has proved nothing yet.
    ///
    /// # Errors
    ///
    /// When the other side does not prove a key in time.
    pub fn serve<C: Channel>(&self, channel: &C) -> Result<(), cabuya::Error> {
        // Any key is let in to ask to be paired: what a key may do is decided at each request.
        let proof = Proof::builder(self.identity.clone())
            .initiators(Trust::asked(|_, _, _| true))
            .build()?;
        let record = Method::Noise.record_length(MAX_MESSAGE);
        let proven = prove(&proof, channel, PROOF_WAIT, record)?;
        let peer = proven.peer.to_string();
        let code = code(&proven.session)?;

        let answering = Arc::clone(&self.shared);
        let pairing = Arc::clone(&self.shared);
        let services = Services::default()
            .with(
                LOGINS,
                Box::new(move |stream, accepted| {
                    answering.logins_stream(stream, &accepted.peer);
                }),
            )
            .with(
                PAIR,
                Box::new(move |stream, accepted| {
                    pairing.pair_stream(stream, &accepted.peer, &code);
                }),
            );
        let mut options = Options::default();
        options.limits.max_message = MAX_MESSAGE;
        options.limits.max_streams = 8;
        options.limits.max_per_protocol = 8;
        options.recheck = RECHECK;
        let shared = &self.shared;
        let sealed = Sealed::new(channel, proven.session)
            .with_check(|| !shared.stopped.load(Ordering::SeqCst))
            .with_check_every(RECHECK);
        let grants = Grants(&*self.shared.peers);
        let host = LinkHost {
            store: &grants,
            services: &services,
            events: &NoEvents,
        };
        serve_with_terminal(
            &sealed,
            Side::Answered,
            options,
            None,
            &peer,
            &host,
            |_| {},
            || {},
        );
        sealed.close();
        Ok(())
    }
}

/// The six digits both sides show while they pair: bytes only the two ends of this very session can derive.
pub(crate) fn code(session: &Session) -> Result<String, cabuya::Error> {
    let mut bytes = [0_u8; 8];
    session.export("guacara pairing code", &mut bytes)?;
    let digits = u64::from_be_bytes(bytes) % 1_000_000;
    Ok(format!("{:03} {:03}", digits / 1000, digits % 1000))
}

/// Reads one message of a stream, in memory that is wiped.
pub(crate) fn receive<T: FromWalk>(stream: &dyn LinkStream, wait: Duration) -> Option<T> {
    let bytes = Zeroizing::new(stream.receive(Some(wait)).ok()??);
    wire::decode_as(&bytes).ok()
}

/// Sends one message on a stream, and no other. Its bytes are wiped here; the link's own buffers are not.
pub(crate) fn send(stream: &dyn LinkStream, message: &impl Walk) -> bool {
    // Room for any answer but a long listing, which holds no secret: growing would leave a copy behind unwiped.
    let mut bytes = Zeroizing::new(Vec::with_capacity(16 * 1024));
    wire::encode_of(message, &mut bytes).is_ok()
        && stream.send(&bytes).is_ok()
        && stream.finish().is_ok()
}

impl Shared {
    /// The browser, when it is paired at this moment, or the answer for one that is not. A store that cannot be read
    /// pairs nobody.
    fn paired(&self, peer: &str) -> Result<Paired, Refusal> {
        if self.stopped.load(Ordering::SeqCst) {
            return Err(Refusal::new(Outcome::NotRunning, "the link was turned off"));
        }
        let record = self.peers.get(peer).ok().flatten();
        record
            .filter(|record| record.grants.contains(LOGINS))
            .map(|record| Paired::from(&record))
            .ok_or_else(|| {
                Refusal::new(Outcome::Unpaired, "this browser is not paired with Guácara")
            })
    }

    fn logins_stream(&self, stream: &dyn LinkStream, peer: &str) {
        let answer = match receive::<Request>(stream, REQUEST_WAIT) {
            Some(request) => {
                let answer = self.answer(peer, &request, &|| stream.life() == StreamLife::Gone);
                if matches!(request, Request::Save { .. }) {
                    tracing::info!(
                        target: "guacara::served",
                        peer,
                        request = "save",
                        outcome = ?answer.outcome,
                        why = answer.why.as_deref().unwrap_or_default(),
                        "a browser's request"
                    );
                }
                answer
            }
            None => Answer::not(Outcome::Failed, "not a request this app knows"),
        };
        if send(stream, &answer) {
            let _ = stream.receive(Some(ANSWER_WAIT));
        }
    }

    fn pair_stream(&self, stream: &dyn LinkStream, peer: &str, code: &str) {
        let answer = match receive::<Pairing>(stream, REQUEST_WAIT) {
            Some(pairing) => self.pair(peer, &pairing, code, &|| stream.life() == StreamLife::Gone),
            None => Answer::not(Outcome::Failed, "not a request this app knows"),
        };
        if send(stream, &answer) {
            let _ = stream.receive(Some(ANSWER_WAIT));
        }
    }

    fn pair(&self, peer: &str, pairing: &Pairing, code: &str, gone: &dyn Fn() -> bool) -> Answer {
        let mut name = plain(&pairing.name, MAX_NAME);
        if name.is_empty() {
            "A browser".clone_into(&mut name);
        }
        let subject = Subject::Pair {
            browser: name.clone(),
            code: code.to_owned(),
        };
        if let Err(refusal) = self.ask(subject, PAIR_WAIT, gone) {
            return refusal.into();
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let record = PeerRecord::new(peer)
            .granting(LOGINS)
            .claiming(NAME, &name)
            .claiming(PAIRED_AT, &now.to_string());
        if self.peers.put(&record).is_err() {
            return Answer::not(Outcome::Failed, "the pairing could not be kept");
        }
        let mut answer = Answer::done();
        answer.app = Some(self.app.clone());
        answer
    }

    fn ask(
        &self,
        subject: Subject,
        wait: Duration,
        gone: &dyn Fn() -> bool,
    ) -> Result<Verdict, Refusal> {
        match self.asking.ask(subject, wait, gone) {
            accepted @ (Verdict::Yes | Verdict::Save(_)) => Ok(accepted),
            Verdict::No => Err(Refusal::new(Outcome::Refused, "refused in Guácara")),
            Verdict::TimedOut => Err(Refusal::new(
                Outcome::TimedOut,
                "nobody answered in Guácara in time",
            )),
            Verdict::Busy => Err(Refusal::new(
                Outcome::Busy,
                "Guácara is asking about something else: answer that first",
            )),
            Verdict::Gone => Err(Refusal::new(Outcome::Failed, "the link has ended")),
        }
    }

    /// Answers one request of the browser `peer`.
    fn answer(&self, peer: &str, request: &Request, gone: &dyn Fn() -> bool) -> Answer {
        let paired = match self.paired(peer) {
            Ok(paired) => paired,
            Err(refusal) => return refusal.into(),
        };
        match request {
            Request::Status {} => {
                let standing = self.vaults.standing();
                let mut answer = if standing.open == 0 {
                    locked()
                } else {
                    Answer::done()
                };
                answer.locked_vaults = standing.locked;
                answer
            }
            Request::Show {} => {
                self.asking.show();
                Answer::done()
            }
            Request::Logins { url } => self.logins(url),
            Request::Fill { url, item, want } => self.fill(&paired, url, item, want, gone),
            Request::Save {
                url,
                username,
                password,
            } => self
                .save(&paired, url, username.as_deref(), password, FILL_WAIT, gone)
                .map_or_else(Answer::from, |()| Answer::done()),
        }
    }

    fn logins(&self, url: &str) -> Answer {
        let Some(site) = Site::parse(url) else {
            return not_a_page();
        };
        let standing = self.vaults.standing();
        if standing.open == 0 {
            let mut answer = locked();
            answer.locked_vaults = standing.locked;
            return answer;
        }
        let mut found: Vec<(Login, ItemInfo)> = self
            .vaults
            .items()
            .into_iter()
            .filter(|(_, item)| item.kind == login::KIND)
            .filter_map(|(vault, item)| Some((describe(&site, vault, &item)?, item)))
            .collect();
        found.sort_by(|(a, _), (b, _)| {
            (a.matched == Match::OtherHost, a.title.to_lowercase())
                .cmp(&(b.matched == Match::OtherHost, b.title.to_lowercase()))
        });
        found.truncate(MAX_LOGINS);
        let mut answer = Answer::done();
        answer.locked_vaults = standing.locked;
        answer.logins = found
            .into_iter()
            .map(|(mut login, item)| {
                login.username = self
                    .public_username(&login.vault, &item)
                    .map(|username| plain(&username, MAX_TEXT));
                login
            })
            .collect();
        answer
    }

    /// The user name, when the item keeps it as public.
    fn public_username(&self, vault: &str, item: &ItemInfo) -> Option<String> {
        if let Some(username) = &item.username {
            return Some(username.clone());
        }
        let field = login::username(item).filter(|field| field.public)?;
        let read = self.vaults.read(vault, &item.id, vec![field.name.clone()]);
        let value = read.fields.into_iter().find(|f| f.name == field.name)?;
        // The read says public too, or it is not shown.
        (read.outcome.is_done() && value.public && value.encoding.is_none())
            .then(|| value.value.expose().to_owned())
    }

    fn fill(
        &self,
        paired: &Paired,
        url: &str,
        item: &str,
        want: &[Want],
        gone: &dyn Fn() -> bool,
    ) -> Answer {
        let Some(site) = Site::parse(url) else {
            return not_a_page();
        };
        let Some((vault, id)) = item
            .parse::<Reference>()
            .ok()
            .filter(|reference| reference.field().is_none())
            .map(|r| (r.instance().to_owned(), r.item().to_owned()))
        else {
            return Answer::not(Outcome::Missing, "no such login");
        };
        let looked = self.vaults.look(&vault, &id);
        let Some(info) = looked.item.filter(|_| looked.outcome.is_done()) else {
            return ended(&looked.outcome);
        };
        if !info.has_id(&id) {
            tracing::warn!(
                vault,
                asked = id,
                stored = info.id,
                "not given: the id asked for does not match the stored one"
            );
            return Answer::not(Outcome::Missing, "no such login");
        }
        if info.kind != login::KIND {
            return Answer::not(Outcome::Refused, "that is not a login");
        }
        let judged = judge(&site, info.hosts.iter().map(String::as_str));
        if judged.asks() {
            let (saved_for, more_hosts) = first_few(&info.hosts, MAX_LISTED, MAX_TEXT);
            let subject = Subject::Fill {
                browser: plain(&paired.name, MAX_NAME),
                title: title(&info),
                vault: plain(&vault, MAX_TEXT),
                site: plain(&site.to_string(), MAX_SITE),
                saved_for,
                more_hosts,
                related: judged.fit.is_some(),
                exposed: judged.exposed,
            };
            if let Err(refusal) = self.ask(subject, FILL_WAIT, gone) {
                return refusal.into();
            }
            // The person may have taken a while, and may have removed this browser meanwhile.
            if let Err(refusal) = self.paired(&paired.peer) {
                return refusal.into();
            }
        }
        self.values(&vault, &info, want)
    }

    fn values(&self, vault: &str, info: &ItemInfo, want: &[Want]) -> Answer {
        let pick = |wanted: Want| {
            let field = match wanted {
                Want::Username => login::username(info),
                Want::Password => login::password(info),
                Want::Code => login::code(info),
            };
            field
                .filter(|_| want.contains(&wanted))
                .map(|field| field.name.clone())
        };
        let username = pick(Want::Username);
        let password = pick(Want::Password);
        let code = pick(Want::Code);
        let fields: Vec<String> = [&username, &password, &code]
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        if fields.is_empty() {
            return Answer::not(Outcome::Missing, "the login has nothing this page asks for");
        }
        let read = self.vaults.read(vault, &info.id, fields);
        if !read.outcome.is_done() {
            return ended(&read.outcome);
        }
        let mut filled = Filled::default();
        for field in read.fields {
            let name = Some(&field.name);
            if name == username.as_ref() {
                filled.username = Some(field.value);
            } else if name == password.as_ref() {
                filled.password = Some(field.value);
            } else if name == code.as_ref() {
                filled.code_ends_in = field
                    .expires_in
                    .map(|left| u32::try_from(left).unwrap_or(u32::MAX));
                filled.code = Some(field.value);
            }
        }
        let mut answer = Answer::done();
        answer.filled = Some(filled);
        answer
    }
}

fn title(item: &ItemInfo) -> String {
    plain(item.title.as_deref().unwrap_or(&item.id), MAX_TEXT)
}

/// The login as the browser is told of it, when it has anything to do with the page.
fn describe(site: &Site, vault: String, item: &ItemInfo) -> Option<Login> {
    let judged = judge(site, item.hosts.iter().map(String::as_str));
    let asks = judged.asks();
    let (matched, saved_for) = match judged.fit? {
        Fit::Here => (Match::Exact, None),
        Fit::Elsewhere(host) => (Match::OtherHost, Some(plain(&host, MAX_TEXT))),
    };
    Some(Login {
        item: Reference::new(&vault, &item.id).ok()?.to_string(),
        vault,
        title: title(item),
        username: None,
        matched,
        saved_for,
        asks,
        has_code: login::code(item).is_some(),
    })
}

fn locked() -> Answer {
    Answer::not(Outcome::Locked, "no vault is open in Guácara")
}

fn not_a_page() -> Answer {
    Answer::not(Outcome::Refused, "only web pages can be filled")
}

/// What a vault's refusal is to a browser. The provider's own words stay in the app.
fn ended(outcome: &guacara_api::Outcome) -> Answer {
    use guacara_api::Outcome as O;
    match outcome {
        O::Locked | O::Waiting => Answer::not(Outcome::Locked, "that vault is locked"),
        O::Missing | O::Ambiguous => Answer::not(Outcome::Missing, "no such login"),
        O::Refused => Answer::not(Outcome::Refused, "the vault refused"),
        _ => Answer::not(Outcome::Failed, "the vault could not answer"),
    }
}

#[path = "save.rs"]
mod save;
