//! What the app lets others use while it runs: the SSH agent and the open vaults for this computer's programs, and paired
//! machines, each on threads of its own, over the same library the window uses.
//!
//! The library decides every request ([`Shares`]). One that needs the person waits in [`Questions`], on the thread that
//! serves it, holding no lock of the library.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard};
use std::thread::JoinHandle;
use std::time::Instant;

use guacara::near::{self, Announced, Change, Look, Near, Network};
use guacara::serve::{Given, Keeper, Question, Questions, Shares, Shown, Verdict};
use guacara::ssh_agent;
use guacara::{Guacara, PeerSettings, ServeSettings, Settings};
use guacara_link::{Identity, Listener, PeerId, Route, door, pair_answer, pair_join};
use guatiao::Secret;

use crate::model::{NearMachine, Nearby, Pairing, PairingStep, Request, Served, Sharing};
use crate::provider::Opened;

/// What the library's callers are named after, as [`Shares::new`] makes them.
const NAME: &str = "guacara-app";
/// Who the library is asked for when a program of this computer uses an SSH key.
pub const KEYS_CALLER: &str = "guacara-app-ssh-agent";
/// Who the library is asked for when a paired machine uses something.
pub const MACHINES_CALLER: &str = "guacara-app-machines";

/// Where scripts and agents ask over HTTP where the settings name no address.
pub(crate) const WEB: &str = "127.0.0.1:7723";

/// How long turning something off waits for what it was serving.
const STOPPED_WITHIN: Duration = Duration::from_secs(2);

type Library = Arc<RwLock<Opened>>;

fn opened(library: &Library) -> RwLockReadGuard<'_, Opened> {
    library.read().unwrap_or_else(PoisonError::into_inner)
}

/// The library and the settings of the app, for what is served, and the person at its window.
struct Kept {
    library: Library,
    questions: Arc<Questions>,
}

impl Keeper for Kept {
    fn now(&self) -> (Guacara, Settings) {
        let opened = opened(&self.library);
        (opened.guacara.clone(), opened.settings.clone())
    }

    fn change(
        &self,
        change: &mut dyn FnMut(&mut Settings) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut opened = self.library.write().unwrap_or_else(PoisonError::into_inner);
        opened
            .change(|settings| change(settings))
            .map_err(|(_, why)| why)
    }

    fn ask(&self, question: Question, stands: &dyn Fn() -> bool) -> Verdict {
        self.questions.ask(question, stands)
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

/// Where a machine listens, and the hash of the certificate it shows there.
type There = (String, Option<String>);

/// A pairing by a PIN shown here, for the thread that listens.
struct Showing {
    name: String,
    given: Given,
    stop: Arc<AtomicBool>,
}

/// What the threads and the slots both hold.
struct Shared {
    library: Library,
    questions: Arc<Questions>,
    shares: Shares,
    pairing: Mutex<Paired>,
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
    fn keep(&self, name: &str, given: Given, id: PeerId, there: Option<There>) -> Pairing {
        let mut opened = self.library.write().unwrap_or_else(PoisonError::into_inner);
        let (address, certificate) = there.unzip();
        let peer = PeerSettings {
            id: id.to_string(),
            address,
            certificate: certificate.flatten(),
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
        listener: &Listener,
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
            self.shares.serve_machines(listener, identity, &self.pause);
        }
    }
}

/// Whether `name` can name a machine or a program in the settings.
pub(crate) fn is_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Whether a machine named `name` may be added to `settings`.
fn may_add(settings: &Settings, name: &str) -> Result<(), String> {
    if !is_name(name) {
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

/// Listens for the machines of the local network, and those heard so far by their ids.
struct Listening {
    look: Look,
    heard: BTreeMap<String, Near>,
}

impl Listening {
    fn machines(&mut self) -> Result<Vec<NearMachine>, near::Error> {
        while let Some(change) = self.look.next(Duration::ZERO)? {
            match change {
                Change::Here(near) => {
                    self.heard.insert(near.id.clone(), near);
                }
                Change::Gone(id) => {
                    self.heard.remove(&id);
                }
                _ => {}
            }
        }
        let machine = |near: &Near| {
            let address = near.at()?.to_string();
            let name = near.name.clone();
            Some(NearMachine { name, address })
        };
        Ok(self.heard.values().filter_map(machine).collect())
    }
}

/// What the app serves, and the threads it is served on.
pub(crate) struct Sharer {
    shared: Arc<Shared>,
    agent: Mutex<Service>,
    machines: Mutex<Service>,
    programs: Mutex<Service>,
    web: Mutex<Service>,
    /// This machine's announcement, or why there is none although there should be.
    announced: Mutex<Option<Result<Announced, String>>>,
    near: Mutex<Option<Listening>>,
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
        let questions = Arc::<Questions>::default();
        let kept = Arc::new(Kept {
            library: Arc::clone(library),
            questions: Arc::clone(&questions),
        });
        Self {
            shared: Arc::new(Shared {
                library: Arc::clone(library),
                questions,
                shares: Shares::new(NAME, kept),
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
            web: Mutex::default(),
            announced: Mutex::default(),
            near: Mutex::default(),
            ending: Mutex::default(),
        }
    }

    /// Runs what the settings say, and stops what they do not.
    pub(crate) fn follow(&self) {
        let settings = opened(&self.shared.library).settings.clone();
        self.run_agent(&settings);
        self.run_machines(&settings);
        self.run_programs(&settings);
        self.run_web(&settings);
    }

    pub(crate) fn run_web(&self, settings: &Settings) {
        self.stop(&self.web, false);
        let mut service = lock(&self.web);
        service.told.on = settings.serve.http_in_app;
        if !service.told.on {
            return;
        }
        let address = settings.serve.http.as_deref().unwrap_or(WEB);
        let bound = TcpListener::bind(address).and_then(|bound| Ok((bound.local_addr()?, bound)));
        let (at, listener) = match bound {
            Ok(bound) => bound,
            Err(error) => {
                service.told.why = Some(format!("cannot listen on {address}: {}", error.kind()));
                return;
            }
        };
        service.told.at = Some(at.to_string());
        let stop = Arc::<AtomicBool>::default();
        let (shares, raised) = (self.shared.shares.clone(), Arc::clone(&stop));
        service.thread = Some(Thread {
            stop,
            handle: std::thread::spawn(move || {
                if let Err(error) = shares.serve_http(listener, &raised) {
                    tracing::warn!("{error}");
                }
            }),
        });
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
        let (shares, raised) = (self.shared.shares.clone(), Arc::clone(&stop));
        service.thread = Some(Thread {
            stop,
            handle: std::thread::spawn(move || {
                shares.serve_programs(&listener, &identity, &raised);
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
        service.told.at = Some(listener.name().path().display().to_string());
        let (shares, raised) = (self.shared.shares.clone(), Arc::clone(&stop));
        service.thread = Some(Thread {
            stop,
            handle: std::thread::spawn(move || shares.serve_keys(&listener, &raised)),
        });
    }

    /// Tells the local network of this machine while it listens, where the settings say so, and stops otherwise.
    pub(crate) fn announce(&self, settings: &Settings) {
        let at = lock(&self.machines).told.at.clone();
        let mut announced = lock(&self.announced);
        *announced = None;
        if let Some(at) = at.filter(|_| settings.serve.announce) {
            *announced = Some(match at.parse::<SocketAddr>() {
                Ok(at) => {
                    near::announce(at, &Network::default()).map_err(|error| error.to_string())
                }
                Err(_) => Err(near::ONLY_TCP.to_owned()),
            });
        }
    }

    pub(crate) fn not_announced(&self) -> Option<String> {
        lock(&self.announced).as_ref()?.as_ref().err().cloned()
    }

    /// Those heard so far; it listens from the first call with `listen` until one without it.
    pub(crate) fn near(&self, listen: bool) -> Nearby {
        let mut near = lock(&self.near);
        if !listen {
            *near = None;
            return Nearby::default();
        }
        let heard = (|| {
            if near.is_none() {
                *near = Some(Listening {
                    look: near::look(&Network::default())?,
                    heard: BTreeMap::new(),
                });
            }
            near.as_mut().map_or(Ok(Vec::new()), Listening::machines)
        })();
        match heard {
            Ok(machines) => Nearby {
                machines,
                why: None,
            },
            Err(error) => {
                *near = None;
                Nearby {
                    machines: Vec::new(),
                    why: Some(error.to_string()),
                }
            }
        }
    }

    pub(crate) fn run_machines(&self, settings: &Settings) {
        self.listen_for_machines(settings);
        self.announce(settings);
    }

    fn listen_for_machines(&self, settings: &Settings) {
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
            let listener = Listener::bind(address, &settings.serve.listening())
                .map_err(|error| error.to_string())?;
            let at = listener.at();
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
        service.told.certificate = listener.certificate();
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
        self.shared.questions.look_again();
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
        let (question, behind, same) = match self.shared.questions.shown() {
            Some(Shown {
                question,
                behind,
                same,
                ..
            }) => (Some(Request::from(question)), behind, same),
            None => (None, 0, 0),
        };
        Sharing {
            keys: lock(&self.agent).told.clone(),
            machines: lock(&self.machines).told.clone(),
            programs: lock(&self.programs).told.clone(),
            web: lock(&self.web).told.clone(),
            question,
            behind,
            same,
            changes: 0,
        }
    }

    pub(crate) fn answer(&self, request: u32, yes: bool) {
        self.shared.questions.answer(request, yes);
    }

    pub(crate) fn allow(&self, request: u32, given: Given) {
        self.shared.questions.allow(request, given);
    }

    /// Has the person asked again about programs that run from `path`.
    pub(crate) fn forget_program(&self, path: Option<&str>) {
        self.shared.shares.forget_program(path);
    }

    pub(crate) fn refuse_all(&self, request: u32) {
        self.shared.questions.refuse_all(request);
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
        to: Option<There>,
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
            Some((to, certificate)) => {
                let shared = Arc::clone(&self.shared);
                let joining = std::thread::spawn(move || {
                    let paired = identity(&serve).and_then(|(identity, work)| {
                        let pin = pin.as_ref().map_or("", |pin| pin.expose());
                        let route = Route::new(to.as_str()).certificate(certificate.clone());
                        pair_join(route, &identity, pin, &work).map_err(|error| error.to_string())
                    });
                    // Given up while the other was asked: it may have kept this machine, and this one keeps nothing.
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    let end = match paired {
                        Ok(id) => shared.keep(&name, given, id, Some((to, certificate))),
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
        self.stop(&self.web, false);
        for thread in lock(&self.ending).drain(..) {
            let _ = thread.join();
        }
    }
}
