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
use guacara_browser::library::OpenVaults;
use guacara_browser::pairings::Pairings;
use guacara_browser::{Host, Service, Subject, door};

use crate::model::{Asked, BrowserQuestion, BrowserUpdate, Browsers, PairedBrowser};
use crate::provider::Opened;

/// Who every call for a browser is made for: apart from the window's own, and never attended, so that nothing a
/// browser asks can put a password prompt in front of the person.
pub const BROWSER_CALLER: &str = "guacara-browser";

/// The library's open vaults. It is held no longer than it takes to make a handle: a slow vault keeps the window from nothing.
fn vaults(library: &Arc<RwLock<Opened>>) -> OpenVaults {
    let library = Arc::clone(library);
    OpenVaults::new(BROWSER_CALLER, move || {
        let opened = library.read().unwrap_or_else(PoisonError::into_inner);
        opened.guacara.clone()
    })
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
        let service = Service::new(Arc::new(vaults(library)), peers, identity);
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
