//! `guacara unlock <instance>`.

use clap::Args as ClapArgs;
use guacara_api::{Outcome, Unlocking};

use super::output::{Ended, print};
use super::prompt::secret;
use super::{Context, Run, status_of};

/// Unlocks an instance. One that is already unlocked is left as it is and nothing is asked. One that takes a secret
/// gets it from standard input (when it is not a terminal) or a prompt that does not echo; one that takes none is
/// asked to have the system show its own window.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The instance.
    instance: String,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let lock = context.guacara.state(&args.instance, &context.caller)?;
    if lock.state.is_unlocked() {
        let out = Ended::new(&Outcome::Done, Some("already unlocked"));
        print(context, &out, |w| writeln!(w, "already unlocked"))?;
        return Ok(status_of(&Outcome::Done));
    }
    let mut unlocking = Unlocking::default();
    if lock.takes_secret {
        unlocking.secret = Some(secret(context, "secret")?);
    }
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
