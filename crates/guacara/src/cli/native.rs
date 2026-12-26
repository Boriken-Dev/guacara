//! `guacara native-host` and `guacara native install|uninstall|status`: the program a browser starts for the
//! extension, and telling the browsers of this user where it is. Neither opens a vault or reads the configuration.

use std::io::Write;
use std::path::PathBuf;

use clap::{Args as ClapArgs, Subcommand, ValueEnum};
use guacara_api::guatiao::ToValue;
use guacara_browser::registration::{Browser, Places, Registered};

use super::output::write;
use super::{DONE, FAILED, Fail, Format, MISSING, Run};

/// Registers this program with the browsers of this user.
#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Write the manifest that lets the extension start this program, for every browser or the ones named.
    Install {
        #[command(flatten)]
        whose: Whose,
        /// Another id the extension has, such as the one a store gave it. Can be repeated.
        #[arg(long, value_name = "ID")]
        extension: Vec<String>,
    },
    /// Remove what `install` wrote.
    Uninstall {
        #[command(flatten)]
        whose: Whose,
    },
    /// Where this program is registered now.
    Status {
        #[command(flatten)]
        whose: Whose,
    },
}

#[derive(Debug, ClapArgs)]
struct Whose {
    /// The browser; without it, every one. Can be repeated.
    #[arg(long, value_enum)]
    browser: Vec<Named>,
    /// A Chromium --user-data-dir of its own, in place of this user's browsers (Linux and macOS).
    #[arg(long, value_name = "DIR", conflicts_with = "browser")]
    profile: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Named {
    Chrome,
    Chromium,
    Edge,
    Firefox,
}

impl From<Named> for Browser {
    fn from(named: Named) -> Self {
        match named {
            Named::Chrome => Self::Chrome,
            Named::Chromium => Self::Chromium,
            Named::Edge => Self::Edge,
            Named::Firefox => Self::Firefox,
        }
    }
}

impl Whose {
    fn places(self) -> Result<(Places, Vec<Browser>), Fail> {
        let places = match self.profile {
            Some(folder) => Places::Profile(folder),
            None => Places::of_this_user()?,
        };
        Ok((places, self.browser.into_iter().map(Into::into).collect()))
    }
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    registered: Vec<Row>,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Row {
    browser: String,
    manifest: String,
    program: Option<String>,
    /// Whether the browser would start a program that is there.
    works: bool,
}

impl Row {
    fn of(registered: &Registered) -> Self {
        Self {
            browser: registered
                .browser
                .map_or("the profile", Browser::name)
                .to_owned(),
            manifest: registered.manifest.display().to_string(),
            program: registered
                .program
                .as_ref()
                .map(|path| path.display().to_string()),
            works: registered.program.as_ref().is_some_and(|p| p.is_file()),
        }
    }
}

fn failed(error: &std::io::Error) -> Fail {
    let status = if error.kind() == std::io::ErrorKind::InvalidInput {
        super::USAGE
    } else {
        FAILED
    };
    Fail::new(status, error.to_string())
}

/// Runs `guacara native ...`.
pub(crate) fn run(args: Args, format: Format, out: &mut dyn Write) -> Run {
    let (rows, done) = match args.command {
        Command::Install { whose, extension } => {
            let (places, named) = whose.places()?;
            let program = std::env::current_exe()?;
            let written = places
                .install(&program, &named, &extension)
                .map_err(|error| failed(&error))?;
            (written, "registered with")
        }
        Command::Uninstall { whose } => {
            let (places, named) = whose.places()?;
            let removed = places.uninstall(&named).map_err(|error| failed(&error))?;
            let paths: Vec<String> = removed.iter().map(|p| p.display().to_string()).collect();
            write(format, out, &paths, |w| {
                if paths.is_empty() {
                    writeln!(w, "nothing was registered")?;
                }
                paths
                    .iter()
                    .try_for_each(|path| writeln!(w, "removed {path}"))
            })?;
            return Ok(DONE);
        }
        Command::Status { whose } => {
            let (places, named) = whose.places()?;
            let found = places.status(&named).map_err(|error| failed(&error))?;
            (found, "")
        }
    };
    let status = if rows.is_empty() { MISSING } else { DONE };
    let model = Out {
        registered: rows.iter().map(Row::of).collect(),
    };
    write(format, out, &model, |w| {
        if model.registered.is_empty() {
            return writeln!(w, "not registered with any browser");
        }
        for row in &model.registered {
            if done.is_empty() {
                write!(w, "{}", row.browser)?;
            } else {
                write!(w, "{done} {}", row.browser)?;
            }
            writeln!(w, "\n  manifest: {}", row.manifest)?;
            let program = row.program.as_deref().unwrap_or("(cannot be read)");
            let missing = if row.works { "" } else { "  (not there)" };
            writeln!(w, "  program: {program}{missing}")?;
        }
        Ok(())
    })?;
    Ok(status)
}
