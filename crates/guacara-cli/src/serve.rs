//! `guacara serve`.

use alloc::sync::Arc;
use std::net::TcpListener;
use std::path::PathBuf;

use clap::Args as ClapArgs;
use guacara_api::guatiao::ToValue;
use guacara_link::{Identity, Serving};

use super::output::print;
use super::{Context, Fail, Run};
use guacara::near::{self, Announced, Network};
use guacara::peers::Peers;
use guacara::{Error, ServeSettings, Settings};

/// Lets paired machines use what the settings grant each of them, until it is interrupted: the SSH keys and the secrets
/// `[peers.<name>]` names, and nothing else. The grants are read again for every request, so a change to them counts at
/// once; the instances are the ones of the start. A use that needs a yes (`confirm`, on unless a peer's settings turn
/// it off) is asked about on this terminal.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The address and port to listen on, such as `0.0.0.0:7722`. Without it, `serve.listen`.
    #[arg(long, value_name = "ADDR:PORT")]
    listen: Option<String>,
    /// Tell the local network that this machine shares vaults, so that others find it with `guacara peers near`. Everybody
    /// there reads its name and port. `serve.announce` says the same.
    #[arg(long)]
    announce: bool,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    listening: String,
    id: String,
}

fn failed(why: impl core::fmt::Display) -> Fail {
    Fail::from(Error::Serve {
        why: why.to_string(),
    })
}

/// The listener `named` or the settings say, which have no default: what is reachable is chosen.
pub(crate) fn bind(named: Option<&str>, settings: &ServeSettings) -> Result<TcpListener, Fail> {
    let address = named.or(settings.listen.as_deref()).ok_or_else(|| {
        Fail::usage("no address to listen on: give --listen, or set serve.listen")
    })?;
    TcpListener::bind(address)
        .map_err(|error| failed(format!("cannot listen on {address}: {}", error.kind())))
}

/// Announces `listener` where that was asked for, while what it answers is held. Not being heard is no reason not to serve.
pub(crate) fn announce(
    context: &mut Context<'_>,
    listener: &TcpListener,
    wanted: bool,
) -> Result<Option<Announced>, Fail> {
    if !wanted && !context.serve.announce {
        return Ok(None);
    }
    match near::announce(listener.local_addr()?, &Network::default()) {
        Ok(announced) => Ok(Some(announced)),
        Err(error) => {
            let _ = writeln!(context.err, "guacara: not announced: {error}");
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

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let (identity, _) = identity(&context.serve)?;
    let listener = bind(args.listen.as_deref(), &context.serve)?;
    if context.peers.is_empty() {
        let _ = writeln!(
            context.err,
            "guacara: no machine is paired: pair one with `guacara peers pair`"
        );
    }
    let _announced = announce(context, &listener, args.announce)?;
    context.stop_on_interrupt();
    let out = Out {
        listening: listener.local_addr()?.to_string(),
        id: identity.peer_id().to_string(),
    };
    print(context, &out, |w| {
        writeln!(w, "listening {}", out.listening)?;
        writeln!(w, "id {}", out.id)
    })?;
    context.out.flush()?;
    let config = context.config.clone();
    let now = move || match Settings::from_file(&config) {
        Ok(settings) => settings.peers,
        Err(error) => {
            tracing::warn!("nothing is granted to any machine: {error}");
            Default::default()
        }
    };
    let peers = Peers::new(Arc::clone(&context.guacara), context.caller.clone(), now);
    let serving: Arc<dyn Serving> = Arc::new(peers);
    guacara_link::serve(&listener, &identity, &serving, &context.interrupted);
    Ok(super::DONE)
}
