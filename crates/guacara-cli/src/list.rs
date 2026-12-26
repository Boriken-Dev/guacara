//! `guacara list <instance>`.

use clap::Args as ClapArgs;
use guacara_api::guatiao::ToValue;
use guacara_api::{Listing, Place};

use super::output::{ItemOut, item_lines, print};
use super::{Context, DONE, Run, place, status_of};

/// The items an instance holds: names, kinds and states, never a value.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The instance.
    instance: String,
    /// Only items whose id, title, public user name or host holds this text.
    #[arg(long)]
    query: Option<String>,
    /// Only items for exactly this host name.
    #[arg(long)]
    host: Option<String>,
    /// Only items in this place (`Work/Servers`; `\/` for a slash inside a name); `/` alone is the top.
    #[arg(long, value_name = "PLACE", value_parser = place)]
    under: Option<Place>,
    /// With `--under`, also the items in every place beneath it.
    #[arg(long, requires = "under")]
    deep: bool,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    outcome: String,
    why: Option<String>,
    items: Vec<ItemOut>,
}

/// Pages are asked for until the provider has no more, to this many at most.
const PAGES: usize = 1000;

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let mut items = Vec::new();
    let mut after = None;
    for _ in 0..PAGES {
        let mut listing = Listing::default();
        listing.query.clone_from(&args.query);
        listing.host.clone_from(&args.host);
        listing.under.clone_from(&args.under);
        listing.deep = args.deep;
        listing.after = after.take();
        listing.caller = context.caller.clone();
        let listed = context.guacara.list(&args.instance, listing)?;
        if !listed.outcome.is_done() {
            context.why(&listed.outcome, listed.why.as_deref(), listed.needs_person);
            let out = Out {
                outcome: super::word(&listed.outcome).to_owned(),
                why: listed.why,
                items: Vec::new(),
            };
            print(context, &out, |_| Ok(()))?;
            return Ok(status_of(&listed.outcome));
        }
        items.extend(listed.items.iter().map(ItemOut::from));
        match listed.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let out = Out {
        outcome: "done".to_owned(),
        why: None,
        items,
    };
    print(context, &out, |w| {
        for item in &out.items {
            item_lines(item, w, "")?;
        }
        Ok(())
    })?;
    let _ = context.out.flush();
    Ok(DONE)
}
