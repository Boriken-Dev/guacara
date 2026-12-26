//! `guacara get <reference>`.

use clap::Args as ClapArgs;
use guacara_api::Reference;
use guacara_api::guatiao::{Secret, ToValue};

use super::output::{FieldOut, print};
use super::{Context, Fail, Format, Run, status_of, word};
use guacara::field_of;

/// An item's fields: names and revision, and the value only with `--show`.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// `secret:<instance>/<item>#<field>`; with no field, the item's main field.
    reference: Reference,
    /// Print the value, alone on standard output, so `$(guacara get --show secret:x/y#z)` works. With
    /// `--format json` the value is in the document.
    #[arg(long)]
    show: bool,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    reference: String,
    outcome: String,
    why: Option<String>,
    fields: Vec<FieldOut>,
    revision: Option<String>,
    expires_in: Option<u64>,
    value: Option<Secret<String>>,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let read = context.guacara.resolve(&args.reference, &context.caller)?;
    if !read.outcome.is_done() {
        context.why(&read.outcome, read.why.as_deref(), read.needs_person);
    }
    let shown = if args.show && read.outcome.is_done() {
        Some(field_of(&read, &args.reference)?.value.clone())
    } else {
        None
    };
    let text_only = shown.is_some() && context.format == Format::Text;
    let out = Out {
        reference: args.reference.to_string(),
        outcome: word(&read.outcome).to_owned(),
        why: read.why.clone(),
        fields: read
            .fields
            .iter()
            .map(|f| FieldOut {
                name: f.name.clone(),
                kind: f.kind.clone(),
                public: f.public,
                main: false,
            })
            .collect(),
        revision: read.revision.clone(),
        expires_in: read.expires_in,
        value: if context.format == Format::Json {
            shown.clone()
        } else {
            None
        },
    };
    if text_only {
        let value = shown.ok_or_else(|| Fail::new(1, "no value"))?;
        writeln!(context.out, "{}", value.expose())?;
        return Ok(0);
    }
    print(context, &out, |w| {
        writeln!(w, "{}", out.reference)?;
        writeln!(w, "state: {}", out.outcome)?;
        for field in &out.fields {
            writeln!(
                w,
                "field: {}{}",
                field.name,
                field
                    .kind
                    .as_deref()
                    .map(|k| format!(" ({k})"))
                    .unwrap_or_default()
            )?;
        }
        if let Some(revision) = &out.revision {
            writeln!(w, "revision: {revision}")?;
        }
        if let Some(seconds) = out.expires_in {
            writeln!(w, "expires in: {seconds}s")?;
        }
        Ok(())
    })?;
    Ok(status_of(&read.outcome))
}
