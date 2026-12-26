//! Which browsers the person paired, in one file of the app's: each one's public id, the name it gave and when. No key
//! and no secret, so the file says who may ask and lets nobody ask.

use alloc::borrow::ToOwned;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use cabuya::peers::{PeerRecord, PeerStore};
use guatiao::{FromValue, Schema, ToValue};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

use crate::message::LOGINS;
use crate::service::{NAME, PAIRED_AT, Paired};

/// The paired browsers in one file, read at every question: one removed counts at once.
#[derive(Debug)]
pub struct Pairings {
    path: PathBuf,
    writing: Mutex<()>,
}

/// The file.
#[derive(ToValue, FromValue, Schema, Debug, Default)]
struct Kept {
    browsers: Vec<KeptBrowser>,
}

#[derive(ToValue, FromValue, Schema, Debug)]
struct KeptBrowser {
    peer: String,
    name: String,
    paired_at: Option<u64>,
}

impl Pairings {
    /// The file at `path`, which need not exist yet.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            writing: Mutex::new(()),
        }
    }

    /// Every paired browser, the first paired first.
    ///
    /// # Errors
    ///
    /// When the file is there and cannot be read.
    pub fn all(&self) -> io::Result<Vec<Paired>> {
        let kept = self.read()?.browsers.into_iter();
        Ok(kept
            .map(|browser| Paired {
                peer: browser.peer,
                name: browser.name,
                paired_at: browser.paired_at,
            })
            .collect())
    }

    fn read(&self) -> io::Result<Kept> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Kept::default()),
            Err(error) => return Err(error),
        };
        json::from_str_as(&text, Presentation::new())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "it is not a list of browsers"))
    }

    fn change(&self, change: impl FnOnce(&mut Vec<KeptBrowser>)) -> io::Result<()> {
        let _turn = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let mut kept = self.read()?;
        change(&mut kept.browsers);
        let mut text = json::to_string_pretty_of(&kept, Presentation::new())
            .map_err(|error| io::Error::other(error.to_string()))?;
        text.push('\n');
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let unfinished = beside(&self.path);
        fs::write(&unfinished, text)?;
        fs::rename(&unfinished, &self.path)
    }
}

fn beside(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".new");
    name.into()
}

fn failed(what: &str, error: &io::Error) -> cabuya::Error {
    cabuya::Error::Identity(alloc::format!(
        "the paired browsers could not be {what}: {error}"
    ))
}

impl PeerStore for Pairings {
    fn get(&self, peer: &str) -> Result<Option<PeerRecord>, cabuya::Error> {
        let all = self.all().map_err(|error| failed("read", &error))?;
        Ok(all.into_iter().find(|each| each.peer == peer).map(|each| {
            let record = PeerRecord::new(&each.peer)
                .granting(LOGINS)
                .claiming(NAME, &each.name);
            match each.paired_at {
                Some(at) => record.claiming(PAIRED_AT, &at.to_string()),
                None => record,
            }
        }))
    }

    fn put(&self, record: &PeerRecord) -> Result<(), cabuya::Error> {
        let paired = Paired::from(record);
        self.change(|browsers| {
            browsers.retain(|each| each.peer != paired.peer);
            // A record that grants nothing is no pairing.
            if record.grants.contains(LOGINS) {
                browsers.push(KeptBrowser {
                    peer: paired.peer,
                    name: paired.name,
                    paired_at: paired.paired_at,
                });
            }
        })
        .map_err(|error| failed("kept", &error))
    }

    fn remove(&self, peer: &str) -> Result<(), cabuya::Error> {
        self.change(|browsers| browsers.retain(|each| each.peer != peer))
            .map_err(|error| failed("kept", &error))
    }
}
