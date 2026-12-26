//! Telling this user's browsers which program to start for the extension: the `guacara` command the app came with. It
//! is written only when the person asks for it.

use alloc::borrow::ToOwned;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::env::consts::EXE_SUFFIX;
use std::io;
use std::path::{Path, PathBuf};

use guacara_browser::registration::{Browser, Places, Registered};

use crate::model::{BrowserSetup, RegisteredBrowser};

/// The command the app came with, and where browsers look for what to start.
#[derive(Debug)]
pub(crate) struct Registering {
    command: Option<PathBuf>,
    /// One Chromium profile in place of this user's browsers.
    profile: Option<PathBuf>,
}

/// Where a build of the app has the command: the app's own program is named `guacara` as well.
fn beside_the_app() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    Some(
        program
            .parent()?
            .join("bin")
            .join(format!("guacara{EXE_SUFFIX}")),
    )
}

fn same(one: &Path, other: &Path) -> bool {
    match (one.canonicalize(), other.canonicalize()) {
        (Ok(one), Ok(other)) => one == other,
        _ => one == other,
    }
}

impl Registering {
    pub(crate) fn new(command: Option<String>, profile: Option<String>) -> Self {
        Self {
            command: command.map(PathBuf::from).or_else(beside_the_app),
            profile: profile.map(PathBuf::from),
        }
    }

    /// The command, when it is there.
    pub(crate) fn command(&self) -> Option<&Path> {
        self.command.as_deref().filter(|path| path.is_file())
    }

    fn places(&self) -> io::Result<Places> {
        match &self.profile {
            Some(folder) => Ok(Places::Profile(folder.clone())),
            None => Places::of_this_user(),
        }
    }

    fn row(&self, registered: Registered) -> RegisteredBrowser {
        let program = registered.program;
        RegisteredBrowser {
            browser: registered
                .browser
                .map_or("the profile", Browser::name)
                .to_owned(),
            works: program.as_ref().is_some_and(|path| path.is_file()),
            own: program
                .as_ref()
                .zip(self.command())
                .is_some_and(|(path, command)| same(path, command)),
            program: program.map(|path| path.display().to_string()),
        }
    }

    fn answer(&self, failed: Option<io::Error>) -> BrowserSetup {
        let found = self.places().and_then(|places| places.status(&[]));
        let (browsers, unread) = match found {
            Ok(found) => (found, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        BrowserSetup {
            command: self.command().map(|path| path.display().to_string()),
            browsers: browsers.into_iter().map(|each| self.row(each)).collect(),
            why: failed.or(unread).map(|error| error.to_string()),
        }
    }

    pub(crate) fn setup(&self) -> BrowserSetup {
        self.answer(None)
    }

    pub(crate) fn set_up(&self, on: bool) -> BrowserSetup {
        let done = self.places().and_then(|places| {
            if !on {
                return places.uninstall(&[]).map(drop);
            }
            let command = self.command().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "this copy of the app came without the guacara command",
                )
            })?;
            places.install(command, &[], &[]).map(drop)
        });
        self.answer(done.err())
    }
}
