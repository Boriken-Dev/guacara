//! What commands print: one model per result, written as lines or as JSON, and never a value.

use std::io::Write;

use guacara_api::Outcome;
use guacara_api::guatiao::ToValue;
use guatiao_serde::Presentation;

use super::{Context, Fail, Format, word};

/// Writes `model` as pretty JSON, or calls `text` for the lines of a person.
pub(crate) fn print<T: ToValue>(
    context: &mut Context<'_>,
    model: &T,
    text: impl FnOnce(&mut dyn Write) -> std::io::Result<()>,
) -> Result<(), Fail> {
    write(context.format, context.out, model, text)
}

/// [`print`], for a command that opens no vault.
pub(crate) fn write<T: ToValue>(
    format: Format,
    out: &mut dyn Write,
    model: &T,
    text: impl FnOnce(&mut dyn Write) -> std::io::Result<()>,
) -> Result<(), Fail> {
    match format {
        Format::Text => text(out)?,
        Format::Json => {
            let value = model
                .to_value()
                .map_err(|_| Fail::new(super::FAILED, "the result could not be written"))?;
            let json = guatiao_serde::text::json::to_string_pretty(&value, Presentation::new())
                .map_err(|_| Fail::new(super::FAILED, "the result could not be written as JSON"))?;
            writeln!(out, "{json}")?;
        }
    }
    Ok(())
}

pub(crate) use crate::view::{FieldOut, ItemOut};

impl ItemOut {
    pub(crate) fn lines(&self, out: &mut dyn Write, indent: &str) -> std::io::Result<()> {
        write!(out, "{indent}{}", self.id)?;
        if let Some(title) = &self.title {
            write!(out, "  {title}")?;
        }
        write!(out, "  [{}]", self.kind)?;
        if let Some(status) = &self.status {
            write!(out, "  status={status}")?;
            if let Some(ends) = self.status_ends_in {
                write!(out, " ({ends}s left)")?;
            }
        }
        writeln!(out)?;
        if !self.hosts.is_empty() {
            writeln!(out, "{indent}  hosts: {}", self.hosts.join(", "))?;
        }
        for place in &self.places {
            writeln!(out, "{indent}  place: {place}")?;
        }
        for field in &self.fields {
            writeln!(
                out,
                "{indent}  field {}{}{}",
                field.name,
                field
                    .kind
                    .as_deref()
                    .map(|k| format!(" ({k})"))
                    .unwrap_or_default(),
                if field.main { " main" } else { "" }
            )?;
        }
        if let Some(revision) = &self.revision {
            writeln!(out, "{indent}  revision: {revision}")?;
        }
        for action in &self.actions {
            writeln!(
                out,
                "{indent}  action {}{}",
                action.name,
                if action.needs_approval {
                    " (needs approval)"
                } else {
                    ""
                }
            )?;
        }
        Ok(())
    }
}

/// How a call that changes or asks something ended.
#[derive(ToValue, Debug)]
#[map(crate = ::guacara_api::guatiao)]
pub(crate) struct Ended {
    pub(crate) outcome: String,
    pub(crate) why: Option<String>,
    pub(crate) item: Option<String>,
    pub(crate) revision: Option<String>,
}

impl Ended {
    pub(crate) fn new(outcome: &Outcome, why: Option<&str>) -> Self {
        Self {
            outcome: word(outcome).to_owned(),
            why: why.map(str::to_owned),
            item: None,
            revision: None,
        }
    }

    pub(crate) fn lines(&self, out: &mut dyn Write) -> std::io::Result<()> {
        writeln!(out, "{}", self.outcome)?;
        if let Some(item) = &self.item {
            writeln!(out, "item: {item}")?;
        }
        if let Some(revision) = &self.revision {
            writeln!(out, "revision: {revision}")?;
        }
        Ok(())
    }
}
