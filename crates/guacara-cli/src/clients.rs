//! `guacara clients`: the programs that ask over HTTP.

use clap::{Args as ClapArgs, Subcommand};
use guacara::{Access, ProgramSettings, Rule, Settings, rest};
use guacara_api::guatiao::ToValue;

use super::output::print;
use super::peers::{Level, word};
use super::{Context, Fail, Run, current, is_name};

/// The programs that ask over HTTP, which `guacara serve` answers where `--http` or `serve.http` says. Each has a
/// key; what it may use is what its table `[programs.<name>]` in the configuration file grants.
#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    what: What,
}

#[derive(Debug, Subcommand)]
enum What {
    /// The programs that have a key, and what each may use.
    List,
    /// Make a key for a program. It is written to standard output once and kept nowhere here: give it to the program.
    Add(Add),
    /// Take a program out: its key is good for nothing from then on.
    Remove {
        /// Its name here.
        name: String,
    },
}

#[derive(Debug, ClapArgs)]
struct Add {
    /// What to call the program: letters, digits, `-` and `_`.
    name: String,
    /// What it may do with every vault. The configuration file can name single vaults and items instead.
    #[arg(long, value_enum, value_name = "LEVEL", default_value_t = Level::None)]
    access: Level,
    /// Do not ask at each use. Without it every read and change waits for a yes at the terminal `guacara serve` runs in.
    #[arg(long)]
    unasked: bool,
    /// Let it have programs run on this machine with the values it may read (`use_secret` of `/mcp`), those `agents.run`
    /// allows. Whoever holds the key can then do here what those programs can do.
    #[arg(long)]
    runs_programs: bool,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct ClientOut {
    name: String,
    id: String,
    access: Access,
    secrets: Vec<String>,
    write: Vec<String>,
    rules: Vec<Rule>,
    confirm: bool,
    runs_programs: bool,
}

impl ClientOut {
    fn of(name: &str, client: &ProgramSettings) -> Self {
        Self {
            name: name.to_owned(),
            id: client.id.clone(),
            access: client.access,
            secrets: client.secrets.clone(),
            write: client.write.clone(),
            rules: client.rules.clone(),
            confirm: client.confirm,
            runs_programs: client.runs_programs,
        }
    }
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct ListOut {
    clients: Vec<ClientOut>,
}

fn list(context: &mut Context<'_>) -> Run {
    let settings = current(&context.config)?;
    let clients = settings.programs.iter().filter(|(_, held)| held.by_key);
    let out = ListOut {
        clients: clients
            .map(|(name, held)| ClientOut::of(name, held))
            .collect(),
    };
    print(context, &out, |w| {
        for client in &out.clients {
            let asked = if client.confirm { "asked" } else { "unasked" };
            let runs = if client.runs_programs {
                "\truns programs"
            } else {
                ""
            };
            writeln!(
                w,
                "{}\t{}\t{asked}\t{}{runs}",
                client.name,
                word(client.access),
                client.id
            )?;
        }
        Ok(())
    })?;
    Ok(super::DONE)
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct AddOut {
    name: String,
    id: String,
    key: String,
}

fn add(context: &mut Context<'_>, args: &Add) -> Run {
    let name = args.name.as_str();
    if !is_name(name) {
        return Err(Fail::usage("a name is letters, digits, - and _"));
    }
    let (key, id) = rest::new_key().map_err(Fail::from)?;
    let client = ProgramSettings {
        id: id.to_string(),
        by_key: true,
        access: args.access.access(),
        confirm: !args.unasked,
        runs_programs: args.runs_programs,
        ..ProgramSettings::default()
    };
    Settings::change_file(&context.config, |settings| {
        if settings.programs.contains_key(name) {
            let why = format!("there is a program named {name:?} already");
            return Err(Fail::usage(why));
        }
        settings.programs.insert(name.to_owned(), client);
        Ok(())
    })??;
    let out = AddOut {
        name: name.to_owned(),
        id: id.to_string(),
        key: key.into_inner(),
    };
    print(context, &out, |w| writeln!(w, "{}", out.key))?;
    let _ = writeln!(
        context.err,
        "guacara: this is the only time the key is shown; what it may use is in [programs.{name}] of {}",
        context.config.display()
    );
    Ok(super::DONE)
}

fn remove(context: &mut Context<'_>, name: &str) -> Run {
    let client = Settings::change_file(&context.config, |settings| {
        let held = settings.programs.get(name)?;
        held.by_key
            .then(|| settings.programs.remove(name))
            .flatten()
    })?;
    let Some(client) = client else {
        let why = format!("no program named {name:?} has a key");
        return Err(Fail::new(super::MISSING, why));
    };
    let out = ClientOut::of(name, &client);
    print(context, &out, |w| writeln!(w, "removed {name}"))?;
    Ok(super::DONE)
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    match args.what {
        What::List => list(context),
        What::Add(args) => add(context, &args),
        What::Remove { name } => remove(context, &name),
    }
}
