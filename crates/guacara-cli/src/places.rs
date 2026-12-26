//! `guacara places <instance>`.

use clap::Args as ClapArgs;
use guacara_api::guatiao::ToValue;
use guacara_api::{Place, Placing};

use super::output::print;
use super::{Context, DONE, Run, place, status_of, word};
use guacara::view::PlaceOut;

/// The folders, collections and other places an instance keeps items in.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The instance.
    instance: String,
    /// Only the places beneath this one (`Work/Servers`; `\/` for a slash inside a name).
    #[arg(long, value_name = "PLACE", value_parser = place)]
    under: Option<Place>,
    /// Every place beneath, not only those directly in it.
    #[arg(long)]
    deep: bool,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    outcome: String,
    why: Option<String>,
    places: Vec<PlaceOut>,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let mut placing = Placing::new(context.caller.clone());
    placing.under.clone_from(&args.under);
    placing.deep = args.deep;
    let placed = context.guacara.places(&args.instance, placing)?;
    if !placed.outcome.is_done() {
        context.why(&placed.outcome, placed.why.as_deref(), placed.needs_person);
    }
    let out = Out {
        outcome: word(&placed.outcome).to_owned(),
        why: placed.why.clone(),
        places: placed.places.iter().map(PlaceOut::from).collect(),
    };
    let base = args.under.as_ref().map_or(0, |under| under.segments.len());
    print(context, &out, |w| {
        if !placed.outcome.is_done() {
            return writeln!(w, "{}", out.outcome);
        }
        // A tree: each place beneath the one it is in, by the depth below `--under`.
        for (info, shown) in placed.places.iter().zip(&out.places) {
            let depth = info.place.segments.len().saturating_sub(base + 1);
            let name = shown
                .title
                .clone()
                .or_else(|| info.place.name().map(str::to_owned))
                .unwrap_or_default();
            write!(w, "{}{name}", "  ".repeat(depth))?;
            if let Some(kind) = &shown.kind {
                write!(w, "  [{kind}]")?;
            }
            if let Some(items) = shown.items {
                write!(w, "  {items} {}", if items == 1 { "item" } else { "items" })?;
            }
            if !shown.writable {
                write!(w, "  read-only")?;
            }
            writeln!(w)?;
        }
        Ok(())
    })?;
    Ok(if placed.outcome.is_done() {
        DONE
    } else {
        status_of(&placed.outcome)
    })
}
