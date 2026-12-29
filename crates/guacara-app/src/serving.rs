//! What the app lets others use while it runs: the SSH agent and the open vaults for this computer's programs, and paired
//! machines, each on threads of its own, over the same library the window uses.
//!
//! Nothing served opens a vault: what a locked one holds is not there. A request that needs the person waits in
//! [`Requests`], on the thread that serves it, holding no lock of the library.

use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard};
use std::thread::JoinHandle;
use std::time::Instant;

use batey::rests::{RestLimits, Rests};
use guacara::peers::{Memory, Peers, fields_in_question, reads_private_key, sites_in_question};
use guacara::ssh_agent::{self, SshAgent};
use guacara::{
    Access, Ask, Asked, Asker, Guacara, InstanceSettings, PeerSettings, ProgramSettings,
    ServeSettings, Settings,
};
use guacara_api::{Caller, ItemInfo, Looking, Outcome};
use guacara_link::{
    Asking, Identity, PeerId, Protocol, Serving as Answers, door, pair_answer, pair_join,
};
use guatiao::{Map, Secret, TryAsRef, Value};

use crate::model::{Pairing, PairingStep, Request, Served, Sharing, Wants};
use crate::provider::Opened;
use crate::requests::{Requests, Verdict, WAIT};

/// Who the library is asked for when a program of this computer uses an SSH key.
pub const KEYS_CALLER: &str = "guacara-app-ssh-agent";
/// Who the library is asked for when a paired machine uses something.
pub const MACHINES_CALLER: &str = "guacara-app-machines";
/// Who the library is asked for when another program of this computer uses something.
pub const PROGRAMS_CALLER: &str = "guacara-app-programs";

/// How long turning something off waits for what it was serving.
const STOPPED_WITHIN: Duration = Duration::from_secs(2);

type Library = Arc<RwLock<Opened>>;

/// Attended, so that a use can be confirmed; what is served through [`handle`] opens nothing all the same.
fn caller(name: &str) -> Caller {
    let mut caller = Caller::new(name);
    caller.attended = true;
    caller
}

fn opened(library: &Library) -> RwLockReadGuard<'_, Opened> {
    library.read().unwrap_or_else(PoisonError::into_inner)
}

/// A handle that opens no vault, and the settings as they are now.
fn handle(library: &Library) -> (Guacara, Settings) {
    let opened = opened(library);
    (
        opened.guacara.clone().without_unlocking(),
        opened.settings.clone(),
    )
}

/// The parts of a request that are known before the library asks.
#[derive(Clone)]
struct Asks {
    wants: Wants,
    machine: Option<(String, PeerId)>,
    program: Option<String>,
    program_id: Option<PeerId>,
    program_path: Option<String>,
    fields: Vec<String>,
    /// The fields a change removes.
    dropped: Vec<String>,
    /// The kind an addition or a change gives.
    kind: Option<String>,
    /// The title an addition or a change gives.
    title: Option<String>,
    /// The sites an addition or a change gives.
    sites: Option<Vec<String>>,
}

impl Asks {
    /// What asks for `wants` and names nothing.
    fn plain(wants: Wants) -> Self {
        Self {
            wants,
            machine: None,
            program: None,
            program_id: None,
            program_path: None,
            fields: Vec::new(),
            dropped: Vec::new(),
            kind: None,
            title: None,
            sites: None,
        }
    }

    fn of(asking: &Asking) -> Self {
        if let Some(writing) = &asking.write {
            return Self {
                fields: writing.fields.iter().map(|f| f.name.clone()).collect(),
                dropped: writing.drop.clone(),
                kind: writing.kind.clone(),
                title: writing.title.clone(),
                sites: writing.hosts.clone(),
                ..Self::plain(Wants::Change)
            };
        }
        if asking.remove.is_some() {
            return Self::plain(Wants::Remove);
        }
        let read = asking.read.as_ref();
        Self {
            fields: read.map_or_else(Vec::new, |reading| reading.fields.clone()),
            ..Self::plain(Wants::Read)
        }
    }
}

/// Puts one served request to the person, when the library asks for their yes.
struct Person {
    requests: Arc<Requests>,
    library: Library,
    /// To look the item up: it has no asker, so looking asks nobody.
    looks: Guacara,
    caller: Caller,
    asks: Asks,
    /// The vaults the request was made over.
    vaults: alloc::collections::BTreeMap<String, InstanceSettings>,
    /// Whether what allowed the request still does.
    allowed: Box<dyn Fn(&Settings) -> bool + Send + Sync>,
    stop: Arc<AtomicBool>,
}

fn is_yes_or_no(wants: &Value) -> bool {
    TryAsRef::<Map>::try_as_ref(wants)
        .and_then(|schema| schema.get("type"))
        .and_then(TryAsRef::<str>::try_as_ref)
        == Some("boolean")
}

impl Asker for Person {
    fn ask(&self, ask: Ask) -> Asked {
        // Only ever a yes or no: a password is typed in the window, never for a request.
        let Some(id) = ask.item.filter(|_| is_yes_or_no(&ask.wants)) else {
            return Asked::Nobody;
        };
        let mut looking = Looking::default();
        looking.item.clone_from(&id);
        looking.caller = self.caller.clone();
        let looked = match id.as_str() {
            "" => None,
            _ => self.looks.look(&ask.instance, looking).ok(),
        };
        let new = id.is_empty()
            || looked
                .as_ref()
                .is_some_and(|looked| looked.outcome == Outcome::Missing);
        let item = looked.and_then(|looked| looked.item);
        let unknown = ItemInfo::default();
        let private_key = self.asks.wants == Wants::Read
            && reads_private_key(item.as_ref().unwrap_or(&unknown), &self.asks.fields);
        let wants = match self.asks.wants {
            Wants::Change if new => Wants::Add,
            wants => wants,
        };
        let held = item.as_ref().and_then(|item| item.title.clone());
        let given = self.asks.title.clone();
        let (title, renamed) = match wants {
            Wants::Add => (given, None),
            _ => {
                let renamed = given.filter(|given| held.as_ref() != Some(given));
                (held, renamed)
            }
        };
        let fields =
            |names: &[String]| fields_in_question(item.as_ref().unwrap_or(&unknown), names);
        let dropped = fields(&self.asks.dropped);
        let fields = fields(&self.asks.fields);
        let becomes = self.asks.kind.clone();
        let becomes = becomes.filter(|kind| item.as_ref().is_none_or(|item| item.kind != *kind));
        let request = Request {
            id: 0,
            wants,
            machine: self.asks.machine.as_ref().map(|(name, _)| name.clone()),
            machine_id: self.asks.machine.as_ref().map(|(_, id)| id.to_string()),
            program: self.asks.program.clone(),
            program_id: self.asks.program_id.map(|id| id.to_string()),
            program_path: self.asks.program_path.clone(),
            private_key,
            title,
            renamed,
            sites: self
                .asks
                .sites
                .as_ref()
                .map(|sites| sites_in_question(item.as_ref(), sites).0),
            becomes,
            kind: item.map(|item| item.kind),
            fields,
            dropped,
            vault: ask.instance,
            item: id,
        };
        let kept = self.vaults.get(&request.vault);
        let vault = request.vault.clone();
        let stands = || {
            if self.stop.load(Ordering::SeqCst) {
                return false;
            }
            let opened = opened(&self.library);
            opened.settings.instances.get(&vault) == kept && (self.allowed)(&opened.settings)
        };
        match self.requests.ask(request, WAIT, &stands) {
            Verdict::Yes => Asked::Answered(Value::from(true)),
            Verdict::No | Verdict::Allowed(_) => Asked::Declined,
            Verdict::TimedOut => Asked::TimedOut,
            Verdict::Withdrawn => Asked::Cancelled,
        }
    }
}

/// Answers one message of a program that uses the SSH agent.
fn sign(
    library: &Library,
    requests: &Arc<Requests>,
    stop: &Arc<AtomicBool>,
    from: &str,
    message: &[u8],
) -> Vec<u8> {
    let (guacara, settings) = handle(library);
    let offered = settings.ssh_agent.clone();
    let person = Person {
        requests: Arc::clone(requests),
        library: Arc::clone(library),
        looks: guacara.clone(),
        caller: caller(KEYS_CALLER),
        asks: Asks {
            program: Some(from.to_owned()),
            ..Asks::plain(Wants::Sign)
        },
        vaults: settings.instances,
        allowed: Box::new({
            let offered = offered.clone();
            move |now| now.ssh_agent == offered
        }),
        stop: Arc::clone(stop),
    };
    let guacara = guacara.with_asker(person);
    SshAgent::new(&guacara, offered, caller(KEYS_CALLER)).answer(from, message)
}

/// Answers paired machines, each request over a handle of its own.
struct Machines {
    library: Library,
    requests: Arc<Requests>,
    memory: Memory,
    stop: Arc<AtomicBool>,
}

fn peers_now(library: &Library) -> alloc::collections::BTreeMap<String, PeerSettings> {
    opened(library).settings.peers.clone()
}

impl Machines {
    /// What answers a request of `peer` that asks for `wants`, asking the person through `requests`.
    fn answers(&self, peer: &PeerId, asks: Asks) -> Peers {
        let (guacara, settings) = handle(&self.library);
        let now = {
            let library = Arc::clone(&self.library);
            move || peers_now(&library)
        };
        let known = settings
            .peers
            .iter()
            .find(|(_, known)| known.id.parse::<PeerId>().is_ok_and(|id| id == *peer))
            .map(|(name, known)| (name.clone(), known.clone()));
        let guacara = match known {
            None => guacara,
            Some((name, known)) => {
                let person = Person {
                    requests: Arc::clone(&self.requests),
                    library: Arc::clone(&self.library),
                    looks: guacara.clone(),
                    caller: caller(MACHINES_CALLER),
                    asks: Asks {
                        machine: Some((name.clone(), *peer)),
                        ..asks
                    },
                    vaults: settings.instances,
                    allowed: Box::new(move |now| now.peers.get(&name) == Some(&known)),
                    stop: Arc::clone(&self.stop),
                };
                guacara.with_asker(person)
            }
        };
        Peers::new(Arc::new(guacara), caller(MACHINES_CALLER), now).remembering(&self.memory)
    }
}

impl Answers for Machines {
    fn admits(&self, peer: &PeerId) -> bool {
        self.answers(peer, Asks::plain(Wants::Read)).admits(peer)
    }

    fn grants(&self, peer: &PeerId, protocol: Protocol) -> bool {
        self.answers(peer, Asks::plain(Wants::Read))
            .grants(peer, protocol)
    }

    fn ssh_agent(&self, peer: &PeerId, request: &[u8]) -> Vec<u8> {
        self.answers(peer, Asks::plain(Wants::Sign))
            .ssh_agent(peer, request)
    }

    fn secrets(&self, peer: &PeerId, asking: Asking) -> Option<Value> {
        self.answers(peer, Asks::of(&asking)).secrets(peer, asking)
    }
}

/// Where the process `id` runs from, as the system says.
fn runs_from(id: u32) -> Option<String> {
    let id = sysinfo::Pid::from_u32(id);
    let mut system = sysinfo::System::new();
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[id]),
        true,
        sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::Always),
    );
    Some(system.process(id)?.exe()?.display().to_string())
}

/// A name for a program that runs from `path`, one `settings` do not have yet.
fn name_for(settings: &Settings, path: Option<&str>) -> String {
    let stem = path
        .and_then(|path| std::path::Path::new(path).file_stem())
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let plain: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    let plain = plain.trim_matches('-');
    let plain = if plain.is_empty() { "program" } else { plain };
    let taken = |name: &String| settings.programs.contains_key(name);
    core::iter::once(plain.to_owned())
        .chain((2_u32..).map(|number| format!("{plain}-{number}")))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

/// The program `settings` know by `id`.
fn known(settings: &Settings, id: &PeerId) -> Option<(String, ProgramSettings)> {
    settings
        .programs
        .iter()
        .find(|(_, held)| held.id.parse::<PeerId>().is_ok_and(|held| held == *id))
        .map(|(name, held)| (name.clone(), held.clone()))
}

/// Answers one connection of another program of this user, each request over a handle of its own.
struct Programs {
    library: Library,
    requests: Arc<Requests>,
    memory: Memory,
    stop: Arc<AtomicBool>,
    /// Where the program at the other end runs from, looked up as it connected.
    path: Option<String>,
    process: Option<u32>,
    introductions: Introductions,
}

/// When the person may be asked about a program, by where it runs from, when the system says: it makes itself another key whenever
/// it likes, and cannot move.
type Introductions = Rests<Option<String>>;

fn introductions() -> Introductions {
    let mut limits = RestLimits::default();
    limits.free = 0;
    limits.first = Duration::from_secs(60);
    limits.times = 5;
    limits.longest = Duration::from_secs(24 * 60 * 60);
    limits.at_once = 4;
    Rests::new(limits)
}

/// The most refused programs kept of one place they run from. One past that is refused all the same, and asks again once
/// [`Introductions`] lets it.
const MOST_REFUSED: usize = 8;

/// Whether as many programs that ran from `path` as are kept were refused.
fn refused_enough(settings: &Settings, path: Option<&str>) -> bool {
    let refused = settings.programs.values().filter(|held| {
        held.path.as_deref() == path
            && held.access == Access::None
            && held.secrets.is_empty()
            && held.write.is_empty()
            && held.rules.is_empty()
    });
    refused.count() >= MOST_REFUSED
}

impl Programs {
    fn answers(&self, id: &PeerId, asks: Asks) -> Peers {
        let (guacara, settings) = handle(&self.library);
        let now = {
            let library = Arc::clone(&self.library);
            move || opened(&library).settings.programs.clone()
        };
        let guacara = match known(&settings, id) {
            None => guacara,
            Some((name, held)) => {
                let person = Person {
                    requests: Arc::clone(&self.requests),
                    library: Arc::clone(&self.library),
                    looks: guacara.clone(),
                    caller: caller(PROGRAMS_CALLER),
                    asks: Asks {
                        program: Some(name.clone()),
                        program_id: Some(*id),
                        program_path: self.path.clone(),
                        ..asks
                    },
                    vaults: settings.instances,
                    allowed: Box::new(move |now| now.programs.get(&name) == Some(&held)),
                    stop: Arc::clone(&self.stop),
                };
                guacara.with_asker(person)
            }
        };
        Peers::programs(Arc::new(guacara), caller(PROGRAMS_CALLER), now).remembering(&self.memory)
    }

    /// Asks the person about a program nobody was asked about yet, and keeps what they say. Whether it is known now.
    fn introduce(&self, id: &PeerId) -> bool {
        let Ok(question) = self.introductions.ask(self.path.clone()) else {
            return false;
        };
        // It may have been answered on another connection since it was looked for.
        if known(&opened(&self.library).settings, id).is_some() {
            return true;
        }
        let request = Request {
            id: 0,
            wants: Wants::Allow,
            machine: None,
            machine_id: None,
            program: self
                .path
                .clone()
                .or_else(|| self.process.map(|process| format!("process {process}"))),
            program_id: Some(id.to_string()),
            program_path: self.path.clone(),
            private_key: false,
            title: None,
            renamed: None,
            sites: None,
            becomes: None,
            kind: None,
            fields: Vec::new(),
            dropped: Vec::new(),
            vault: String::new(),
            item: String::new(),
        };
        let stands = || {
            !self.stop.load(Ordering::SeqCst)
                && known(&opened(&self.library).settings, id).is_none()
        };
        let given = match self.requests.ask(request, WAIT, &stands) {
            Verdict::Allowed(given) => given,
            Verdict::No => Given {
                access: Access::None,
                confirm: true,
            },
            Verdict::TimedOut => {
                question.answered(false);
                return false;
            }
            Verdict::Yes | Verdict::Withdrawn => return false,
        };
        if given.access == Access::None {
            question.answered(false);
            if refused_enough(&opened(&self.library).settings, self.path.as_deref()) {
                return false;
            }
        } else {
            question.answered(true);
        }
        let program = ProgramSettings {
            id: id.to_string(),
            path: self.path.clone(),
            access: given.access,
            confirm: given.confirm,
            ..ProgramSettings::default()
        };
        let mut opened = self.library.write().unwrap_or_else(PoisonError::into_inner);
        let kept = opened.change(|settings| {
            let name = name_for(settings, program.path.as_deref());
            settings.programs.insert(name, program);
            Ok(())
        });
        if let Err((_, why)) = kept {
            tracing::warn!("what a program may use was not kept, so it is refused: {why}");
            return false;
        }
        true
    }
}

impl Answers for Programs {
    /// Every program of this user may connect: what it may ask is decided for each request, and the first one of a
    /// program nobody knows is put to the person.
    fn admits(&self, _: &PeerId) -> bool {
        true
    }

    fn knows(&self, id: &PeerId) -> bool {
        known(&opened(&self.library).settings, id).is_some()
    }

    fn grants(&self, id: &PeerId, protocol: Protocol) -> bool {
        if known(&opened(&self.library).settings, id).is_none() {
            return protocol == Protocol::Secrets;
        }
        self.answers(id, Asks::plain(Wants::Read))
            .grants(id, protocol)
    }

    fn ssh_agent(&self, id: &PeerId, request: &[u8]) -> Vec<u8> {
        self.answers(id, Asks::plain(Wants::Sign))
            .ssh_agent(id, request)
    }

    fn secrets(&self, id: &PeerId, asking: Asking) -> Option<Value> {
        let unknown = known(&opened(&self.library).settings, id).is_none();
        if unknown && !self.introduce(id) {
            return None;
        }
        let answers = self.answers(id, Asks::of(&asking));
        // One that was refused just now gets no answer, as it gets none from here on.
        answers
            .grants(id, Protocol::Secrets)
            .then(|| answers.secrets(id, asking))?
    }
}

/// A thread that serves until it is told to stop.
struct Thread {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

/// One of the things served.
#[derive(Default)]
struct Service {
    told: Served,
    thread: Option<Thread>,
}

/// What a machine is given as it is paired, or a program as it is allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Given {
    pub(crate) access: Access,
    /// Whether the person is asked at every use.
    pub(crate) confirm: bool,
}

/// A pairing by a PIN shown here, for the thread that listens.
struct Showing {
    name: String,
    given: Given,
    stop: Arc<AtomicBool>,
}

/// What the threads and the slots both hold.
struct Shared {
    library: Library,
    requests: Arc<Requests>,
    pairing: Mutex<Paired>,
    /// What the services remember of machines and of programs from one request to the next.
    machines: Memory,
    programs: Memory,
    introductions: Introductions,
    /// Raised to end the links that stand, so that the listener shows a PIN or stops.
    pause: Arc<AtomicBool>,
    showing: Mutex<Option<Showing>>,
}

/// The pairing that runs, and when its PIN ends.
struct Paired {
    now: Pairing,
    ends: Option<Instant>,
    /// Whether its PIN is shown here, on the listener.
    here: bool,
    /// Ends it.
    stop: Arc<AtomicBool>,
}

fn pairing(step: PairingStep) -> Pairing {
    Pairing {
        step,
        pin: None,
        ends_in: None,
        name: None,
        why: None,
        wrong: 0,
    }
}

fn failed(why: impl Into<String>) -> Pairing {
    Pairing {
        why: Some(why.into()),
        ..pairing(PairingStep::Failed)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    /// Ends the pairing `stop` belongs to with `end`; nothing when another has begun since.
    fn end_pairing(&self, stop: &Arc<AtomicBool>, end: Pairing) {
        let mut paired = lock(&self.pairing);
        if Arc::ptr_eq(&paired.stop, stop) {
            paired.now = end;
            paired.ends = None;
        }
    }

    /// Keeps the machine paired as `name`, with what it was given.
    fn keep(&self, name: &str, given: Given, id: PeerId, address: Option<String>) -> Pairing {
        let mut opened = self.library.write().unwrap_or_else(PoisonError::into_inner);
        let peer = PeerSettings {
            id: id.to_string(),
            address,
            access: given.access,
            confirm: given.confirm,
            ..PeerSettings::default()
        };
        match opened.change(|settings| {
            may_add(settings, name)?;
            if let Some((other, _)) = settings.peers.iter().find(|(_, held)| held.id == peer.id) {
                return Err(format!("that machine is already paired, as {other:?}"));
            }
            settings.peers.insert(name.to_owned(), peer);
            Ok(())
        }) {
            Ok(()) => Pairing {
                name: Some(name.to_owned()),
                ..pairing(PairingStep::Done)
            },
            Err(why) => failed(why.1),
        }
    }

    /// Serves the listener until `stop`, showing a PIN on it when one is asked for.
    fn listen(
        self: &Arc<Self>,
        listener: &TcpListener,
        identity: &Identity,
        work: &std::path::Path,
        stop: &Arc<AtomicBool>,
    ) {
        while !stop.load(Ordering::SeqCst) {
            self.pause.store(false, Ordering::SeqCst);
            // Whoever raised it first wrote what is wanted, which is looked at from here on.
            let showing = lock(&self.showing).take();
            if let Some(Showing {
                name,
                given,
                stop: given_up,
            }) = showing
            {
                let shown = pair_answer(listener, identity, work, &given_up, |shown| {
                    let mut paired = lock(&self.pairing);
                    if Arc::ptr_eq(&paired.stop, &given_up) {
                        paired.ends = Some(Instant::now() + Duration::from_secs(shown.seconds));
                        paired.now = Pairing {
                            pin: Some(Secret::new(shown.pin.to_owned())),
                            wrong: shown.wrong,
                            ..pairing(PairingStep::Shown)
                        };
                    }
                });
                let end = match shown {
                    Ok(_) if given_up.load(Ordering::SeqCst) => pairing(PairingStep::None),
                    Ok(id) => self.keep(&name, given, id, None),
                    Err(_) if given_up.load(Ordering::SeqCst) => pairing(PairingStep::None),
                    Err(error) => failed(error.to_string()),
                };
                self.end_pairing(&given_up, end);
                continue;
            }
            if stop.load(Ordering::SeqCst) {
                return;
            }
            let machines: Arc<dyn Answers> = Arc::new(Machines {
                library: Arc::clone(&self.library),
                requests: Arc::clone(&self.requests),
                memory: self.machines.clone(),
                stop: Arc::clone(&self.pause),
            });
            guacara_link::serve(listener, identity, &machines, &self.pause);
        }
    }
}

/// Whether a machine named `name` may be added to `settings`.
fn may_add(settings: &Settings, name: &str) -> Result<(), String> {
    let plain = (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    if !plain {
        return Err("a machine's name is letters, digits, - and _, at most 64".to_owned());
    }
    if settings.peers.contains_key(name) {
        return Err(format!("a machine named {name:?} is paired already"));
    }
    Ok(())
}

/// The file that holds this machine's identity.
fn identity_path(settings: &ServeSettings) -> Result<PathBuf, String> {
    match &settings.identity {
        Some(path) => Ok(path.clone()),
        None => Identity::default_path().map_err(|error| error.to_string()),
    }
}

fn identity(settings: &ServeSettings) -> Result<(Identity, PathBuf), String> {
    let path = identity_path(settings)?;
    let identity = Identity::open_or_create(&path).map_err(|error| error.to_string())?;
    Ok((
        identity,
        path.parent().map(PathBuf::from).unwrap_or_default(),
    ))
}

/// This machine's id, its key made when there is none.
pub(crate) fn own_id(settings: &ServeSettings) -> Result<String, String> {
    identity(settings).map(|(identity, _)| identity.peer_id().to_string())
}

/// This machine's id, when its key was made; looking makes none.
pub(crate) fn machine_id(settings: &ServeSettings) -> Option<String> {
    let path = identity_path(settings).ok().filter(|path| path.is_file())?;
    Identity::open_or_create(&path)
        .ok()
        .map(|identity| identity.peer_id().to_string())
}

/// What the app serves, and the threads it is served on.
pub(crate) struct Sharer {
    shared: Arc<Shared>,
    agent: Mutex<Service>,
    machines: Mutex<Service>,
    programs: Mutex<Service>,
    /// Threads that were told to stop and had not ended yet, and the ones of pairings.
    ending: Mutex<Vec<JoinHandle<()>>>,
}

impl fmt::Debug for Sharer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sharer").finish_non_exhaustive()
    }
}

impl Sharer {
    pub(crate) fn new(library: &Library) -> Self {
        Self {
            shared: Arc::new(Shared {
                library: Arc::clone(library),
                requests: Arc::default(),
                machines: Memory::queueing(),
                programs: Memory::queueing(),
                introductions: introductions(),
                pairing: Mutex::new(Paired {
                    now: pairing(PairingStep::None),
                    ends: None,
                    here: false,
                    stop: Arc::default(),
                }),
                pause: Arc::default(),
                showing: Mutex::default(),
            }),
            agent: Mutex::default(),
            machines: Mutex::default(),
            programs: Mutex::default(),
            ending: Mutex::default(),
        }
    }

    /// Runs what the settings say, and stops what they do not.
    pub(crate) fn follow(&self) {
        let settings = opened(&self.shared.library).settings.clone();
        self.run_agent(&settings);
        self.run_machines(&settings);
        self.run_programs(&settings);
    }

    pub(crate) fn run_programs(&self, settings: &Settings) {
        self.stop(&self.programs, false);
        let mut service = lock(&self.programs);
        service.told.on = settings.serve.programs_in_app;
        if !service.told.on {
            return;
        }
        let begun = (|| {
            let (identity, _) = identity(&settings.serve)?;
            let name = match settings.serve.door.as_deref() {
                Some(named) => door::named(named),
                None => door::name("programs"),
            };
            let listener = name
                .and_then(|name| door::listen(&name))
                .map_err(|error| error.to_string())?;
            Ok::<_, String>((listener, identity))
        })();
        let (listener, identity) = match begun {
            Ok(begun) => begun,
            Err(why) => {
                service.told.why = Some(why);
                return;
            }
        };
        service.told.at = Some(listener.name().path().display().to_string());
        let stop = Arc::<AtomicBool>::default();
        let (library, requests, raised) = (
            Arc::clone(&self.shared.library),
            Arc::clone(&self.shared.requests),
            Arc::clone(&stop),
        );
        let memory = self.shared.programs.clone();
        let introductions = self.shared.introductions.clone();
        service.thread = Some(Thread {
            stop,
            handle: std::thread::spawn(move || {
                let answers = |process: Option<u32>| -> Arc<dyn Answers> {
                    Arc::new(Programs {
                        library: Arc::clone(&library),
                        requests: Arc::clone(&requests),
                        stop: Arc::clone(&raised),
                        path: process.and_then(runs_from),
                        process,
                        memory: memory.clone(),
                        introductions: introductions.clone(),
                    })
                };
                guacara_link::serve_door(&listener, &identity, &answers, &raised);
            }),
        });
    }

    pub(crate) fn run_agent(&self, settings: &Settings) {
        self.stop(&self.agent, false);
        let mut service = lock(&self.agent);
        service.told.on = settings.ssh_agent.in_app;
        if !service.told.on {
            return;
        }
        let listener = match ssh_agent::listen(settings.ssh_agent.endpoint.as_deref()) {
            Ok(listener) => listener,
            Err(error) => {
                service.told.why = Some(match error {
                    guacara::Error::Serve { why } => why,
                    error => error.to_string(),
                });
                return;
            }
        };
        let stop = Arc::<AtomicBool>::default();
        let (library, requests) = (
            Arc::clone(&self.shared.library),
            Arc::clone(&self.shared.requests),
        );
        service.told.at = Some(listener.name().path().display().to_string());
        let raised = Arc::clone(&stop);
        service.thread = Some(Thread {
            stop,
            handle: std::thread::spawn(move || {
                ssh_agent::serve(&listener, &raised, &|from, message| {
                    sign(&library, &requests, &raised, from, message)
                });
            }),
        });
    }

    pub(crate) fn run_machines(&self, settings: &Settings) {
        self.stop(&self.machines, true);
        let mut service = lock(&self.machines);
        service.told.on = settings.serve.in_app;
        if !service.told.on {
            return;
        }
        let begun = (|| {
            let address = settings
                .serve
                .listen
                .as_deref()
                .ok_or("no address to listen on was given")?;
            let (identity, work) = identity(&settings.serve)?;
            let listener = TcpListener::bind(address).map_err(|error| {
                let why = match error.kind() {
                    std::io::ErrorKind::AddrInUse => "another program already listens there".into(),
                    std::io::ErrorKind::InvalidInput => "that is not an address and a port".into(),
                    _ => error.to_string(),
                };
                format!("cannot listen on {address}: {why}")
            })?;
            let at = listener
                .local_addr()
                .map_err(|error| error.to_string())?
                .to_string();
            Ok::<_, String>((listener, identity, work, at))
        })();
        let (listener, identity, work, at) = match begun {
            Ok(begun) => begun,
            Err(why) => {
                service.told.why = Some(why);
                return;
            }
        };
        service.told.at = Some(at);
        let stop = Arc::<AtomicBool>::default();
        let (shared, raised) = (Arc::clone(&self.shared), Arc::clone(&stop));
        service.thread = Some(Thread {
            stop,
            handle: std::thread::spawn(move || shared.listen(&listener, &identity, &work, &raised)),
        });
    }

    /// Stops what `service` runs, the listener for machines or not, and waits for it a little; what takes longer ends
    /// on its own.
    fn stop(&self, service: &Mutex<Service>, listens: bool) {
        let Some(thread) = core::mem::take(&mut *lock(service)).thread else {
            return;
        };
        thread.stop.store(true, Ordering::SeqCst);
        if listens {
            self.stop_showing();
            // The listener's thread looks at `stop` once the links that stand have ended.
            self.shared.pause.store(true, Ordering::SeqCst);
        }
        self.shared.requests.look_again();
        let asked = Instant::now();
        while !thread.handle.is_finished() && asked.elapsed() < STOPPED_WITHIN {
            std::thread::sleep(Duration::from_millis(20));
        }
        self.join_later(thread.handle);
    }

    fn join_later(&self, thread: JoinHandle<()>) {
        let mut ending = lock(&self.ending);
        ending.retain(|thread| !thread.is_finished());
        ending.push(thread);
    }

    pub(crate) fn sharing(&self) -> Sharing {
        let (question, behind, same) = match self.shared.requests.shown() {
            Some((request, behind, same)) => (Some(request), behind, same),
            None => (None, 0, 0),
        };
        Sharing {
            keys: lock(&self.agent).told.clone(),
            machines: lock(&self.machines).told.clone(),
            programs: lock(&self.programs).told.clone(),
            question,
            behind,
            same,
            changes: 0,
        }
    }

    pub(crate) fn answer(&self, request: u32, yes: bool) {
        self.shared.requests.answer(request, yes);
    }

    pub(crate) fn allow(&self, request: u32, given: Given) {
        self.shared.requests.allow(request, given);
    }

    /// Has the person asked again about programs that run from `path`.
    pub(crate) fn forget_program(&self, path: Option<&str>) {
        self.shared
            .introductions
            .forget(&path.map(ToOwned::to_owned));
    }

    pub(crate) fn refuse_all(&self, request: u32) {
        self.shared.requests.refuse_all(request);
    }

    /// Ends the pairing that runs, its PIN with it.
    pub(crate) fn stop_pairing(&self) {
        let mut paired = lock(&self.shared.pairing);
        paired.stop.store(true, Ordering::SeqCst);
        paired.stop = Arc::default();
        paired.now = pairing(PairingStep::None);
        paired.ends = None;
        paired.here = false;
    }

    /// Ends a pairing that shows its PIN on the listener that stops.
    fn stop_showing(&self) {
        *lock(&self.shared.showing) = None;
        let here = lock(&self.shared.pairing).here;
        if here {
            self.stop_pairing();
        }
    }

    pub(crate) fn pairing(&self) -> Pairing {
        let paired = lock(&self.shared.pairing);
        let mut now = paired.now.clone();
        now.ends_in = paired.ends.map(|ends| {
            let left = ends.saturating_duration_since(Instant::now()).as_secs();
            u32::try_from(left).unwrap_or(u32::MAX)
        });
        now
    }

    /// Begins to pair with a machine to be called `name`: with the one at `to` that shows `pin`, or by showing a PIN
    /// here. Answers at once; [`Sharer::pairing`] says how it goes.
    pub(crate) fn pair(
        &self,
        name: &str,
        given: Given,
        to: Option<String>,
        pin: Option<Secret<String>>,
    ) {
        self.stop_pairing();
        let stop = Arc::clone(&lock(&self.shared.pairing).stop);
        let (allowed, serve) = {
            let opened = opened(&self.shared.library);
            let allowed = opened
                .writable()
                .and_then(|()| may_add(&opened.settings, name));
            (allowed, opened.settings.serve.clone())
        };
        if let Err(why) = allowed {
            return self.shared.end_pairing(&stop, failed(why));
        }
        lock(&self.shared.pairing).now = pairing(PairingStep::Working);
        let name = name.to_owned();
        match to {
            None => {
                if lock(&self.machines).thread.is_none() {
                    let why = "this machine is not listening: let machines in first";
                    return self.shared.end_pairing(&stop, failed(why));
                }
                lock(&self.shared.pairing).here = true;
                *lock(&self.shared.showing) = Some(Showing { name, given, stop });
                self.shared.pause.store(true, Ordering::SeqCst);
            }
            Some(to) => {
                let shared = Arc::clone(&self.shared);
                let joining = std::thread::spawn(move || {
                    let paired = identity(&serve).and_then(|(identity, work)| {
                        let pin = pin.as_ref().map_or("", |pin| pin.expose());
                        pair_join(&to, &identity, pin, &work).map_err(|error| error.to_string())
                    });
                    // Given up while the other was asked: it may have kept this machine, and this one keeps nothing.
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    let end = match paired {
                        Ok(id) => shared.keep(&name, given, id, Some(to)),
                        Err(why) => failed(why),
                    };
                    shared.end_pairing(&stop, end);
                });
                self.join_later(joining);
            }
        }
    }
}

impl Drop for Sharer {
    /// Waits for every thread: the file their code is in may be unloaded after this.
    fn drop(&mut self) {
        self.stop_pairing();
        self.stop(&self.agent, false);
        self.stop(&self.machines, true);
        self.stop(&self.programs, false);
        for thread in lock(&self.ending).drain(..) {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_waits_after_the_first_no_and_few_are_asked_about_at_once() {
        let all = introductions();
        let place = |name: &str| Some(name.to_owned());
        all.ask(place("/a")).unwrap().answered(false);
        let left = all.ask(place("/a")).unwrap_err().0.unwrap();
        assert!(left <= Duration::from_secs(60) && left > Duration::from_secs(30));
        let _asked: Vec<_> = ["/b", "/c", "/d", "/e"]
            .map(|name| all.ask(place(name)).unwrap())
            .into();
        assert!(all.ask(None).is_err());
    }
}
