//! `guacara look <reference>`.

use clap::Args as ClapArgs;
use guacara_api::guatiao::ToValue;
use guacara_api::{Looking, Reference};

use super::output::{ItemOut, item_lines, print};
use super::{Context, DONE, Run, status_of, word};

/// One item as it stands, without any value.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// `secret:<instance>/<item>`; a field in it is ignored.
    reference: Reference,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    outcome: String,
    why: Option<String>,
    item: Option<ItemOut>,
    matches: Vec<String>,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let mut looking = Looking::default();
    args.reference.item().clone_into(&mut looking.item);
    looking.caller = context.caller.clone();
    let looked = context.guacara.look(args.reference.instance(), looking)?;
    if !looked.outcome.is_done() {
        context.why(&looked.outcome, looked.why.as_deref(), looked.needs_person);
    }
    let out = Out {
        outcome: word(&looked.outcome).to_owned(),
        why: looked.why.clone(),
        item: looked.item.as_ref().map(ItemOut::from),
        matches: looked.matches,
    };
    print(context, &out, |w| {
        match &out.item {
            Some(item) => item_lines(item, w, "")?,
            None => writeln!(w, "{}", out.outcome)?,
        }
        for id in &out.matches {
            writeln!(w, "match: {id}")?;
        }
        Ok(())
    })?;
    Ok(if looked.outcome.is_done() {
        DONE
    } else {
        status_of(&looked.outcome)
    })
}
