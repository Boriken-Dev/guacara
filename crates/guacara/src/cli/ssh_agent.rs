//! `guacara ssh-agent`.

use std::path::PathBuf;

use clap::Args as ClapArgs;
use guacara_api::guatiao::ToValue;

use super::output::print;
use super::{Context, Run};
use crate::ssh_agent::{SshAgent, listen, serve};

/// Serves the SSH keys the settings name (`ssh_agent.keys`) as an SSH agent, until it is interrupted. Prints where it
/// listens as `SSH_AUTH_SOCK=...`: give that to `ssh`, `git` and `ssh-add -l` in their environment, or to OpenSSH as
/// `IdentityAgent`. A private key is read for one signature and never leaves this process. A key named in
/// `ssh_agent.confirm` is used only once the person at this terminal says yes.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Where to listen: a socket's path, or `\\.\pipe\NAME` on Windows. Without it, `ssh_agent.endpoint`, else a name
    /// of this user's own.
    #[arg(long, value_name = "PATH")]
    endpoint: Option<PathBuf>,
}

#[derive(ToValue)]
#[map(crate = ::guacara_api::guatiao)]
struct Out {
    endpoint: String,
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let settings = context.ssh_agent.clone();
    let listener = listen(args.endpoint.as_deref().or(settings.endpoint.as_deref()))?;
    if settings.keys.is_empty() {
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
    let agent = SshAgent::new(&context.guacara, settings, context.caller.clone());
    serve(&listener, &context.interrupted, &|from, request| {
        agent.answer(from, request)
    });
    Ok(super::DONE)
}
