//! `guacara ssh-agent`.

use std::path::PathBuf;

use clap::Args as ClapArgs;
use guacara_api::guatiao::ToValue;
use guacara_link::{Asks as _, Dialer, Protocol, Route};

use super::output::print;
use super::{Context, Fail, Run};
use guacara::ssh_agent::{SshAgent, failure, is_answered, listen, serve};

/// Serves the SSH keys the settings name (`ssh_agent.keys`) as an SSH agent, until it is interrupted. Prints where it
/// listens as `SSH_AUTH_SOCK=...`: give that to `ssh`, `git` and `ssh-add -l` in their environment, or to OpenSSH as
/// `IdentityAgent`. A private key is read for one signature and never leaves this process. A key named in
/// `ssh_agent.confirm` is used only once the person at this terminal says yes.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Where to listen: a socket's path, or `\\.\pipe\NAME` on Windows. Without it, `ssh_agent.endpoint`, else a name
    /// of this user's own (on Windows it ends in the user's SID): the line printed says it.
    #[arg(long, value_name = "PATH")]
    endpoint: Option<PathBuf>,
    /// Offer the keys a paired machine lets this one use instead of this one's own. They stay there: each signature is
    /// made at that machine.
    #[arg(long, value_name = "PEER")]
    from: Option<String>,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    endpoint: String,
}

/// Hands each request to the machine paired as `name`; what an agent refuses anyway is refused here.
fn far(
    context: &Context<'_>,
    name: &str,
) -> Result<impl Fn(&str, &[u8]) -> Vec<u8> + Sync + use<>, Fail> {
    let peer = context
        .peers
        .get(name)
        .ok_or_else(|| Fail::usage(format!("no machine named {name:?} is paired")))?;
    let address = peer
        .address
        .clone()
        .ok_or_else(|| Fail::usage(format!("peers.{name}.address is not set")))?;
    let id = peer
        .id
        .parse()
        .map_err(|_| Fail::usage(format!("peers.{name}.id is not an id (sha256:...)")))?;
    let route = Route::new(address).certificate(peer.certificate.clone());
    let far = Dialer::to(route, id, context.serve.identity.clone());
    Ok(move |from: &str, request: &[u8]| {
        if !is_answered(request) {
            return failure();
        }
        far.ask(|link| link.request(Protocol::SshAgent, request, None))
            .map(|answer| answer.to_vec())
            .unwrap_or_else(|error| {
                tracing::warn!(from, "not answered: {error}");
                failure()
            })
    })
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let settings = context.ssh_agent.clone();
    let far = match &args.from {
        Some(name) => Some(far(context, name)?),
        None => None,
    };
    let listener = listen(args.endpoint.as_deref().or(settings.endpoint.as_deref()))?;
    if far.is_none() && settings.keys.is_empty() {
        let _ = writeln!(
            context.err,
            "guacara: no key is offered: name the ones to offer in ssh_agent.keys"
        );
    }
    context.stop_on_interrupt();
    let out = Out {
        endpoint: listener.name().path().display().to_string(),
    };
    print(context, &out, |w| {
        writeln!(w, "SSH_AUTH_SOCK={}", out.endpoint)
    })?;
    context.out.flush()?;
    if let Some(far) = far {
        serve(&listener, &context.interrupted, &far);
        return Ok(super::DONE);
    }
    let agent = SshAgent::new(&context.guacara, settings, context.caller.clone());
    serve(&listener, &context.interrupted, &|from, request| {
        agent.answer(from, request)
    });
    Ok(super::DONE)
}
