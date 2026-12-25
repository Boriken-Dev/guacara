//! `guacara set <reference>`.

use clap::Args as ClapArgs;
use guacara_api::{Field, Reference, Writing};

use super::output::{Ended, print};
use super::prompt::secret;
use super::{Context, Run, status_of, word};

/// Keeps a value, read from standard input (when it is not a terminal) or a prompt that does not echo. Never from an
/// argument.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// `secret:<instance>/<item>#<field>`; with no field, the field is `password`.
    reference: Reference,
    /// Only if the item is at this revision.
    #[arg(long, value_name = "REVISION")]
    expect: Option<String>,
    /// Refuse when the item is already there.
    #[arg(long)]
    create_only: bool,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let value = secret(context, "value")?;
    let mut field = Field::new(args.reference.field().unwrap_or("password"), String::new());
    field.value = value;
    let mut writing = Writing::default();
    writing.item = Some(args.reference.item().to_owned());
    writing.fields = vec![field];
    writing.create_only = args.create_only;
    writing.expect = args.expect;
    writing.caller = context.caller.clone();
    let written = context.guacara.write(args.reference.instance(), writing)?;
    if !written.outcome.is_done() {
        context.why(
            &written.outcome,
            written.why.as_deref(),
            written.needs_person,
        );
    }
    let mut out = Ended::new(&written.outcome, written.why.as_deref());
    out.item = written.item;
    out.revision = written.revision;
    print(context, &out, |w| out.lines(w))?;
    debug_assert_eq!(word(&written.outcome), out.outcome);
    Ok(status_of(&written.outcome))
}
