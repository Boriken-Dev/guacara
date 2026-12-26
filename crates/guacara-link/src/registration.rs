//! Telling a browser which program to start for the extension: a manifest file and, on Windows, a key of the user's
//! registry that names it. Only this user's own places are written.

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use guatiao::{FromValue, Schema, ToValue};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

use crate::{EXTENSION, FIREFOX_EXTENSION, NATIVE_HOST};

/// A browser that can start the native host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Browser {
    /// Google Chrome.
    Chrome,
    /// Chromium.
    Chromium,
    /// Microsoft Edge.
    Edge,
    /// Mozilla Firefox.
    Firefox,
}

impl Browser {
    /// Every one.
    pub const ALL: [Self; 4] = [Self::Chrome, Self::Chromium, Self::Edge, Self::Firefox];

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Chrome => "Chrome",
            Self::Chromium => "Chromium",
            Self::Edge => "Edge",
            Self::Firefox => "Firefox",
        }
    }

    /// The key under the current user's that lists its native hosts.
    const fn key(self) -> &'static str {
        match self {
            Self::Chrome => r"Software\Google\Chrome\NativeMessagingHosts",
            Self::Chromium => r"Software\Chromium\NativeMessagingHosts",
            Self::Edge => r"Software\Microsoft\Edge\NativeMessagingHosts",
            Self::Firefox => r"Software\Mozilla\NativeMessagingHosts",
        }
    }

    /// Its own folder under the person's home, which is there once it has run, and the one in it for manifests.
    const fn folders(self, mac: bool) -> (&'static str, &'static str) {
        const CHROMIUM: &str = "NativeMessagingHosts";
        match (self, mac) {
            (Self::Chrome, true) => ("Library/Application Support/Google/Chrome", CHROMIUM),
            (Self::Chromium, true) => ("Library/Application Support/Chromium", CHROMIUM),
            (Self::Edge, true) => ("Library/Application Support/Microsoft Edge", CHROMIUM),
            (Self::Firefox, true) => ("Library/Application Support/Mozilla", CHROMIUM),
            (Self::Chrome, false) => (".config/google-chrome", CHROMIUM),
            (Self::Chromium, false) => (".config/chromium", CHROMIUM),
            (Self::Edge, false) => (".config/microsoft-edge", CHROMIUM),
            (Self::Firefox, false) => (".mozilla", "native-messaging-hosts"),
        }
    }
}

/// The part of the registry the browsers read, or a stand-in for it.
pub trait Registry {
    /// Sets a key's own value, making the key.
    ///
    /// # Errors
    ///
    /// When the system refuses.
    fn set(&self, key: &str, value: &str) -> io::Result<()>;

    /// A key's own value, if the key is there.
    ///
    /// # Errors
    ///
    /// When the system refuses.
    fn get(&self, key: &str) -> io::Result<Option<String>>;

    /// Removes a key. One that is not there is not a failure.
    ///
    /// # Errors
    ///
    /// When the system refuses.
    fn remove(&self, key: &str) -> io::Result<()>;
}

/// Where the browsers look.
pub enum Places {
    /// A registry whose keys name a manifest, and the folder the manifests are kept in.
    Registry {
        /// The current user's keys.
        registry: Box<dyn Registry>,
        /// The app's own folder.
        folder: PathBuf,
    },
    /// Folders under a home.
    Folders {
        /// The home.
        home: PathBuf,
        /// Whether they are where macOS keeps them.
        mac: bool,
    },
    /// One Chromium `--user-data-dir`, which it reads on Linux and macOS.
    Profile(PathBuf),
}

impl fmt::Debug for Places {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Registry { folder, .. } => f
                .debug_struct("Registry")
                .field("folder", folder)
                .finish_non_exhaustive(),
            Self::Folders { home, mac } => f
                .debug_struct("Folders")
                .field("home", home)
                .field("mac", mac)
                .finish(),
            Self::Profile(folder) => f.debug_tuple("Profile").field(folder).finish(),
        }
    }
}

/// A native host's manifest, in the browsers' own words.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
struct Manifest {
    name: String,
    description: String,
    path: String,
    #[map(rename = "type")]
    kind: String,
    allowed_origins: Option<Vec<String>>,
    allowed_extensions: Option<Vec<String>>,
}

/// One browser's registration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Registered {
    /// The browser; `None` for a profile folder.
    pub browser: Option<Browser>,
    /// The manifest's file.
    pub manifest: PathBuf,
    /// The program it names; `None` when the manifest cannot be read.
    pub program: Option<PathBuf>,
}

/// Whether `id` is one Chrome gives an extension.
#[must_use]
pub fn is_extension_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|byte| (b'a'..=b'p').contains(&byte))
}

fn refused(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why.into())
}

fn manifest(
    browser: Option<Browser>,
    program: &Path,
    extensions: &[String],
) -> io::Result<Manifest> {
    let path = program
        .to_str()
        .filter(|_| program.is_absolute())
        .ok_or_else(|| refused("the program's path is not one a browser can be given"))?;
    let firefox = browser == Some(Browser::Firefox);
    let origins = || {
        core::iter::once(EXTENSION)
            .chain(extensions.iter().map(String::as_str))
            .map(|id| format!("chrome-extension://{id}/"))
            .collect()
    };
    Ok(Manifest {
        name: NATIVE_HOST.to_owned(),
        description: "Connects Guácara's browser extension to the app on this computer".to_owned(),
        path: path.to_owned(),
        kind: "stdio".to_owned(),
        allowed_origins: (!firefox).then(origins),
        allowed_extensions: firefox.then(|| [FIREFOX_EXTENSION.to_owned()].into()),
    })
}

fn write(path: &Path, manifest: &Manifest) -> io::Result<()> {
    let mut text = json::to_string_pretty_of(manifest, Presentation::new())
        .map_err(|error| io::Error::other(error.to_string()))?;
    text.push('\n');
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, text)
}

fn read(path: &Path) -> Option<Manifest> {
    let text = fs::read_to_string(path).ok()?;
    json::from_str_as(&text, Presentation::new()).ok()
}

fn remove(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

impl Places {
    /// This user's own.
    ///
    /// # Errors
    ///
    /// When the system does not say where they are.
    pub fn of_this_user() -> io::Result<Self> {
        let folder = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, format!("{name} is not set"))
                })
        };
        #[cfg(windows)]
        {
            Ok(Self::Registry {
                registry: Box::new(CurrentUser),
                folder: folder("LOCALAPPDATA")?.join("guacara").join("native"),
            })
        }
        #[cfg(not(windows))]
        {
            Ok(Self::Folders {
                home: folder("HOME")?,
                mac: cfg!(target_os = "macos"),
            })
        }
    }

    /// The browsers and where each one's manifest is. With `named` empty, every one; of those, only the ones whose own
    /// folder is there with `present`, where the place has such folders.
    fn manifests(&self, named: &[Browser], present: bool) -> Vec<(Option<Browser>, PathBuf)> {
        let wanted = |browser: &Browser| named.is_empty() || named.contains(browser);
        let file = format!("{NATIVE_HOST}.json");
        match self {
            Self::Registry { folder, .. } => Browser::ALL
                .into_iter()
                .filter(wanted)
                .map(|browser| {
                    // Firefox's manifest has other keys than the rest's, so each has a file of its own.
                    let own = folder.join(browser.name().to_lowercase());
                    (Some(browser), own.join(&file))
                })
                .collect(),
            Self::Folders { home, mac } => Browser::ALL
                .into_iter()
                .filter(wanted)
                .filter_map(|browser| {
                    let (own, manifests) = browser.folders(*mac);
                    let own = home.join(own);
                    (!present || !named.is_empty() || own.is_dir())
                        .then(|| (Some(browser), own.join(manifests).join(&file)))
                })
                .collect(),
            Self::Profile(folder) => {
                [(None, folder.join("NativeMessagingHosts").join(&file))].into()
            }
        }
    }

    /// Registers `program` for the browsers `named`, or for every one with none named (on Linux and macOS, every one
    /// that has run here), and says what was written. `extensions` are ids besides [`EXTENSION`] that may start it.
    ///
    /// # Errors
    ///
    /// For an id that is none, a program that is not an absolute path, no browser to register with, and when a file or
    /// the registry refuses.
    pub fn install(
        &self,
        program: &Path,
        named: &[Browser],
        extensions: &[String],
    ) -> io::Result<Vec<Registered>> {
        if let Some(bad) = extensions.iter().find(|id| !is_extension_id(id)) {
            return Err(refused(format!(
                "{bad:?} is not an extension's id (32 letters from a to p)"
            )));
        }
        let manifests = self.manifests(named, true);
        if manifests.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no browser has run here yet: name one",
            ));
        }
        let mut written = Vec::new();
        for (browser, path) in manifests {
            write(&path, &manifest(browser, program, extensions)?)?;
            if let (Self::Registry { registry, .. }, Some(browser)) = (self, browser) {
                let text = path
                    .to_str()
                    .ok_or_else(|| refused("the manifest's path is not one the registry takes"))?;
                registry.set(&key(browser), text)?;
            }
            written.push(Registered {
                browser,
                manifest: path,
                program: Some(program.to_owned()),
            });
        }
        Ok(written)
    }

    /// Removes what [`install`](Self::install) wrote for the browsers `named`, or for every one with none named, and
    /// says which manifests were there.
    ///
    /// # Errors
    ///
    /// When a file or the registry refuses.
    pub fn uninstall(&self, named: &[Browser]) -> io::Result<Vec<PathBuf>> {
        let mut removed = Vec::new();
        for (browser, path) in self.manifests(named, false) {
            if let (Self::Registry { registry, .. }, Some(browser)) = (self, browser) {
                registry.remove(&key(browser))?;
            }
            if remove(&path)? {
                removed.push(path);
            }
        }
        Ok(removed)
    }

    /// Where the native host is registered now.
    ///
    /// # Errors
    ///
    /// When the registry refuses.
    pub fn status(&self, named: &[Browser]) -> io::Result<Vec<Registered>> {
        let mut found = Vec::new();
        for (browser, path) in self.manifests(named, false) {
            let manifest = match (self, browser) {
                (Self::Registry { registry, .. }, Some(browser)) => {
                    registry.get(&key(browser))?.map(PathBuf::from)
                }
                _ => path.is_file().then_some(path),
            };
            if let Some(manifest) = manifest {
                found.push(Registered {
                    browser,
                    program: read(&manifest).map(|manifest| manifest.path.into()),
                    manifest,
                });
            }
        }
        Ok(found)
    }
}

fn key(browser: Browser) -> String {
    format!(r"{}\{NATIVE_HOST}", browser.key())
}

/// The current user's registry.
#[cfg(windows)]
#[derive(Debug)]
struct CurrentUser;

#[cfg(windows)]
impl CurrentUser {
    /// What a call answers for a key that is not there: `HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)`.
    const NOT_FOUND: i32 = 0x8007_0002_u32.cast_signed();

    fn found<T>(result: windows_registry::Result<T>) -> io::Result<Option<T>> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.code().0 == Self::NOT_FOUND => Ok(None),
            Err(error) => Err(io::Error::other(error.to_string())),
        }
    }
}

#[cfg(windows)]
impl Registry for CurrentUser {
    fn set(&self, key: &str, value: &str) -> io::Result<()> {
        windows_registry::CURRENT_USER
            .create(key)
            .and_then(|key| key.set_string("", value))
            .map_err(|error| io::Error::other(error.to_string()))
    }

    fn get(&self, key: &str) -> io::Result<Option<String>> {
        let Some(key) = Self::found(windows_registry::CURRENT_USER.open(key))? else {
            return Ok(None);
        };
        Self::found(key.get_string(""))
    }

    fn remove(&self, key: &str) -> io::Result<()> {
        Self::found(windows_registry::CURRENT_USER.remove_tree(key)).map(drop)
    }
}
