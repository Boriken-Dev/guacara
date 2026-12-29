//! The browser link as the app runs it: off until it is turned on, on threads of its own, over the same library the
//! window uses.

use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock};

use cabuya::auth::{Identity, Method};
use cabuya::peers::PeerStore;
use coqui_peer::storage::Folder;
use guacara::Guacara;
use guacara_api::{Caller, ItemInfo, LockState, Looked, Looking, Outcome, Read, Reading, Writing};
use guacara_browser::pairings::Pairings;
use guacara_browser::{Host, Service, Standing, Subject, Vaults, door};

use crate::model::{Asked, BrowserQuestion, BrowserUpdate, Browsers, PairedBrowser};
use crate::provider::{Opened, PAGE, PAGES};

/// Who every call for a browser is made for: apart from the window's own, and never attended, so that nothing a
/// browser asks can put a password prompt in front of the person.
pub const BROWSER_CALLER: &str = "guacara-browser";

fn caller() -> Caller {
    Caller::new(BROWSER_CALLER)
}

/// The library as a browser may use it: open vaults only, and none is opened for it.
struct Shared(Arc<RwLock<Opened>>);

impl Shared {
    /// A handle that opens no vault, used without the lock: a slow vault keeps the window from nothing.
    fn library(&self) -> Guacara {
        let opened = self.0.read().unwrap_or_else(PoisonError::into_inner);
        opened.guacara.clone().without_unlocking()
    }

    fn is_open(guacara: &Guacara, vault: &str) -> bool {
        guacara
            .state(vault, &caller())
            .is_ok_and(|lock| lock.state == LockState::Unlocked)
    }
}

impl Vaults for Shared {
    fn standing(&self) -> Standing {
        let mut standing = Standing::default();
        for info in self.library().instances(&caller()) {
            match info.state {
                Some(LockState::Unlocked) => standing.open += 1,
                Some(LockState::Locked) => standing.locked += 1,
                _ => {}
            }
        }
        standing
    }

    fn items(&self) -> Vec<(String, ItemInfo)> {
        let guacara = self.library();
        let mut items = Vec::new();
        for info in guacara.instances(&caller()) {
            if info.state != Some(LockState::Unlocked) {
                continue;
            }
            let mut after = None;
            for _ in 0..PAGES {
                let mut listing = guacara_api::Listing::default();
                listing.after.clone_from(&after);
                listing.limit = Some(PAGE);
                listing.caller = caller();
                let Ok(listed) = guacara.list(&info.name, listing) else {
                    break;
                };
                items.extend(
                    listed
                        .items
                        .into_iter()
                        .map(|each| (info.name.clone(), each)),
                );
                match listed.next {
                    Some(next) if after.as_ref() != Some(&next) => after = Some(next),
                    _ => break,
                }
            }
        }
        items
    }

    fn look(&self, vault: &str, item: &str) -> Looked {
        let guacara = self.library();
        if !Self::is_open(&guacara, vault) {
            return Looked::not(Outcome::Locked, "the vault is not open");
        }
        let mut looking = Looking::default();
        item.clone_into(&mut looking.item);
        looking.caller = caller();
        guacara
            .look(vault, looking)
            .unwrap_or_else(|error| Looked::not(Outcome::Unavailable, error.to_string()))
    }

    fn read(&self, vault: &str, item: &str, fields: Vec<String>) -> Read {
        let guacara = self.library();
        if !Self::is_open(&guacara, vault) {
            return Read::not(Outcome::Locked, "the vault is not open");
        }
        let mut reading = Reading::default();
        reading.item = item.to_owned();
        reading.fields = fields;
        reading.caller = caller();
        reading.caller.purpose = Some("fill a login in a web page".to_owned());
        guacara
            .read(vault, reading)
            .unwrap_or_else(|error| Read::not(Outcome::Unavailable, error.to_string()))
    }

    fn writable(&self) -> Vec<String> {
        let guacara = self.library();
        let caller = caller();
        guacara
            .instances(&caller)
            .into_iter()
            .filter(|info| info.state == Some(LockState::Unlocked))
            .filter(|info| {
                guacara
                    .describe(&info.name, &caller)
                    .is_ok_and(|provider| provider.can_write)
            })
            .map(|info| info.name)
            .collect()
    }

    fn write(&self, vault: &str, mut writing: Writing) -> Outcome {
        let guacara = self.library();
        if !Self::is_open(&guacara, vault) {
            return Outcome::Locked;
        }
        writing.caller = caller();
        writing.caller.purpose = Some("save a login from a web page".to_owned());
        if !guacara
            .describe(vault, &writing.caller)
            .is_ok_and(|provider| provider.can_write)
        {
            return Outcome::Refused;
        }
        guacara
            .write(vault, writing)
            .map_or(Outcome::Unavailable, |written| written.outcome)
    }
}

/// The link, on or off, and what outlives it: the browsers that were paired.
pub(crate) struct Link {
    /// The app's key and the paired browsers, beside the configuration.
    folder: PathBuf,
    /// Another door than this user's, for tests.
    door: Option<String>,
    pairings: Arc<Pairings>,
    running: Mutex<Running>,
}

#[derive(Default)]
struct Running {
    host: Option<Host>,
    why: Option<String>,
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Link")
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

impl Link {
    /// The link of the configuration at `config`, off.
    pub(crate) fn new(config: &Path, door: Option<String>) -> Self {
        let mut name = config
            .file_stem()
            .map_or_else(|| "guacara".into(), OsString::from);
        name.push(".browsers");
        let folder = config.with_file_name(name);
        Self {
            pairings: Arc::new(Pairings::new(folder.join("paired.json"))),
            folder,
            door,
            running: Mutex::default(),
        }
    }

    fn running(&self) -> MutexGuard<'_, Running> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn serve(&self, on: bool, library: &Arc<RwLock<Opened>>) {
        let mut running = self.running();
        if !on {
            *running = Running::default();
        } else if running.host.is_none() {
            match self.start(library) {
                Ok(host) => {
                    *running = Running {
                        host: Some(host),
                        why: None,
                    };
                }
                Err(why) => running.why = Some(why),
            }
        }
    }

    fn start(&self, library: &Arc<RwLock<Opened>>) -> Result<Host, String> {
        std::fs::create_dir_all(&self.folder)
            .map_err(|error| format!("{} could not be made: {error}", self.folder.display()))?;
        let identity =
            Identity::open_or_create(&Folder::at(&self.folder), "app.key", Method::Noise)
                .map_err(|error| format!("the app's own key could not be read: {error}"))?;
        let name = match &self.door {
            Some(text) => door::named(text),
            None => door::name(),
        }
        .map_err(|error| error.to_string())?;
        let peers: Arc<dyn PeerStore> = self.pairings.clone();
        let service = Service::new(Arc::new(Shared(Arc::clone(library))), peers, identity);
        Host::start(service, &name).map_err(|error| error.to_string())
    }

    pub(crate) fn answer(&self, question: u32, yes: bool) {
        if let Some(host) = &self.running().host {
            host.service().asking().answer(question, yes);
        }
    }

    pub(crate) fn answer_save(&self, question: u32, choice: u32) {
        if let Some(host) = &self.running().host {
            host.service().asking().answer_save(question, Some(choice));
        }
    }

    pub(crate) fn forget(&self, peer: &str) -> Result<(), cabuya::Error> {
        self.pairings.remove(peer)
    }

    pub(crate) fn browsers(&self) -> Browsers {
        let running = self.running();
        let mut why = running.why.clone();
        let paired = self.pairings.all().unwrap_or_else(|error| {
            why = Some(format!("the paired browsers could not be read: {error}"));
            Vec::new()
        });
        let asking = running.host.as_ref().map(|host| host.service().asking());
        Browsers {
            on: asking.is_some(),
            why,
            paired: paired
                .into_iter()
                .map(|each| PairedBrowser {
                    peer: each.peer,
                    name: each.name,
                    paired_at: each.paired_at,
                })
                .collect(),
            question: asking
                .and_then(|asking| asking.question())
                .map(|question| asked(question.id, question.subject)),
            shows: asking.map_or(0, |asking| asking.shows()),
            changes: 0,
        }
    }
}

fn asked(id: u32, subject: Subject) -> BrowserQuestion {
    let blank = BrowserQuestion {
        id,
        kind: Asked::Unknown,
        browser: String::new(),
        code: None,
        title: None,
        vault: None,
        site: None,
        saved_for: Vec::new(),
        more_hosts: 0,
        related: false,
        exposed: false,
        username: None,
        vaults: Vec::new(),
        updates: Vec::new(),
        default_choice: None,
    };
    match subject {
        Subject::Pair { browser, code } => BrowserQuestion {
            kind: Asked::Pair,
            browser,
            code: Some(code),
            ..blank
        },
        Subject::Fill {
            browser,
            title,
            vault,
            site,
            saved_for,
            more_hosts,
            related,
            exposed,
        } => BrowserQuestion {
            kind: Asked::Fill,
            browser,
            title: Some(title),
            vault: Some(vault),
            site: Some(site),
            saved_for,
            more_hosts,
            related,
            exposed,
            ..blank
        },
        Subject::Save {
            browser,
            site,
            username,
            vaults,
            updates,
            default_choice,
        } => BrowserQuestion {
            kind: Asked::Save,
            browser,
            site: Some(site),
            username,
            vaults,
            updates: updates
                .into_iter()
                .map(|update| BrowserUpdate {
                    vault: update.vault,
                    item: update.item,
                    title: update.title,
                })
                .collect(),
            default_choice,
            ..blank
        },
        _ => blank,
    }
}
