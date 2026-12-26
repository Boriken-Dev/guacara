//! A socket or a pipe of one test's own.
#![allow(dead_code)]

use std::path::PathBuf;

/// A name for one test's own endpoint: a socket in a directory of its own, or a named pipe.
pub struct Endpoint {
    path: PathBuf,
}

impl Endpoint {
    pub fn new(name: &str) -> Self {
        let own = format!("guacara-test-{name}-{}", std::process::id());
        #[cfg(windows)]
        let path = PathBuf::from(format!(r"\\.\pipe\{own}"));
        #[cfg(not(windows))]
        let path = {
            use std::os::unix::fs::DirBuilderExt as _;
            // A socket's path is short: the target directory's may be too long for one.
            let dir = std::env::temp_dir().join(own);
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)
                .expect("a directory");
            dir.join("agent.sock")
        };
        Self { path }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        #[cfg(not(windows))]
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
