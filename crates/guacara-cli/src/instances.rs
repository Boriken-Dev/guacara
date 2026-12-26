//! `guacara instances`.

use clap::Args as ClapArgs;
use guacara_api::LockState;
use guacara_api::guatiao::ToValue;

use super::output::print;
use super::{Context, DONE, Run};

/// Lists the configured instances. Never prompts, and never shows a setting.
#[derive(Debug, ClapArgs)]
pub struct Args {}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct One {
    name: String,
    provider: String,
    title: Option<String>,
    state: Option<String>,
    why: Option<String>,
    unlock_with: Option<String>,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    instances: Vec<One>,
}

pub(super) fn state_word(state: &LockState) -> &'static str {
    match state {
        LockState::Unlocked => "unlocked",
        LockState::Locked => "locked",
        _ => "unavailable",
    }
}

pub(crate) fn run(context: &mut Context<'_>, _args: Args) -> Run {
    let instances = context
        .guacara
        .instances(&context.caller)
        .into_iter()
        .map(|i| One {
            name: i.name,
            provider: i.provider,
            title: i.title,
            state: i.state.as_ref().map(|s| state_word(s).to_owned()),
            why: i.why,
            unlock_with: i.unlock_with,
        })
        .collect();
    let out = Out { instances };
    print(context, &out, |w| {
        for i in &out.instances {
            write!(w, "{}  {}", i.name, i.provider)?;
            if let Some(title) = &i.title {
                write!(w, "  {title}")?;
            }
            if let Some(state) = &i.state {
                write!(w, "  {state}")?;
            }
            if let Some(why) = &i.why {
                write!(w, "  ({why})")?;
            }
            writeln!(w)?;
        }
        Ok(())
    })?;
    Ok(DONE)
}
