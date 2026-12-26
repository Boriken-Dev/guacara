//! `guacara copy <from> <to>`.

use clap::Args as ClapArgs;
use guacara_api::{Reference, Writing};

use super::output::{Ended, print};
use super::{Context, Run, status_of};
use guacara::inject::{FieldSpec, Source, build_fields};

/// Keeps a value another secret holds, reading one and writing the other inside this process: nothing is printed.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Where the value is read: `secret:<instance>/<item>#<field>`; with no field, the item's main field.
    from: Reference,
    /// Where it is kept: `secret:<instance>/<item>#<field>`. With no field, the field is the one `from` names, else
    /// `password`.
    to: Reference,
    /// Refuse when the destination item is already there.
    #[arg(long)]
    create_only: bool,
    /// Only if the destination item is at this revision.
    #[arg(long, value_name = "REVISION")]
    expect: Option<String>,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let name = args
        .to
        .field()
        .or_else(|| args.from.field())
        .unwrap_or("password")
        .to_owned();
    let specs = [FieldSpec {
        name,
        source: Source::Reference(args.from),
    }];
    let built = match build_fields(&context.guacara, &specs, &context.caller) {
        Ok(built) => built,
        Err(error) => return super::resolved::report(context, error, "nothing was copied"),
    };
    let mut writing = Writing::default();
    writing.item = Some(args.to.item().to_owned());
    writing.fields = built.fields;
    writing.create_only = args.create_only;
    writing.expect = args.expect;
    writing.caller = context.caller.clone();
    let written = context.guacara.write(args.to.instance(), writing)?;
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
    Ok(status_of(&written.outcome))
}
