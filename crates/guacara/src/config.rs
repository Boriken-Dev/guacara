//! The configuration file: TOML or JSON, found by the platform's convention or named by the caller.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anycfg::Formats;
use guacara_api::guatiao::schema::validate_map;
use guacara_api::guatiao::{FromValue, Schema, Value};
use guatiao_serde::Presentation;

use crate::error::Error;
use crate::settings::Settings;

/// The file's name below the platform's configuration directory.
pub const FILE_NAME: &str = "guacara.toml";

fn formats() -> &'static Formats<Value> {
    static FORMATS: OnceLock<Formats<Value>> = OnceLock::new();
    FORMATS.get_or_init(|| {
        let mut formats = Formats::new();
        let registered = guatiao_serde::anycfg::register(&mut formats, Presentation::new());
        assert!(registered.is_ok(), "the configuration formats register");
        formats
    })
}

fn config(why: impl Into<String>) -> Error {
    Error::Config { why: why.into() }
}

impl Settings {
    /// Where the person's configuration file is by default: `%APPDATA%\guacara.toml` on Windows,
    /// `$XDG_CONFIG_HOME/guacara.toml` (else `~/.config/guacara.toml`) elsewhere.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] when no home directory can be found.
    pub fn default_path() -> Result<PathBuf, Error> {
        anycfg::user_config_path(Some(Path::new(FILE_NAME)))
            .map_err(|_| config("no configuration directory found: name the file"))
    }

    /// Reads a configuration file: TOML (`.toml`), JSON (`.json`) or either named by a first line (`#!json`).
    /// The values are checked against [`Settings`]'s schema, and an unknown key is refused. A relative path in
    /// `libraries` or in `cache.file.path` is made relative to the file's directory.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] with the path and what was wrong, never a line's content.
    pub fn from_file(path: &Path) -> Result<Self, Error> {
        let shown = path.display();
        let bytes =
            std::fs::read(path).map_err(|error| config(format!("{shown}: {}", error.kind())))?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(FILE_NAME);
        let mut settings = Self::from_slice(&bytes, name).map_err(|error| match error {
            Error::Config { why } => config(format!("{shown}: {why}")),
            other => other,
        })?;
        if let Some(dir) = path.parent() {
            for library in &mut settings.libraries {
                if library.is_relative() {
                    *library = dir.join(&*library);
                }
            }
            if let Some(file) = &mut settings.cache.file
                && file.path.is_relative()
            {
                file.path = dir.join(&file.path);
            }
        }
        Ok(settings)
    }

    /// Reads configuration text held in memory; `name` says the format by its extension.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] naming the key or the position that was refused.
    pub fn from_slice(bytes: &[u8], name: &str) -> Result<Self, Error> {
        let value = formats()
            .from_slice(
                bytes,
                anycfg::Options::new().name(name).default_format("toml"),
            )
            .map_err(|error| config(error.to_string()))?;
        let schema =
            Self::schema().map_err(|_| config("the settings schema could not be built"))?;
        if let Some(reader) = guacara_api::guatiao::schema::SchemaRef::new(&schema) {
            validate_map(reader, &value).map_err(|error| config(error.to_string()))?;
        }
        Self::from_value(&value).map_err(|error| config(error.to_string()))
    }
}
