//! `guacara set <reference>`.

use clap::Args as ClapArgs;
use guacara_api::guatiao::{Secret, ToValue};
use guacara_api::{Place, Reference, Writing};

use super::output::print;
use super::prompt::secret;
use super::{Context, Fail, Run, place, status_of, word};
use guacara::inject::{FieldSpec, Source, build_fields};

/// Keeps an item. A value is read from standard input (when it is not a terminal) or a prompt that does not echo,
/// from the command's own environment (`--from-env`), from a file (`--from-file`), or made here (`--generate`);
/// never from an argument. Public text (a user name) may be an argument.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// `secret:<instance>/<item>#<field>`; with no field, the field is `password`. The field is the one the value on
    /// standard input is kept in.
    reference: Reference,
    /// Only if the item is at this revision.
    #[arg(long, value_name = "REVISION")]
    expect: Option<String>,
    /// Refuse when the item is already there.
    #[arg(long)]
    create_only: bool,
    /// The item's name for people.
    #[arg(long)]
    title: Option<String>,
    /// What the item is (`login`, `note`).
    #[arg(long)]
    kind: Option<String>,
    /// A host the item is for; repeat for several. They replace the ones it has.
    #[arg(long = "host", value_name = "HOST")]
    hosts: Vec<String>,
    /// A place the item sits in (`Work/Servers`; `\/` for a slash inside a name); repeat for several. They replace
    /// the ones it has.
    #[arg(long = "place", value_name = "PLACE", value_parser = place, conflicts_with = "no_place")]
    places: Vec<Place>,
    /// Take the item out of every place, to the top.
    #[arg(long)]
    no_place: bool,
    /// A field to take away from the item; repeat for several.
    #[arg(long = "drop", value_name = "FIELD")]
    drops: Vec<String>,
    /// Keep this field with a value from standard input or a prompt that does not echo (instead of the reference's).
    #[arg(long = "field", value_name = "NAME")]
    field: Option<String>,
    /// Keep the field `NAME` with the value of the environment variable `VAR` of this command, never an argument.
    #[arg(long = "from-env", value_name = "NAME=VAR", value_parser = pair)]
    from_env: Vec<(String, String)>,
    /// Keep the field `NAME` with the contents of the file `PATH` (one trailing newline dropped).
    #[arg(long = "from-file", value_name = "NAME=PATH", value_parser = pair)]
    from_file: Vec<(String, String)>,
    /// Keep the field `NAME` with a new random value of `LENGTH` characters (default 24), made here from the
    /// system's random source and not shown unless `--show` is given.
    #[arg(long = "generate", value_name = "NAME[=LENGTH]", value_parser = generated)]
    generate: Vec<(String, Option<usize>)>,
    /// What generated values are made of: `alnum` (the default), `alpha`, `lower`, `upper`, `digits`, `hex`,
    /// `symbols`, or the characters themselves.
    #[arg(long, value_name = "SET")]
    charset: Option<String>,
    /// Keep the field `NAME` as public text, which is not a secret.
    #[arg(long = "public", value_name = "NAME=VALUE", value_parser = pair)]
    public: Vec<(String, String)>,
    /// Print the values that were generated, once the item is kept.
    #[arg(long)]
    show: bool,
}

/// `NAME=TEXT` as two parts.
fn pair(text: &str) -> Result<(String, String), String> {
    let (name, rest) = text.split_once('=').ok_or("expected NAME=VALUE")?;
    if name.is_empty() {
        return Err("the field name is empty".to_owned());
    }
    Ok((name.to_owned(), rest.to_owned()))
}

/// `NAME` or `NAME=LENGTH`.
fn generated(text: &str) -> Result<(String, Option<usize>), String> {
    match text.split_once('=') {
        None if !text.is_empty() => Ok((text.to_owned(), None)),
        Some((name, length)) if !name.is_empty() => length
            .parse::<usize>()
            .map(|n| (name.to_owned(), Some(n)))
            .map_err(|_| "the length is not a number".to_owned()),
        _ => Err("the field name is empty".to_owned()),
    }
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    outcome: String,
    why: Option<String>,
    item: Option<String>,
    revision: Option<String>,
    generated: Vec<Made>,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Made {
    field: String,
    value: Secret<String>,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let mut specs = Vec::new();
    for (name, variable) in &args.from_env {
        let value = std::env::var(variable).map_err(|_| {
            Fail::usage(format!(
                "the environment variable {variable} is not set, or is not text"
            ))
        })?;
        specs.push(spec(name, Source::Value(Secret::new(value))));
    }
    for (name, path) in &args.from_file {
        let mut text = std::fs::read_to_string(path)
            .map_err(|error| Fail::usage(format!("{path} could not be read: {}", error.kind())))?;
        if text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        specs.push(spec(name, Source::Value(Secret::new(text))));
    }
    for (name, length) in &args.generate {
        specs.push(spec(
            name,
            Source::Generate {
                length: *length,
                charset: args.charset.clone(),
            },
        ));
    }
    for (name, text) in &args.public {
        specs.push(spec(name, Source::Public(text.clone())));
    }
    let only_item = !specs.is_empty()
        || args.title.is_some()
        || args.kind.is_some()
        || !args.hosts.is_empty()
        || !args.places.is_empty()
        || args.no_place
        || !args.drops.is_empty();
    if args.field.is_some() || !only_item {
        let name = args
            .field
            .clone()
            .or_else(|| args.reference.field().map(str::to_owned))
            .unwrap_or_else(|| "password".to_owned());
        let value = secret(context, "value")?;
        specs.push(spec(&name, Source::Value(value)));
    }
    let built = match build_fields(&context.guacara, &specs, &context.caller) {
        Ok(built) => built,
        Err(error) => return super::resolved::report(context, error, "nothing was kept"),
    };

    let mut writing = Writing::default();
    writing.item = Some(args.reference.item().to_owned());
    writing.title = args.title;
    writing.kind = args.kind;
    if !args.hosts.is_empty() {
        writing.hosts = Some(args.hosts);
    }
    let placing = !args.places.is_empty() || args.no_place;
    if placing {
        writing.places = Some(args.places);
    }
    writing.fields = built.fields;
    writing.drop = args.drops;
    writing.create_only = args.create_only;
    writing.expect = args.expect;
    writing.caller = context.caller.clone();
    let written = context.guacara.write(args.reference.instance(), writing)?;
    if !written.outcome.is_done() {
        context.why(
            &written.outcome,
            written.why.as_deref(),
            written.needs_person,
        );
    }
    if placing && written.outcome.is_done() && !writes_places(context, args.reference.instance()) {
        let _ = writeln!(
            context.err,
            "guacara: the instance keeps no places, so the item stays where it was"
        );
    }
    let shown = args.show && written.outcome.is_done();
    let out = Out {
        outcome: word(&written.outcome).to_owned(),
        why: written.why.clone(),
        item: written.item.clone(),
        revision: written.revision.clone(),
        generated: if shown {
            built
                .generated
                .iter()
                .map(|(field, value)| Made {
                    field: field.clone(),
                    value: value.clone(),
                })
                .collect()
        } else {
            Vec::new()
        },
    };
    print(context, &out, |w| {
        // What was generated is what the caller asked to see: it is all that is printed, so `$(...)` takes it.
        match out.generated.as_slice() {
            [] => {
                writeln!(w, "{}", out.outcome)?;
                if let Some(item) = &out.item {
                    writeln!(w, "item: {item}")?;
                }
                if let Some(revision) = &out.revision {
                    writeln!(w, "revision: {revision}")?;
                }
            }
            [one] => writeln!(w, "{}", one.value.expose())?,
            many => {
                for made in many {
                    writeln!(w, "{}={}", made.field, made.value.expose())?;
                }
            }
        }
        Ok(())
    })?;
    Ok(status_of(&written.outcome))
}

/// Whether the instance keeps the places a write names; a provider that cannot describe itself is believed to.
fn writes_places(context: &Context<'_>, instance: &str) -> bool {
    context
        .guacara
        .describe(instance, &context.caller)
        .is_ok_and(|info| info.can_write_places)
}

fn spec(name: &str, source: Source) -> FieldSpec {
    FieldSpec {
        name: name.to_owned(),
        source,
    }
}
