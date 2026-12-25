//! What commands print: one model per result, written as lines or as JSON, and never a value.

use std::io::Write;

use guacara_api::guatiao::ToValue;
use guacara_api::{ItemInfo, Outcome};
use guatiao_serde::Presentation;

use super::{Context, Fail, Format, word};

/// Writes `model` as pretty JSON, or calls `text` for the lines of a person.
pub(crate) fn print<T: ToValue>(
    context: &mut Context<'_>,
    model: &T,
    text: impl FnOnce(&mut dyn Write) -> std::io::Result<()>,
) -> Result<(), Fail> {
    match context.format {
        Format::Text => text(&mut *context.out)?,
        Format::Json => {
            let value = model
                .to_value()
                .map_err(|_| Fail::new(super::FAILED, "the result could not be written"))?;
            let json = guatiao_serde::text::json::to_string_pretty(&value, Presentation::new())
                .map_err(|_| Fail::new(super::FAILED, "the result could not be written as JSON"))?;
            writeln!(context.out, "{json}")?;
        }
    }
    Ok(())
}

/// A field's description: its name and kind, never its value.
#[derive(ToValue, Debug)]
#[map(crate = ::guacara_api::guatiao)]
pub(crate) struct FieldOut {
    pub(crate) name: String,
    pub(crate) kind: Option<String>,
    pub(crate) public: bool,
    pub(crate) main: bool,
}

/// An action open on an item.
#[derive(ToValue, Debug)]
#[map(crate = ::guacara_api::guatiao)]
pub(crate) struct ActionOut {
    pub(crate) name: String,
    pub(crate) title: Option<String>,
    pub(crate) needs_approval: bool,
}

/// An item as it stands.
#[derive(ToValue, Debug)]
#[map(crate = ::guacara_api::guatiao)]
pub(crate) struct ItemOut {
    pub(crate) id: String,
    pub(crate) title: Option<String>,
    pub(crate) kind: String,
    pub(crate) fields: Vec<FieldOut>,
    pub(crate) hosts: Vec<String>,
    pub(crate) revision: Option<String>,
    pub(crate) status: Option<String>,
    pub(crate) status_ends_in: Option<u64>,
    pub(crate) actions: Vec<ActionOut>,
}

impl From<&ItemInfo> for ItemOut {
    fn from(item: &ItemInfo) -> Self {
        Self {
            id: item.id.clone(),
            title: item.title.clone(),
            kind: item.kind.clone(),
            fields: item
                .fields
                .iter()
                .map(|f| FieldOut {
                    name: f.name.clone(),
                    kind: Some(f.kind.clone()),
                    public: f.public,
                    main: f.main,
                })
                .collect(),
            hosts: item.hosts.clone(),
            revision: item.revision.clone(),
            status: item.status.clone(),
            status_ends_in: item.status_ends_in,
            actions: item
                .actions
                .iter()
                .map(|a| ActionOut {
                    name: a.name.clone(),
                    title: a.title.clone(),
                    needs_approval: a.needs_approval,
                })
                .collect(),
        }
    }
}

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
