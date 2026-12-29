//! `guacara peers`: the machines this one is paired with.

use alloc::collections::BTreeMap;
use core::sync::atomic::Ordering;
use core::time::Duration;
use std::path::Path;
use std::time::Instant;

use clap::{Args as ClapArgs, Subcommand, ValueEnum};
use guacara_api::guatiao::ToValue;
use guacara_link::{PeerId, pair_answer, pair_join};

use super::output::print;
use super::serve::{announce, bind, identity};
use super::{Context, Fail, Run, prompt};
use guacara::near::{self, Change, Network};
use guacara::replace_file as replace;
use guacara::{Access, Error, PeerSettings, Rule, Settings};

/// The machines this one is paired with. Pairing says who may connect; what a machine may use is what its table
/// `[peers.<name>]` in the configuration file grants: the level chosen at pairing, and what is named there.
#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    what: What,
}

#[derive(Debug, Subcommand)]
enum What {
    /// The paired machines and what each may use.
    List,
    /// Pair with a machine. Run it first at the one that will serve, which shows a PIN, then at the other with `--to`,
    /// which asks for it. Each writes the other's id to its configuration file, with nothing granted unless `--access`
    /// says so.
    Pair(Pair),
    /// The machines on this network that say they share vaults. Anybody can say so: what a machine proves is the key that
    /// pairing with it gave.
    Near {
        /// How many seconds to listen.
        #[arg(long, value_name = "SECONDS", default_value_t = 3, value_parser = clap::value_parser!(u64).range(1..=60))]
        wait: u64,
    },
    /// Forget a machine: it cannot connect any more, and a link it holds ends.
    Remove {
        /// Its name here.
        name: String,
    },
}

#[derive(Debug, ClapArgs)]
struct Pair {
    /// What to call the other machine here: letters, digits, `-` and `_`.
    name: String,
    /// The machine that shows a PIN, as `HOST:PORT`. The PIN is read from standard input or a prompt.
    #[arg(long, value_name = "HOST:PORT", conflicts_with = "listen")]
    to: Option<String>,
    /// Where that machine will serve, when it is not where it pairs.
    #[arg(long, value_name = "HOST:PORT", requires = "to")]
    address: Option<String>,
    /// Where to wait for the other machine. Without it, `serve.listen`.
    #[arg(long, value_name = "ADDR:PORT")]
    listen: Option<String>,
    /// While waiting, tell the local network that this machine is here, as `guacara serve --announce` does.
    #[arg(long, conflicts_with = "to")]
    announce: bool,
    /// What the other machine may do with every vault here. What this one may do there is chosen there.
    #[arg(long, value_enum, value_name = "LEVEL", default_value_t = Level::None)]
    access: Level,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Level {
    /// Nothing, until the configuration file names something.
    None,
    /// See and read the items, but no private key.
    Read,
    /// Add items and change them as well.
    Modify,
    /// Everything: remove items, read private keys and sign with them.
    Full,
}

impl Level {
    const fn access(self) -> Access {
        match self {
            Self::None => Access::None,
            Self::Read => Access::Read,
            Self::Modify => Access::Modify,
            Self::Full => Access::Full,
        }
    }
}

const fn word(access: Access) -> &'static str {
    match access {
        Access::None => "none",
        Access::Read => "read",
        Access::Modify => "modify",
        Access::Full => "full",
    }
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct PeerOut {
    name: String,
    id: String,
    address: Option<String>,
    access: Access,
    keys: Vec<String>,
    secrets: Vec<String>,
    write: Vec<String>,
    rules: Vec<Rule>,
    confirm: bool,
}

impl PeerOut {
    fn of(name: &str, peer: &PeerSettings) -> Self {
        Self {
            name: name.to_owned(),
            id: peer.id.clone(),
            address: peer.address.clone(),
            keys: peer.keys.clone(),
            secrets: peer.secrets.clone(),
            write: peer.write.clone(),
            rules: peer.rules.clone(),
            access: peer.access,
            confirm: peer.confirm,
        }
    }
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct ListOut {
    peers: Vec<PeerOut>,
}

fn list(context: &mut Context<'_>) -> Run {
    let peers: Vec<PeerOut> = context
        .peers
        .iter()
        .map(|(name, peer)| PeerOut::of(name, peer))
        .collect();
    let out = ListOut { peers };
    print(context, &out, |w| {
        for peer in &out.peers {
            writeln!(w, "{}  {}", peer.name, peer.id)?;
            if let Some(address) = &peer.address {
                writeln!(w, "  address: {address}")?;
            }
            let named = |list: &[String]| match list {
                [] => "none".to_owned(),
                list => list.join(", "),
            };
            writeln!(w, "  access: {}", word(peer.access))?;
            writeln!(w, "  keys: {}", named(&peer.keys))?;
            writeln!(w, "  secrets: {}", named(&peer.secrets))?;
            writeln!(w, "  write: {}", named(&peer.write))?;
            for rule in &peer.rules {
                let (allow, deny) = (named(&rule.allow), named(&rule.deny));
                writeln!(w, "  rule on {}: allow {allow}; deny {deny}", rule.on)?;
            }
            writeln!(w, "  confirm: {}", peer.confirm)?;
        }
        Ok(())
    })?;
    Ok(super::DONE)
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct NearOut {
    name: String,
    address: String,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct NearsOut {
    near: Vec<NearOut>,
}

fn near(context: &mut Context<'_>, wait: Duration) -> Run {
    let failed = |error: near::Error| {
        Fail::from(Error::Serve {
            why: error.to_string(),
        })
    };
    let mut look = near::look(&Network::default()).map_err(failed)?;
    context.stop_on_interrupt();
    let until = Instant::now() + wait;
    let mut found = BTreeMap::new();
    while !context.interrupted.load(Ordering::SeqCst) {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match look
            .next(left.min(Duration::from_millis(200)))
            .map_err(failed)?
        {
            Some(Change::Here(near)) => {
                found.insert(near.id.clone(), near);
            }
            Some(Change::Gone(id)) => {
                found.remove(&id);
            }
            _ => {}
        }
    }
    let near = found.into_values().filter_map(|near| {
        let address = near.at()?.to_string();
        Some(NearOut {
            name: near.name,
            address,
        })
    });
    let out = NearsOut {
        near: near.collect(),
    };
    print(context, &out, |w| {
        for near in &out.near {
            writeln!(w, "{}  {}", near.address, near.name)?;
        }
        Ok(())
    })?;
    Ok(super::DONE)
}

/// Whether `name` can be written as a table's name with nothing around it.
fn is_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// The file's name, which with its first line says its format.
fn file_name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("guacara.cfg")
}

fn by_hand(path: &Path, what: &str) -> Fail {
    Fail::from(Error::Config {
        why: format!("{}: {what}: edit the file by hand", path.display()),
    })
}

/// The settings in the file as it is now, and its text; none of either when there is no file.
fn current(path: &Path) -> Result<(Settings, String), Fail> {
    if !path.exists() {
        return Ok((Settings::default(), String::new()));
    }
    let settings = Settings::from_file(path)?;
    let text = std::fs::read_to_string(path)?;
    Ok((settings, text))
}

/// Writes `text` once it is known to say exactly `wanted`, so an edit of lines never changes anything else.
fn write(path: &Path, text: &str, wanted: &Settings, name: &str) -> Result<(), Fail> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut read = Settings::from_slice(text.as_bytes(), file_name(path))?;
    read.make_absolute(dir);
    if read != *wanted {
        return Err(by_hand(
            path,
            &format!("the table of {name:?} cannot be edited"),
        ));
    }
    Ok(replace(path, text)?)
}

/// Adds a peer: its table at the end of a TOML file, whose other lines stay as they are.
fn add(path: &Path, name: &str, peer: PeerSettings) -> Result<(), Fail> {
    let (mut settings, mut text) = current(path)?;
    let (id, address, access) = (peer.id.clone(), peer.address.clone(), peer.access);
    settings.peers.insert(name.to_owned(), peer);
    if !guacara::is_toml(text.as_bytes(), file_name(path))? {
        return Ok(settings.write_file(path)?);
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&format!("[peers.{name}]\nid = \"{id}\"\n"));
    if let Some(address) = address {
        text.push_str(&format!("address = {address:?}\n"));
    }
    if access != Access::None {
        text.push_str(&format!("access = \"{}\"\n", word(access)));
    }
    write(path, &text, &settings, name)
}

/// `text` without the table `[peers.<name>]` and those of its rules: each header and the lines up to the next one.
fn without(text: &str, name: &str) -> String {
    let headers = [format!("[peers.{name}]"), format!("[[peers.{name}.rules]]")];
    let mut inside = false;
    text.split_inclusive('\n')
        .filter(|line| {
            let line = line.trim();
            if line.starts_with('[') {
                inside = headers
                    .iter()
                    .filter_map(|header| line.strip_prefix(header.as_str()))
                    .any(|rest| rest.is_empty() || rest.trim_start().starts_with('#'));
            }
            !inside
        })
        .collect()
}

fn remove(context: &mut Context<'_>, name: &str) -> Run {
    let path = context.config.clone();
    let (mut settings, text) = current(&path)?;
    let Some(peer) = settings.peers.remove(name) else {
        return Err(Fail::new(
            super::MISSING,
            format!("no machine named {name:?} is paired"),
        ));
    };
    if guacara::is_toml(text.as_bytes(), file_name(&path))? {
        write(&path, &without(&text, name), &settings, name)?;
    } else {
        settings.write_file(&path)?;
    }
    let out = PeerOut::of(name, &peer);
    print(context, &out, |w| writeln!(w, "removed {name}"))?;
    Ok(super::DONE)
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Waiting {
    listening: String,
    id: String,
    pin: String,
    pin_ends_in: u64,
}

fn pair(context: &mut Context<'_>, args: &Pair) -> Run {
    let name = args.name.as_str();
    if !is_name(name) {
        return Err(Fail::usage(
            "a machine's name is letters, digits, - and _, at most 64",
        ));
    }
    let path = context.config.clone();
    if current(&path)?.0.peers.contains_key(name) {
        return Err(Fail::usage(format!(
            "a machine named {name:?} is already paired: remove it first"
        )));
    }
    let (identity, work) = identity(&context.serve)?;
    let failed = |error: guacara_link::Error| {
        Fail::from(Error::Serve {
            why: error.to_string(),
        })
    };
    let mut peer = PeerSettings {
        access: args.access.access(),
        ..PeerSettings::default()
    };
    let id: PeerId = if let Some(to) = &args.to {
        let pin = prompt::secret(context, "PIN shown by the other machine")?;
        peer.address = Some(args.address.clone().unwrap_or_else(|| to.clone()));
        pair_join(to, &identity, pin.expose(), &work).map_err(failed)?
    } else {
        let listener = bind(args.listen.as_deref(), &context.serve)?;
        let listening = listener.local_addr()?.to_string();
        let _announced = announce(context, &listener, args.announce)?;
        context.stop_on_interrupt();
        let stop = alloc::sync::Arc::clone(&context.interrupted);
        let mut told = Ok(());
        let paired = pair_answer(&listener, &identity, &work, &stop, |shown| {
            if shown.wrong > 0 {
                let _ = writeln!(
                    context.err,
                    "guacara: a wrong PIN came and spent the one shown: here is another. If you did not type it, someone \
                     else reaches this address"
                );
            }
            let out = Waiting {
                listening: listening.clone(),
                id: identity.peer_id().to_string(),
                pin: shown.pin.to_owned(),
                pin_ends_in: shown.seconds,
            };
            told = print(context, &out, |w| {
                writeln!(w, "listening {}", out.listening)?;
                writeln!(w, "pin {}", out.pin)?;
                writeln!(w, "it stands for {} seconds", out.pin_ends_in)
            })
            .and_then(|()| Ok(context.out.flush()?));
        });
        told?;
        paired.map_err(failed)?
    };
    peer.id = id.to_string();
    let known = current(&path)?.0.peers;
    if let Some((other, _)) = known.iter().find(|(_, known)| known.id == peer.id) {
        return Err(Fail::usage(format!(
            "that machine is already paired, as {other:?}"
        )));
    }
    let out = PeerOut::of(name, &peer);
    add(&path, name, peer)?;
    print(context, &out, |w| writeln!(w, "paired {name} {}", out.id))?;
    let given = match args.access {
        Level::None => "nothing is granted to it: set access, or name keys and secrets,",
        _ => "each use is asked about where guacara serves it; change that and what it may do",
    };
    let _ = writeln!(
        context.err,
        "guacara: {given} in [peers.{name}] of {}",
        path.display()
    );
    Ok(super::DONE)
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    match args.what {
        What::List => list(context),
        What::Pair(args) => pair(context, &args),
        What::Near { wait } => near(context, Duration::from_secs(wait)),
        What::Remove { name } => remove(context, &name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# mine\n[cache]\nenabled = true # kept\n\n[peers.a] # one\nid = \"x\"\nsecrets = [\n  \"v/i\",\n]\n\n[peers.ab]\nid = \"y\"\n";

    #[test]
    fn a_table_is_taken_out_and_the_other_lines_stay() {
        let ruled = format!("{TEXT}\n[[peers.a.rules]]\non = \"work\"\ndeny = [\"full\"]\n");
        assert_eq!(
            without(&ruled, "a").trim_end(),
            without(TEXT, "a").trim_end()
        );
        let left = without(TEXT, "a");
        assert_eq!(
            left,
            "# mine\n[cache]\nenabled = true # kept\n\n[peers.ab]\nid = \"y\"\n"
        );
        assert_eq!(without(TEXT, "b"), TEXT);
    }

    #[test]
    fn a_name_needs_no_quotes() {
        assert!(is_name("lap-top_2"));
        for bad in ["", "a.b", "a b", "a]", "ñ", "a\n"] {
            assert!(!is_name(bad), "{bad:?}");
        }
    }
}
