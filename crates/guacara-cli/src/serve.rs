//! `guacara serve`.

use alloc::sync::Arc;
use std::net::TcpListener;
use std::path::PathBuf;

use clap::Args as ClapArgs;
use guacara_api::guatiao::ToValue;
use guacara_link::{Identity, Listener, Serving};

use super::output::print;
use super::{Context, Fail, Run};
use guacara::near::{self, Announced, Network};
use guacara::peers::Peers;
use guacara::{Error, ServeSettings, Settings, rest};

/// Lets paired machines use what the settings grant each of them, until it is interrupted: the SSH keys and the secrets
/// `[peers.<name>]` names, and nothing else. The grants are read again for every request, so a change to them counts at
/// once; the instances are the ones of the start. A use that needs a yes (`confirm`, on unless a peer's settings turn
/// it off) is asked about on this terminal. With `--http` it answers the programs that `guacara clients` made a key for as
/// well, or alone when there is no address for machines.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The address and port to listen on, such as `0.0.0.0:7722`; `ws://`, `wss://` or `webtransport://` before it carries the link
    /// over that. Without it, `serve.listen`.
    #[arg(long, value_name = "ADDRESS")]
    listen: Option<String>,
    /// Tell the local network that this machine shares vaults, so that others find it with `guacara peers near`. Everybody
    /// there reads its name and port. `serve.announce` says the same.
    #[arg(long)]
    announce: bool,
    /// Answer programs that have a key over HTTP as well. `127.0.0.1:7723` is for this computer alone; an address other machines
    /// reach works too, not encrypted. Without it, `serve.http`.
    #[arg(long, value_name = "ADDR:PORT")]
    http: Option<String>,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    listening: Option<String>,
    certificate: Option<String>,
    id: Option<String>,
    http: Option<String>,
}

fn failed(why: impl core::fmt::Display) -> Fail {
    Fail::from(Error::Serve {
        why: why.to_string(),
    })
}

/// The listener `named` or the settings say, which have no default: what is reachable is chosen.
pub(crate) fn bind(named: Option<&str>, settings: &ServeSettings) -> Result<Listener, Fail> {
    let address = named.or(settings.listen.as_deref()).ok_or_else(|| {
        Fail::usage("no address to listen on: give --listen, or set serve.listen")
    })?;
    Listener::bind(address, &settings.listening()).map_err(failed)
}

/// Announces `listener` where that was asked for, while what it answers is held. Not being heard is no reason not to serve.
pub(crate) fn announce(
    context: &mut Context<'_>,
    listener: &Listener,
    wanted: bool,
) -> Result<Option<Announced>, Fail> {
    if !wanted && !context.serve.announce {
        return Ok(None);
    }
    let announced = match listener.socket() {
        Some(at) => near::announce(at, &Network::default()).map_err(|error| error.to_string()),
        None => Err(near::ONLY_TCP.to_owned()),
    };
    match announced {
        Ok(announced) => Ok(Some(announced)),
        Err(why) => {
            let _ = writeln!(context.err, "guacara: not announced: {why}");
            Ok(None)
        }
    }
}

/// This machine's identity and the directory it is kept in.
pub(crate) fn identity(settings: &ServeSettings) -> Result<(Identity, PathBuf), Fail> {
    let path = match &settings.identity {
        Some(path) => path.clone(),
        None => Identity::default_path().map_err(failed)?,
    };
    let identity = Identity::open_or_create(&path).map_err(failed)?;
    let dir = path.parent().map(PathBuf::from).unwrap_or_default();
    Ok((identity, dir))
}

/// The grants of the file as it is now; nothing is granted while it cannot be read.
fn granted<T: Default>(config: PathBuf, of: impl Fn(Settings) -> T) -> impl Fn() -> T {
    move || match Settings::from_file(&config) {
        Ok(settings) => of(settings),
        Err(error) => {
            tracing::warn!("nothing is granted to anybody: {error}");
            T::default()
        }
    }
}

/// The programs that have a key, on a thread of its own when machines are served too.
fn clients(context: &Context<'_>) -> Arc<dyn Serving> {
    let programs = granted(context.config.clone(), |settings| {
        let mut programs = settings.programs;
        programs.retain(|_, program| program.by_key);
        programs
    });
    let guacara = Arc::clone(&context.guacara);
    Arc::new(Peers::programs(guacara, context.caller.clone(), programs))
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let http = args.http.or_else(|| context.serve.http.clone());
    let http = match http {
        Some(address) => Some(
            TcpListener::bind(&address)
                .map_err(|error| failed(format!("cannot listen on {address}: {}", error.kind())))?,
        ),
        None => None,
    };
    let machines = http.is_none() || args.listen.is_some() || context.serve.listen.is_some();
    let link = match machines {
        true => {
            let (identity, _) = identity(&context.serve)?;
            Some((bind(args.listen.as_deref(), &context.serve)?, identity))
        }
        false => None,
    };
    if link.is_some() && context.peers.is_empty() {
        let _ = writeln!(
            context.err,
            "guacara: no machine is paired: pair one with `guacara peers pair`"
        );
    }
    let _announced = match &link {
        Some((listener, _)) => announce(context, listener, args.announce)?,
        None => None,
    };
    context.stop_on_interrupt();
    let address = |listener: &TcpListener| listener.local_addr().map(|at| at.to_string());
    let out = Out {
        listening: link.as_ref().map(|(at, _)| at.at()),
        certificate: link.as_ref().and_then(|(at, _)| at.certificate()),
        id: link.as_ref().map(|(_, id)| id.peer_id().to_string()),
        http: http.as_ref().map(address).transpose()?,
    };
    print(context, &out, |w| {
        let lines = [
            ("listening", &out.listening),
            ("certificate", &out.certificate),
            ("id", &out.id),
            ("http", &out.http),
        ];
        for (name, value) in lines {
            if let Some(value) = value {
                writeln!(w, "{name} {value}")?;
            }
        }
        Ok(())
    })?;
    context.out.flush()?;
    if let Some(http) = &http
        && !http.local_addr()?.ip().is_loopback()
    {
        let _ = writeln!(
            context.err,
            "guacara: other machines reach this address, and HTTP is not encrypted: whoever is on the way reads the keys and the values"
        );
    }
    let reach = rest::Reach::of(&context.serve);
    let clients = clients(context);
    let settings = granted(context.config.clone(), |settings| settings);
    let runs: rest::Runs = Box::new(move |id| rest::may_run(&settings(), id));
    let stop = &context.interrupted;
    let Some((listener, identity)) = link else {
        if let Some(http) = http {
            rest::serve(http, clients, reach, runs, stop)?;
        }
        return Ok(super::DONE);
    };
    let now = granted(context.config.clone(), |settings| settings.peers);
    let peers = Peers::new(Arc::clone(&context.guacara), context.caller.clone(), now);
    let serving: Arc<dyn Serving> = Arc::new(peers);
    std::thread::scope(|scope| {
        let http = http.map(|http| scope.spawn(|| rest::serve(http, clients, reach, runs, stop)));
        guacara_link::serve(&listener, &identity, &serving, stop);
        http.map_or(Ok(()), |http| http.join().unwrap_or(Ok(())))
    })?;
    Ok(super::DONE)
}
