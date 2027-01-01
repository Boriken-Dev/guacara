//! What providers keep from one start to the next ([`Host::keep`](guacara_api::Host::keep)): a file for each piece, in one folder.

use core::fmt::Write as _;
use core::sync::atomic::{AtomicU32, Ordering};
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use guacara_api::error::{bad_value, internal};
use guacara_api::guatiao::library::ProviderError;
use guacara_api::{Filed, Filing};
use zeroize::Zeroizing;

/// The most bytes one piece holds.
const MOST: usize = 64 * 1024;

/// One instance of a provider, as the names of its pieces begin: `<provider>.<instance>.`, with no other dot.
pub(crate) struct Scope(String);

impl Scope {
    pub(crate) fn new(provider: &str, instance: &str) -> Self {
        Self(format!("{}.{}.", plain(provider), plain(instance)))
    }

    /// The name the host knows a piece by.
    pub(crate) fn piece(&self, name: &str) -> Result<String, ProviderError> {
        let fits = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
        if name.is_empty() || name.len() > 64 || !name.bytes().all(fits) {
            return Err(bad_value("the name of what is kept is not a plain one"));
        }
        Ok(format!("{}{}", self.0, plain(name)))
    }
}

/// `text` as part of a file's name on every system, where letters of either case may be one: all but lower-case letters,
/// digits, `-` and `_` as `%` and two digits.
fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for byte in text.bytes() {
        if matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_') {
            plain.push(char::from(byte));
        } else {
            let _ = write!(plain, "%{byte:02x}");
        }
    }
    plain
}

/// The folder. It is made with the first piece.
pub(crate) struct Keeps {
    folder: PathBuf,
}

impl Keeps {
    pub(crate) fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Reads, replaces or forgets a piece, whose name [`Scope::piece`] gave. A fault is said in the log too, since a provider goes
    /// on without.
    pub(crate) fn keep(&self, piece: &Filing) -> Result<Filed, ProviderError> {
        let file = self.folder.join(&piece.name);
        let done = match &piece.content {
            None => read(&file).map(|held| Filed::holding(held.as_ref().map(|held| &held[..]))),
            Some(content) => {
                let content = content.expose().as_ref();
                if content.is_empty() {
                    gone(&file)
                } else if content.len() > MOST {
                    return Err(bad_value("what is to be kept is too long"));
                } else {
                    self.replace(&file, content)
                }
                .map(|()| Filed::default())
            }
        };
        done.map_err(|error| {
            tracing::warn!(
                folder = %self.folder.display(),
                "what a provider keeps could not be read or kept: {}", error.kind()
            );
            internal("what is kept for this provider could not be read or kept")
        })
    }

    fn replace(&self, file: &Path, content: &[u8]) -> io::Result<()> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        make_folder(&self.folder)?;
        // Another program may replace the same piece now: each writes a file of its own and the last one stays.
        let mut beside = file.as_os_str().to_owned();
        beside.push(format!(
            ".{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let beside = PathBuf::from(beside);
        let done = make_file(&beside)
            .and_then(|mut made| {
                made.write_all(content)?;
                made.sync_all()
            })
            .and_then(|()| fs::rename(&beside, file));
        if done.is_err() {
            let _ = fs::remove_file(&beside);
        }
        done
    }

    /// Removes every piece of an instance.
    pub(crate) fn drop_all(&self, scope: &Scope) {
        let Ok(files) = fs::read_dir(&self.folder) else {
            return;
        };
        for file in files.flatten() {
            let name = file.file_name();
            if name.to_str().is_some_and(|name| name.starts_with(&scope.0))
                && let Err(error) = gone(&file.path())
            {
                tracing::warn!(
                    folder = %self.folder.display(),
                    "what was kept for an instance that was removed is still there: {}", error.kind()
                );
            }
        }
    }
}

fn read(file: &Path) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
    let file = match fs::File::open(file) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    // Sized ahead, so that no part is left behind in memory that was outgrown.
    let mut held = Zeroizing::new(Vec::with_capacity(MOST + 1));
    file.take(MOST as u64 + 1).read_to_end(&mut held)?;
    if held.len() > MOST {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(Some(held))
}

fn gone(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn make_folder(folder: &Path) -> io::Result<()> {
    let mut make = fs::DirBuilder::new();
    make.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(folder)
}

fn make_file(file: &Path) -> io::Result<fs::File> {
    let mut make = OpenOptions::new();
    make.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut make, 0o600);
    make.open(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn keeps(name: &str) -> (Dir, Keeps) {
        let dir = std::env::temp_dir().join(format!("guacara-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        (Dir(dir.clone()), Keeps::new(dir.join("kept")))
    }

    fn held(keeps: &Keeps, name: &str) -> Option<Vec<u8>> {
        let filed = keeps.keep(&Filing::read(name)).unwrap();
        filed
            .content
            .map(|content| content.expose().as_ref().to_vec())
    }

    #[test]
    fn a_piece_is_kept_replaced_and_forgotten() {
        let (dir, keeps) = keeps("keeps");
        let name = Scope::new("store", "Work").piece("token").unwrap();
        assert_eq!(held(&keeps, &name), None);
        keeps.keep(&Filing::forget(&name)).unwrap();
        assert!(!dir.0.exists());
        for content in [b"one".as_slice(), b"another"] {
            keeps.keep(&Filing::write(&name, content)).unwrap();
            assert_eq!(held(&keeps, &name).as_deref(), Some(content));
        }
        assert_eq!(fs::read_dir(&keeps.folder).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&keeps.folder), 0o700);
            assert_eq!(mode(&keeps.folder.join(&name)), 0o600);
        }
        assert!(
            keeps
                .keep(&Filing::write(&name, &vec![0; MOST + 1]))
                .is_err()
        );
        assert_eq!(held(&keeps, &name).as_deref(), Some(b"another".as_slice()));
        keeps.keep(&Filing::forget(&name)).unwrap();
        assert_eq!(held(&keeps, &name), None);
    }

    #[test]
    fn an_instance_goes_with_its_pieces_and_no_others() {
        let (_dir, keeps) = keeps("keeps-drop");
        let scopes = [
            ("store", "a"),
            ("store", "A"),
            ("store", "a.b"),
            ("store.a", "b"),
            ("other", "a"),
        ];
        let name = |(provider, instance)| Scope::new(provider, instance).piece("token").unwrap();
        for scope in scopes {
            keeps
                .keep(&Filing::write(name(scope), scope.1.as_bytes()))
                .unwrap();
        }
        keeps.drop_all(&Scope::new("store", "a"));
        assert_eq!(held(&keeps, &name(scopes[0])), None);
        for scope in &scopes[1..] {
            assert_eq!(
                held(&keeps, &name(*scope)).as_deref(),
                Some(scope.1.as_bytes())
            );
        }
    }

    #[test]
    fn a_name_leads_to_no_other_place() {
        let scope = Scope::new("../up", "C:\\x/é");
        assert_eq!(scope.0, "%2e%2e%2fup.%43%3a%5cx%2f%c3%a9.");
        for name in ["", ".", "a.b", "a/b", "a\\b", "a b", &"a".repeat(65)] {
            assert!(scope.piece(name).is_err(), "{name:?}");
        }
        assert_ne!(scope.piece("A").unwrap(), scope.piece("a").unwrap());
    }
}
