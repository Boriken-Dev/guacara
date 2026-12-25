//! `guacara unlock <instance>`.

use clap::Args as ClapArgs;
use guacara_api::Unlocking;

use super::output::{Ended, print};
use super::prompt::secret;
use super::{Context, Run, status_of};

/// Unlocks an instance with a secret from standard input (when it is not a terminal) or a prompt that does not echo.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The instance.
    instance: String,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let mut unlocking = Unlocking::default();
    unlocking.secret = Some(secret(context, "secret")?);
    unlocking.caller = context.caller.clone();
    let unlocked = context.guacara.unlock(&args.instance, unlocking)?;
    if !unlocked.outcome.is_done() {
        context.why(
            &unlocked.outcome,
            unlocked.why.as_deref(),
            unlocked.needs_person,
        );
    }
    let out = Ended::new(&unlocked.outcome, unlocked.why.as_deref());
    print(context, &out, |w| out.lines(w))?;
    Ok(status_of(&unlocked.outcome))
}
