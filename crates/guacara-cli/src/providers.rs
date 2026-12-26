//! `guacara providers`.

use clap::Args as ClapArgs;
use guacara_api::guatiao::ToValue;

use super::output::print;
use super::{Context, DONE, Run};

/// Lists the providers on offer.
#[derive(Debug, ClapArgs)]
pub struct Args {}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct One {
    id: String,
    name: String,
    version: String,
    library: Option<String>,
    available: bool,
    why: Option<String>,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    providers: Vec<One>,
}

pub(crate) fn run(context: &mut Context<'_>, _args: Args) -> Run {
    let providers = context
        .guacara
        .providers()
        .into_iter()
        .map(|p| One {
            id: p.id,
            name: p.name,
            version: p.version,
            library: p.library,
            available: p.available,
            why: p.why,
        })
        .collect();
    let out = Out { providers };
    print(context, &out, |w| {
        for p in &out.providers {
            write!(w, "{}  {}", p.id, p.name)?;
            if !p.version.is_empty() {
                write!(w, " {}", p.version)?;
            }
            match (&p.available, &p.why) {
                (true, _) => writeln!(w)?,
                (false, why) => writeln!(
                    w,
                    "  unavailable{}",
                    why.as_deref().map(|w| format!(": {w}")).unwrap_or_default()
                )?,
            }
        }
        Ok(())
    })?;
    Ok(DONE)
}
