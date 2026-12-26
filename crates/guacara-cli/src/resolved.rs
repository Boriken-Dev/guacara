//! What a command says when a secret it needed did not come.

use super::{Context, Fail, Run, status_of, word};
use guacara::inject::ResolveError;

/// Says on standard error which reference did not give a value, and ends with the status of its outcome. `what` is
/// what was not done because of it ("the program was not started").
pub(crate) fn report(context: &mut Context<'_>, error: ResolveError, what: &str) -> Run {
    match error {
        ResolveError::NotDone {
            reference,
            outcome,
            why,
            needs_person,
        } => {
            let mut line = format!("guacara: {reference} is {}", word(&outcome));
            if let Some(why) = &why {
                line.push_str(": ");
                line.push_str(why);
            }
            if needs_person {
                line.push_str(
                    " (a person is needed: run it on a terminal, or configure unlock_with)",
                );
            }
            let _ = writeln!(context.err, "{line}; {what}");
            Ok(status_of(&outcome))
        }
        ResolveError::Failed { reference, error } => {
            let mut fail = Fail::from(*error);
            fail.message = format!("{reference}: {}; {what}", fail.message);
            Err(fail)
        }
        ResolveError::Invalid(why) => Err(Fail::usage(why)),
        _ => Err(Fail::new(
            super::FAILED,
            format!("a secret did not come; {what}"),
        )),
    }
}
