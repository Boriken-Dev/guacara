//! `guacara state [instance]`.

use clap::Args as ClapArgs;
use guacara_api::guatiao::ToValue;

use super::instances::state_word;
use super::output::print;
use super::{Context, DONE, Fail, LOCKED, Run, UNAVAILABLE};
use guacara_api::LockState;

/// Whether an instance is locked and what it can do; every instance when none is named.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The instance.
    instance: Option<String>,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct One {
    instance: String,
    state: String,
    why: Option<String>,
    takes_secret: bool,
    locks_in: Option<u64>,
    actions: Vec<String>,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    instances: Vec<One>,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let named = args.instance.is_some();
    let names: Vec<String> = match args.instance {
        Some(name) => vec![name],
        None => context
            .guacara
            .instances(&context.caller)
            .into_iter()
            .map(|i| i.name)
            .collect(),
    };
    let mut instances = Vec::new();
    let mut status = DONE;
    for name in names {
        match context.guacara.state(&name, &context.caller) {
            Ok(lock) => {
                if lock.state == LockState::Locked {
                    status = status.max(LOCKED);
                } else if !lock.state.is_unlocked() {
                    status = status.max(UNAVAILABLE);
                }
                instances.push(One {
                    instance: name,
                    state: state_word(&lock.state).to_owned(),
                    why: lock.why,
                    takes_secret: lock.takes_secret,
                    locks_in: lock.locks_in,
                    actions: lock.actions.into_iter().map(|a| a.name).collect(),
                });
            }
            Err(error) if named => return Err(Fail::from(error)),
            Err(error) => {
                instances.push(One {
                    instance: name,
                    state: "unavailable".to_owned(),
                    why: Some(error.to_string()),
                    takes_secret: false,
                    locks_in: None,
                    actions: Vec::new(),
                });
                status = status.max(UNAVAILABLE);
            }
        }
    }
    let out = Out { instances };
    print(context, &out, |w| {
        for i in &out.instances {
            write!(w, "{}  {}", i.instance, i.state)?;
            if let Some(why) = &i.why {
                write!(w, "  ({why})")?;
            }
            if i.takes_secret {
                write!(w, "  takes a secret")?;
            }
            if let Some(n) = i.locks_in {
                write!(w, "  locks in {n}s")?;
            }
            writeln!(w)?;
            for action in &i.actions {
                writeln!(w, "  action {action}")?;
            }
        }
        Ok(())
    })?;
    Ok(status)
}
