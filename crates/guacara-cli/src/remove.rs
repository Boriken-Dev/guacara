//! `guacara remove <reference>`.

use clap::Args as ClapArgs;
use guacara_api::{Looking, Reference, Removing};

use super::output::{Ended, print};
use super::{Context, DONE, Fail, Run, status_of};

/// Removes an item. It needs `--yes`; `--dry-run` only says what would be removed.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// `secret:<instance>/<item>`; a field in it is ignored.
    reference: Reference,
    /// Remove it.
    #[arg(long)]
    yes: bool,
    /// Say what would be removed and remove nothing.
    #[arg(long)]
    dry_run: bool,
    /// Only if the item is at this revision.
    #[arg(long, value_name = "REVISION")]
    expect: Option<String>,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    if args.dry_run {
        let mut looking = Looking::default();
        args.reference.item().clone_into(&mut looking.item);
        looking.caller = context.caller.clone();
        let looked = context.guacara.look(args.reference.instance(), looking)?;
        if !looked.outcome.is_done() {
            context.why(&looked.outcome, looked.why.as_deref(), looked.needs_person);
            return Ok(status_of(&looked.outcome));
        }
        let mut out = Ended::new(
            &guacara_api::Outcome::Done,
            Some("dry run: nothing was removed"),
        );
        out.item = Some(args.reference.item().to_owned());
        print(context, &out, |w| {
            writeln!(w, "would remove {}", args.reference)
        })?;
        return Ok(DONE);
    }
    if !args.yes {
        return Err(Fail::usage(
            "removing needs --yes (or --dry-run to see what would go)",
        ));
    }
    let mut removing = Removing::default();
    args.reference.item().clone_into(&mut removing.item);
    removing.expect = args.expect;
    removing.caller = context.caller.clone();
    let removed = context
        .guacara
        .remove(args.reference.instance(), removing)?;
    if !removed.outcome.is_done() {
        context.why(
            &removed.outcome,
            removed.why.as_deref(),
            removed.needs_person,
        );
    }
    let mut out = Ended::new(&removed.outcome, removed.why.as_deref());
    out.item = Some(args.reference.item().to_owned());
    print(context, &out, |w| out.lines(w))?;
    Ok(status_of(&removed.outcome))
}
