//! `guacara cache state|unlock|lock|clear`: the cache's offline copy.
//!
//! Each run of `guacara` is its own process, and an open cache file stays open only for that run: `unlock` checks
//! the password (or the key) and makes the file when it is not there, and `lock` wipes what this run holds. A run
//! that reads secrets uses the file only when `cache.file.key` opens it, or asks for its password with `cache.file.ask`.

use clap::{Args as ClapArgs, Subcommand};
use guacara_api::Outcome;
use guacara_api::guatiao::ToValue;

use super::output::print;
use super::prompt::{new_secret, secret};
use super::{Context, DONE, Run, status_of};
use guacara::CacheState;

/// The cache's offline copy in a sealed file.
#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Whether the cache file is off, locked or open.
    State,
    /// Open the cache file with a password from standard input or a prompt that does not echo, making it when it
    /// is not there (the password is then asked twice); with --key, by the key cache.file.key names.
    Unlock(Opening),
    /// Wipe what the cache holds in this run and close the file.
    Lock,
    /// Forget every entry, in the file too: it is opened first, as unlock opens it.
    Clear(Opening),
}

#[derive(Debug, ClapArgs)]
struct Opening {
    /// Open it by the key cache.file.key names instead of a password.
    #[arg(long)]
    key: bool,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    state: String,
}

fn state_word(state: CacheState) -> &'static str {
    match state {
        CacheState::Off => "off",
        CacheState::Locked => "locked",
        _ => "open",
    }
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    match args.action {
        Action::State => {}
        Action::Unlock(opening) => {
            let opened = open(context, &opening)?;
            if opened != Outcome::Done {
                return Ok(status_of(&opened));
            }
        }
        Action::Lock => context.guacara.cache_lock(),
        Action::Clear(opening) => {
            if context.guacara.cache_state() == CacheState::Locked {
                let opened = open(context, &opening)?;
                if opened != Outcome::Done {
                    return Ok(status_of(&opened));
                }
            }
            context.guacara.cache_clear()?;
        }
    }
    let out = Out {
        state: state_word(context.guacara.cache_state()).to_owned(),
    };
    print(context, &out, |w| writeln!(w, "{}", out.state))?;
    Ok(DONE)
}

/// Opens the file with a password or its key; says why on standard error when it does not open.
fn open(context: &mut Context<'_>, opening: &Opening) -> Result<Outcome, super::Fail> {
    let opened = if opening.key {
        context.guacara.cache_unlock(None, &context.caller)?
    } else {
        let made = context.cache_file.as_ref().is_none_or(|file| file.exists());
        let password = if made {
            secret(context, "cache password")?
        } else {
            new_secret(context, "new cache password")?
        };
        context
            .guacara
            .cache_unlock(Some(&password), &context.caller)?
    };
    if opened != Outcome::Done {
        context.why(&opened, Some("it does not open the cache file"), false);
    }
    Ok(opened)
}
