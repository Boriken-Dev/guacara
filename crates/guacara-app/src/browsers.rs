//! The browser link as the app runs it: off until it is turned on, on threads of its own, over the same library the
//! window uses.

use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard};

use cabuya::auth::{Identity, Method};
use cabuya::peers::PeerStore;
use guacara_api::{Caller, ItemInfo, LockState, Looked, Looking, Outcome, Read, Reading};
use guacara_browser::pairings::Pairings;
use guacara_browser::{Host, Service, Standing, Subject, Vaults, door};

use crate::model::{Asked, BrowserQuestion, Browsers, PairedBrowser};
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
    fn read(&self) -> RwLockReadGuard<'_, Opened> {
        self.0.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asked before every use: the library would otherwise unlock a vault whose password another one keeps.
    fn is_open(opened: &Opened, vault: &str) -> bool {
        opened
            .guacara
            .state(vault, &caller())
            .is_ok_and(|lock| lock.state == LockState::Unlocked)
    }
}

impl Vaults for Shared {
    fn standing(&self) -> Standing {
        let mut standing = Standing::default();
        for info in self.read().guacara.instances(&caller()) {
            match info.state {
                Some(LockState::Unlocked) => standing.open += 1,
                Some(LockState::Locked) => standing.locked += 1,
                _ => {}
            }
        }
        standing
    }

    fn items(&self) -> Vec<(String, ItemInfo)> {
        let opened = self.read();
        let mut items = Vec::new();
        for info in opened.guacara.instances(&caller()) {
            if info.state != Some(LockState::Unlocked) {
                continue;
            }
            let mut after = None;
            for _ in 0..PAGES {
                let mut listing = guacara_api::Listing::default();
                listing.after.clone_from(&after);
                listing.limit = Some(PAGE);
                listing.caller = caller();
                let Ok(listed) = opened.guacara.list(&info.name, listing) else {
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
        let opened = self.read();
        if !Self::is_open(&opened, vault) {
            return Looked::not(Outcome::Locked, "the vault is not open");
        }
        let mut looking = Looking::default();
        item.clone_into(&mut looking.item);
        looking.caller = caller();
        opened
            .guacara
            .look(vault, looking)
            .unwrap_or_else(|error| Looked::not(Outcome::Unavailable, error.to_string()))
    }

    fn read(&self, vault: &str, item: &str, fields: Vec<String>) -> Read {
        let opened = self.read();
        if !Self::is_open(&opened, vault) {
            return Read::not(Outcome::Locked, "the vault is not open");
        }
        let mut reading = Reading::default();
        reading.item = item.to_owned();
        reading.fields = fields;
        reading.caller = caller();
        reading.caller.purpose = Some("fill a login in a web page".to_owned());
        opened
            .guacara
            .read(vault, reading)
            .unwrap_or_else(|error| Read::not(Outcome::Unavailable, error.to_string()))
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
        let identity = Identity::open_or_create(&self.folder.join("app.key"), Method::Noise)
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
        _ => blank,
    }
}
