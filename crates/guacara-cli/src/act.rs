//! `guacara act <reference-or-instance> <action>`.

use std::io::BufRead;

use clap::Args as ClapArgs;
use guacara_api::guatiao::{Map, ToValue};
use guacara_api::{Acting, Reference};

use super::output::{ItemOut, item_lines, print};
use super::{Context, Fail, Run, status_of, word};

/// Does an action of an item (`secret:<instance>/<item>`), or of an instance itself (`<instance>`).
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// An item's reference, or an instance's name.
    target: String,
    /// The action, as the item's or the instance's listing names it.
    action: String,
    /// What the action's form asks for, `key=value`. A value of `-` is read from standard input (one line) or a
    /// prompt that does not echo, so a secret is never an argument.
    #[arg(long = "input", value_name = "KEY=VALUE")]
    inputs: Vec<String>,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    outcome: String,
    why: Option<String>,
    item: Option<ItemOut>,
    needs_input: Vec<String>,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let (instance, item) = match args.target.parse::<Reference>() {
        Ok(reference) => (
            reference.instance().to_owned(),
            Some(reference.item().to_owned()),
        ),
        Err(_) if !args.target.starts_with("secret:") => (args.target.clone(), None),
        Err(error) => return Err(Fail::usage(format!("not a reference: {error}"))),
    };
    let new = if item.is_none() && args.inputs.iter().any(|pair| pair.ends_with("=-")) {
        let told = context.guacara.state(&instance, &context.caller)?;
        let action = told.actions.iter().find(|one| one.name == args.action);
        action
            .and_then(|action| action.form.as_ref())
            .map(new_passwords)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut input = Map::new();
    for pair in &args.inputs {
        let Some((key, value)) = pair.split_once('=') else {
            return Err(Fail::usage("--input takes key=value"));
        };
        if value == "-" {
            let secret = if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                if new.iter().any(|one| one == key) {
                    super::prompt::new_secret(context, key)?
                } else {
                    super::prompt::secret(context, key)?
                }
            } else {
                let mut line = String::new();
                std::io::stdin().lock().read_line(&mut line)?;
                guacara_api::guatiao::Secret::new(line.trim_end_matches(['\r', '\n']).to_owned())
            };
            input.set(key, secret.expose().as_str());
        } else {
            input.set(key, value);
        }
    }
    let mut acting = Acting::default();
    acting.item = item;
    acting.action = args.action;
    if !input.is_empty() {
        acting.input = Some(input.into());
    }
    acting.caller = context.caller.clone();
    let acted = context
        .guacara
        .act(&instance, acting, &context.caller.clone())?;
    if !acted.outcome.is_done() {
        context.why(&acted.outcome, acted.why.as_deref(), acted.needs_person);
    }
    // The form a second step needs is described by its field names; the token and any lease are never printed.
    let needs_input = acted.form.as_ref().map(form_keys).unwrap_or_default();
    let out = Out {
        outcome: word(&acted.outcome).to_owned(),
        why: acted.why.clone(),
        item: acted.item.as_ref().map(ItemOut::from),
        needs_input,
    };
    print(context, &out, |w| {
        writeln!(w, "{}", out.outcome)?;
        if let Some(item) = &out.item {
            item_lines(item, w, "")?;
        }
        for key in &out.needs_input {
            writeln!(w, "needs input: {key}")?;
        }
        Ok(())
    })?;
    Ok(status_of(&acted.outcome))
}

/// The fields a form says take a new password (`format: new-password`), which a person types twice.
fn new_passwords(form: &guacara_api::guatiao::Value) -> Vec<String> {
    use guacara_api::guatiao::TryAsRef;
    let fields = TryAsRef::<Map>::try_as_ref(form)
        .and_then(|form| form.get("properties"))
        .and_then(TryAsRef::<Map>::try_as_ref);
    fields
        .into_iter()
        .flat_map(Map::iter)
        .filter(|field| {
            TryAsRef::<Map>::try_as_ref(field.value())
                .and_then(|field| field.get("format"))
                .and_then(TryAsRef::<str>::try_as_ref)
                == Some("new-password")
        })
        .map(|field| field.key().to_owned())
        .collect()
}

/// The names a form asks for: the keys of its `properties`.
fn form_keys(form: &guacara_api::guatiao::Value) -> Vec<String> {
    use guacara_api::guatiao::TryAsRef;
    TryAsRef::<Map>::try_as_ref(form)
        .and_then(|m| m.get("properties"))
        .and_then(|p| TryAsRef::<Map>::try_as_ref(p))
        .map(|p| p.keys().map(|k| k.to_string()).collect())
        .unwrap_or_default()
}
