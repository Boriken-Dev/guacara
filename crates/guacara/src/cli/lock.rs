//! `guacara lock <instance>`.

use clap::Args as ClapArgs;
use guacara_api::guatiao::ToValue;

use super::instances::state_word;
use super::output::print;
use super::{Context, DONE, Run};

/// Locks an instance, and forgets what the cache held of it.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The instance.
    instance: String,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    instance: String,
    state: String,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let lock = context.guacara.lock(&args.instance, &context.caller)?;
    let out = Out {
        instance: args.instance,
        state: state_word(&lock.state).to_owned(),
    };
    print(context, &out, |w| {
        writeln!(w, "{}  {}", out.instance, out.state)
    })?;
    Ok(DONE)
}
