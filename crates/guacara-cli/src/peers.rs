//! `guacara peers`: the machines this one is paired with.

use alloc::collections::BTreeMap;
use core::sync::atomic::Ordering;
use core::time::Duration;
use std::path::Path;
use std::time::Instant;

use clap::{Args as ClapArgs, Subcommand, ValueEnum};
use guacara_api::guatiao::ToValue;
use guacara_link::{PeerId, Route, pair_answer, pair_join};

use super::output::print;
use super::serve::{announce, bind, identity};
use super::tables::{self, current, is_name};
use super::{Context, Fail, Run, prompt};
use guacara::near::{self, Change, Network};
use guacara::{Access, Error, PeerSettings, Rule};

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
    /// The machine that shows a PIN, as `HOST:PORT`, or with `ws://`, `wss://`, `webtransport://` or `serial://` before it. The
    /// PIN is read from standard input or a prompt.
    #[arg(long, value_name = "ADDRESS", conflicts_with = "listen")]
    to: Option<String>,
    /// The hash of the certificate that machine shows, for `wss` or `webtransport`. Without it, the system's authorities say.
    #[arg(long, value_name = "sha256:HASH", requires = "to")]
    certificate: Option<String>,
    /// Where that machine will serve, when it is not where it pairs.
    #[arg(long, value_name = "ADDRESS", requires = "to")]
    address: Option<String>,
    /// Where to wait for the other machine. Without it, `serve.listen`.
    #[arg(long, value_name = "ADDRESS")]
    listen: Option<String>,
    /// While waiting, tell the local network that this machine is here, as `guacara serve --announce` does.
    #[arg(long, conflicts_with = "to")]
    announce: bool,
    /// What the other machine may do with every vault here. What this one may do there is chosen there.
    #[arg(long, value_enum, value_name = "LEVEL", default_value_t = Level::None)]
    access: Level,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum Level {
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
    pub(crate) const fn access(self) -> Access {
        match self {
            Self::None => Access::None,
            Self::Read => Access::Read,
            Self::Modify => Access::Modify,
            Self::Full => Access::Full,
        }
    }
}

pub(crate) const fn word(access: Access) -> &'static str {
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
    certificate: Option<String>,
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
            certificate: peer.certificate.clone(),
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
            if let Some(certificate) = &peer.certificate {
                writeln!(w, "  certificate: {certificate}")?;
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

/// Adds a peer.
fn add(path: &Path, name: &str, peer: PeerSettings) -> Result<(), Fail> {
    let mut lines = vec![("id", format!("{:?}", peer.id))];
    if let Some(address) = &peer.address {
        lines.push(("address", format!("{address:?}")));
    }
    if let Some(certificate) = &peer.certificate {
        lines.push(("certificate", format!("{certificate:?}")));
    }
    if peer.access != Access::None {
        lines.push(("access", format!("{:?}", word(peer.access))));
    }
    tables::add(path, "peers", name, &lines, |settings| {
        settings.peers.insert(name.to_owned(), peer);
    })
}

fn remove(context: &mut Context<'_>, name: &str) -> Run {
    let mut peer = None;
    tables::remove(&context.config, "peers", name, |settings| {
        peer = settings.peers.remove(name);
        peer.is_some()
    })?;
    let Some(peer) = peer else {
        return Err(Fail::new(
            super::MISSING,
            format!("no machine named {name:?} is paired"),
        ));
    };
    let out = PeerOut::of(name, &peer);
    print(context, &out, |w| writeln!(w, "removed {name}"))?;
    Ok(super::DONE)
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Waiting {
    listening: String,
    certificate: Option<String>,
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
        peer.certificate.clone_from(&args.certificate);
        let route = Route::new(to).certificate(args.certificate.clone());
        pair_join(route, &identity, pin.expose(), &work).map_err(failed)?
    } else {
        let listener = bind(args.listen.as_deref(), &context.serve)?;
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
                listening: listener.at(),
                certificate: listener.certificate(),
                id: identity.peer_id().to_string(),
                pin: shown.pin.to_owned(),
                pin_ends_in: shown.seconds,
            };
            told = print(context, &out, |w| {
                writeln!(w, "listening {}", out.listening)?;
                if let Some(certificate) = &out.certificate {
                    writeln!(w, "certificate {certificate}")?;
                }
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
