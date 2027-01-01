//! The `guacara` command line: arguments, one module per subcommand, and the mapping from what the library answered
//! to an exit status. Only this module prints; the binary only parses and exits.
//!
//! Results go to standard output and diagnostics to standard error. A secret is read from standard input when it is
//! not a terminal, else from a prompt that does not echo, and is never an argument. `--format json` never holds a
//! value, and neither does anything else, unless `get --show` is given.

#![forbid(unsafe_code)]

extern crate alloc;

mod act;
mod cache;
mod clients;
mod copy;
mod get;
mod instances;
mod list;
mod lock;
mod look;
mod mcp;
mod native;
mod output;
mod peers;
mod places;
mod prompt;
mod providers;
mod remove;
mod resolved;
mod run;
mod serve;
mod set;
mod ssh_agent;
mod state;
mod unlock;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand, ValueEnum};

use guacara::{Error, Guacara, Settings};
use guacara_api::{Caller, Outcome};
pub use guacara_browser::relay::started_by_browser;

/// Exit status: done.
pub const DONE: u8 = 0;
/// Exit status: it failed.
pub const FAILED: u8 = 1;
/// Exit status: the invocation was wrong.
pub const USAGE: u8 = 2;
/// Exit status: the instance is locked and nobody could unlock it.
pub const LOCKED: u8 = 3;
/// Exit status: the item, field or instance is not there.
pub const MISSING: u8 = 4;
/// Exit status: waiting for somebody else, or more input is needed.
pub const WAITING: u8 = 5;
/// Exit status: refused.
pub const REFUSED: u8 = 6;
/// Exit status: the provider is unavailable here or unreachable now.
pub const UNAVAILABLE: u8 = 7;
/// Exit status: interrupted.
pub const INTERRUPTED: u8 = 130;

/// How long a command on a terminal waits for the person to answer a window of the system's.
const WINDOW: core::time::Duration = core::time::Duration::from_secs(120);

const AFTER_HELP: &str = "\
Environment variables:
  GUACARA_CONFIG  the configuration file (the --config flag)
  GUACARA_LOG     the log filter of the diagnostics on standard error (default: warn)

Exit statuses:
  0 done   1 failed   2 wrong invocation   3 locked   4 missing
  5 waiting or needs input   6 refused   7 unavailable or unreachable   130 interrupted

A secret is read from standard input when it is not a terminal, else from a prompt that does not echo; it is never
an argument. A reference is secret:<instance>/<item>#<field>; with no field it names the item's main field.";

/// The command line.
#[derive(Debug, Parser)]
#[command(name = "guacara", version, about = "Obtain secrets from many providers", after_help = AFTER_HELP)]
pub struct Cli {
    /// The configuration file. Without it, `guacara/guacara.cfg` in the platform's configuration directory. Its first line may
    /// name its format (`#!json`); without one it is TOML.
    #[arg(long, global = true, env = "GUACARA_CONFIG", value_name = "PATH")]
    pub config: Option<PathBuf>,
    /// How results are written. `json` never holds a value unless `get --show` asks for one.
    #[arg(long, global = true, value_enum, default_value_t = Format::Text)]
    pub format: Format,
    /// Who is asking, as the providers are told (default: guacara).
    #[arg(long, global = true, value_name = "NAME")]
    pub who: Option<String>,
    /// Never prompt, even on a terminal: a locked instance answers locked.
    #[arg(long, global = true)]
    pub no_prompt: bool,
    /// What to do.
    #[command(subcommand)]
    pub command: Command,
}

/// How results are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// Lines for a person.
    Text,
    /// One JSON document on standard output.
    Json,
}

/// The subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// The providers on offer, and whether each can run here.
    Providers(providers::Args),
    /// The configured instances and whether each is locked.
    Instances(instances::Args),
    /// Whether an instance is locked and what it can do; every instance when none is named.
    State(state::Args),
    /// The items an instance holds: names, kinds and states, never a value.
    List(list::Args),
    /// One item as it stands, without any value.
    Look(look::Args),
    /// The folders, collections and other places an instance keeps items in.
    Places(places::Args),
    /// An item's fields: names and revision, and the value only with --show.
    Get(get::Args),
    /// Keep an item: values from standard input or a prompt that does not echo, a variable, a file, or generated.
    Set(set::Args),
    /// Keep a value another secret holds, reading one and writing the other inside this process.
    Copy(copy::Args),
    /// Remove an item.
    Remove(remove::Args),
    /// Run a program with secrets in its environment, on its input or in a file, without reading them.
    Run(run::Args),
    /// Do an action of an item, or of an instance.
    Act(act::Args),
    /// Unlock an instance with a secret from standard input or a prompt that does not echo.
    Unlock(unlock::Args),
    /// Lock an instance.
    Lock(lock::Args),
    /// The cache's offline copy: whether it is open, and open, lock or clear it.
    Cache(cache::Args),
    /// Serve the keys the settings name to `ssh`, `git` and `ssh-add -l`, as an SSH agent.
    SshAgent(ssh_agent::Args),
    /// Let paired machines use the keys and secrets the settings grant them.
    Serve(serve::Args),
    /// The paired machines: list, pair, remove.
    Peers(peers::Args),
    /// The programs that ask over HTTP with a key of their own: list, add, remove.
    Clients(clients::Args),
    /// Serve tools to an agent over standard input and output (the Model Context Protocol).
    Mcp(mcp::Args),
    /// Register this program with the browsers of this user, for the extension that fills logins from the desktop app.
    Native(native::Args),
    /// Relay between the browser's extension and the desktop app over standard input and output; a browser starts it.
    NativeHost,
}

/// A failure: what to say on standard error and the status to end with.
#[derive(Debug)]
pub(crate) struct Fail {
    pub(crate) status: u8,
    pub(crate) message: String,
}

impl Fail {
    pub(crate) fn new(status: u8, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    pub(crate) fn usage(message: impl Into<String>) -> Self {
        Self::new(USAGE, message)
    }
}

impl From<Error> for Fail {
    fn from(error: Error) -> Self {
        let status = match &error {
            Error::UnknownInstance { .. } => USAGE,
            Error::NoField { .. } => MISSING,
            Error::ProviderUnavailable { .. } => UNAVAILABLE,
            Error::NotGiven { .. } => LOCKED,
            _ => FAILED,
        };
        Self::new(status, error.to_string())
    }
}

impl From<std::io::Error> for Fail {
    fn from(error: std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::Interrupted {
            Self::new(INTERRUPTED, "interrupted")
        } else {
            Self::new(FAILED, format!("input or output failed: {}", error.kind()))
        }
    }
}

pub(crate) type Run = Result<u8, Fail>;

/// The status an answer's outcome ends the command with.
#[must_use]
pub fn status_of(outcome: &Outcome) -> u8 {
    match outcome {
        Outcome::Done => DONE,
        Outcome::Missing => MISSING,
        Outcome::Locked => LOCKED,
        Outcome::Unavailable | Outcome::Unreachable => UNAVAILABLE,
        Outcome::Waiting | Outcome::NeedsInput => WAITING,
        Outcome::Refused | Outcome::Sealed => REFUSED,
        _ => FAILED,
    }
}

/// The word an outcome is written as.
/// Whether `name` names a machine or a program in the configuration file.
pub(crate) fn is_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// The settings in the file as it is now, the defaults when there is none.
pub(crate) fn current(path: &Path) -> Result<Settings, Fail> {
    if path.exists() {
        Ok(Settings::from_file(path)?)
    } else {
        Ok(Settings::default())
    }
}

pub(crate) fn word(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Done => "done",
        Outcome::Missing => "missing",
        Outcome::Locked => "locked",
        Outcome::Unavailable => "unavailable",
        Outcome::Unreachable => "unreachable",
        Outcome::Waiting => "waiting",
        Outcome::Refused => "refused",
        Outcome::Conflict => "conflict",
        Outcome::NeedsInput => "needs_input",
        Outcome::Ambiguous => "ambiguous",
        Outcome::Unsupported => "unsupported",
        Outcome::Sealed => "sealed",
        _ => "unknown",
    }
}

/// A place as people write it on the command line: `Work/Servers`, `\/` for a slash inside a name, `/` the top.
pub(crate) fn place(text: &str) -> Result<guacara_api::Place, String> {
    Ok(guacara_api::Place::parse(text))
}

/// What every command works with.
pub(crate) struct Context<'a> {
    pub(crate) guacara: Arc<Guacara>,
    /// The configuration file, whether or not it is there.
    pub(crate) config: PathBuf,
    pub(crate) format: Format,
    pub(crate) caller: Caller,
    pub(crate) prompting: bool,
    pub(crate) agents: guacara::AgentSettings,
    /// The cache's offline copy, whether it is there or not.
    pub(crate) cache_file: Option<PathBuf>,
    pub(crate) ssh_agent: guacara::SshAgentSettings,
    pub(crate) peers: alloc::collections::BTreeMap<String, guacara::PeerSettings>,
    pub(crate) serve: guacara::ServeSettings,
    pub(crate) interrupted: Arc<AtomicBool>,
    pub(crate) out: &'a mut dyn Write,
    pub(crate) err: &'a mut dyn Write,
}

impl Context<'_> {
    /// Raises the interrupted flag on an interrupt or a termination, for a command that serves until it is stopped, and
    /// ends the process a moment later: a thread that waits on a prompt cannot be woken.
    pub(crate) fn stop_on_interrupt(&self) {
        let flag = Arc::clone(&self.interrupted);
        let _ = ctrlc::set_handler(move || {
            flag.store(true, Ordering::SeqCst);
            std::thread::spawn(|| {
                std::thread::sleep(core::time::Duration::from_secs(1));
                std::process::exit(i32::from(INTERRUPTED));
            });
        });
    }

    /// Says why an answer is not done, on standard error: one line.
    pub(crate) fn why(&mut self, outcome: &Outcome, why: Option<&str>, needs_person: bool) {
        let mut line = format!("guacara: {}", word(outcome));
        if let Some(why) = why {
            line.push_str(": ");
            line.push_str(why);
        }
        if needs_person {
            line.push_str(" (a person is needed: run it on a terminal, or configure unlock_with)");
        }
        let _ = writeln!(self.err, "{line}");
    }
}

/// Runs a parsed command line, writing results to `out` and diagnostics to `err`, and answers the exit status.
pub fn run(cli: Cli, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    match cli.command {
        Command::Native(args) => {
            return native::run(args, cli.format, out).unwrap_or_else(|fail| finish(err, &fail));
        }
        Command::NativeHost => return native_host(),
        _ => {}
    }
    let interrupted = Arc::new(AtomicBool::new(false));
    // The tool server never prompts: its standard input is the protocol.
    let prompting = !cli.no_prompt
        && !matches!(cli.command, Command::Mcp(_))
        && std::io::stdin().is_terminal()
        && std::io::stderr().is_terminal();
    let (config, settings) = match settings(cli.config.as_deref()) {
        Ok(found) => found,
        Err(fail) => return finish(err, &fail),
    };
    let agents = settings.agents.clone();
    let cache_file = settings.cache.file.as_ref().map(|file| file.path.clone());
    let ssh_agent = settings.ssh_agent.clone();
    let (peers, serve) = (settings.peers.clone(), settings.serve.clone());
    let mut builder = Guacara::builder()
        .libraries(guacara_providers::all())
        .installation(config.with_extension("installation"))
        .keeps(config.with_extension("kept"))
        .settings(settings);
    // What the app gives this program is not given on to those it serves.
    let serves = matches!(
        cli.command,
        Command::Serve(_) | Command::SshAgent(_) | Command::Mcp(_)
    );
    if !serves {
        builder = builder.shares(config.with_extension("program.pem"));
    }
    if prompting {
        builder = builder.asker(prompt::Terminal::new(Arc::clone(&interrupted)));
        // One that serves would hold up whoever asks it.
        if !serves {
            builder = builder.waits_for_window(WINDOW, |instance| {
                let _ = writeln!(
                    std::io::stderr(),
                    "guacara: answer the system's window to unlock {instance:?} (Ctrl+C to stop waiting)"
                );
            });
        }
    }
    let guacara = match builder.build() {
        Ok(guacara) => guacara,
        Err(error) => return finish(err, &Fail::from(error)),
    };
    for line in &guacara.report().failed {
        tracing::warn!(source = %line.source, "a provider library failed to load: {}", line.what);
    }
    let mut caller = Caller::new(cli.who.unwrap_or_else(|| "guacara".to_owned()));
    caller.attended = prompting;
    let mut context = Context {
        guacara: Arc::new(guacara),
        config,
        format: cli.format,
        caller,
        prompting,
        agents,
        cache_file,
        ssh_agent,
        peers,
        serve,
        interrupted,
        out,
        err,
    };
    let result = match cli.command {
        Command::Providers(args) => providers::run(&mut context, args),
        Command::Instances(args) => instances::run(&mut context, args),
        Command::State(args) => state::run(&mut context, args),
        Command::List(args) => list::run(&mut context, args),
        Command::Look(args) => look::run(&mut context, args),
        Command::Places(args) => places::run(&mut context, args),
        Command::Get(args) => get::run(&mut context, args),
        Command::Set(args) => set::run(&mut context, args),
        Command::Copy(args) => copy::run(&mut context, args),
        Command::Remove(args) => remove::run(&mut context, args),
        Command::Run(args) => run::run(&mut context, args),
        Command::Act(args) => act::run(&mut context, args),
        Command::Unlock(args) => unlock::run(&mut context, args),
        Command::Lock(args) => lock::run(&mut context, args),
        Command::Cache(args) => cache::run(&mut context, args),
        Command::SshAgent(args) => ssh_agent::run(&mut context, args),
        Command::Serve(args) => serve::run(&mut context, args),
        Command::Peers(args) => peers::run(&mut context, args),
        Command::Clients(args) => clients::run(&mut context, args),
        Command::Mcp(args) => mcp::run(&mut context, args),
        Command::Native(_) | Command::NativeHost => {
            unreachable!("answered before a vault is opened")
        }
    };
    let interrupted = context.interrupted.load(Ordering::SeqCst);
    match result {
        _ if interrupted => INTERRUPTED,
        Ok(status) => status,
        Err(fail) => finish(context.err, &fail),
    }
}

/// Relays between the browser that started this process and the desktop app, until the browser is done with it. It owns
/// standard input and output, so the caller may not hold a lock on either.
#[must_use]
pub fn native_host() -> u8 {
    match guacara_browser::relay::native_host() {
        Ok(()) => DONE,
        Err(error) => {
            tracing::error!("the browser could not be served: {error}");
            FAILED
        }
    }
}

fn finish(err: &mut dyn Write, fail: &Fail) -> u8 {
    let _ = writeln!(err, "guacara: {}", fail.message);
    fail.status
}

/// The configuration and its file: the one named, else the platform's own when there is one, else none.
fn settings(named: Option<&std::path::Path>) -> Result<(PathBuf, Settings), Fail> {
    if let Some(path) = named {
        return Ok((path.to_owned(), Settings::from_file(path)?));
    }
    let path = Settings::default_path()?;
    if path.is_file() {
        let settings = Settings::from_file(&path)?;
        Ok((path, settings))
    } else {
        tracing::info!(path = %path.display(), "no configuration file: no instances are configured");
        Ok((path, Settings::default()))
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn the_definition_is_sound() {
        Cli::command().debug_assert();
    }

    #[test]
    fn a_secret_is_never_an_argument() {
        for args in [
            ["guacara", "set", "secret:v/x", "hunter2"].as_slice(),
            ["guacara", "unlock", "v", "hunter2"].as_slice(),
            ["guacara", "set", "secret:v/x", "--value", "hunter2"].as_slice(),
            ["guacara", "cache", "unlock", "hunter2"].as_slice(),
        ] {
            assert!(Cli::try_parse_from(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn the_global_flags_come_before_or_after_the_subcommand() {
        let cli =
            Cli::try_parse_from(["guacara", "--format", "json", "state", "--who", "me"]).unwrap();
        assert_eq!(cli.format, Format::Json);
        assert_eq!(cli.who.as_deref(), Some("me"));
    }

    #[test]
    fn a_reference_that_is_not_one_is_a_wrong_invocation() {
        let error = Cli::try_parse_from(["guacara", "get", "not-a-reference"]).unwrap_err();
        assert_eq!(error.exit_code(), 2);
    }

    #[test]
    fn outcomes_map_to_documented_statuses() {
        let cases = [
            (Outcome::Done, 0),
            (Outcome::Locked, 3),
            (Outcome::Missing, 4),
            (Outcome::Waiting, 5),
            (Outcome::NeedsInput, 5),
            (Outcome::Refused, 6),
            (Outcome::Unavailable, 7),
            (Outcome::Unreachable, 7),
            (Outcome::Conflict, 1),
            (Outcome::Ambiguous, 1),
        ];
        for (outcome, status) in cases {
            assert_eq!(status_of(&outcome), status, "{outcome:?}");
        }
    }
}
