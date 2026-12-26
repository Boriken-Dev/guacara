//! `guacara mcp`.

use clap::Args as ClapArgs;

use super::{Context, Run};

/// Serves tools to an agent over the Model Context Protocol on standard input and output: list, look, add, update,
/// use (run a program with secrets handed to it) and, only where the settings allow it, read. Register it with an
/// agent host as the command `guacara` with the argument `mcp`. What an agent may do is in the `agents` settings of
/// the configuration; the server never prompts, and writes only protocol messages to standard output.
#[derive(Debug, ClapArgs)]
pub struct Args {}

pub(crate) fn run(context: &mut Context<'_>, _args: Args) -> Run {
    // An interrupt or a termination ends a program the server is running, which removes its files, and then the
    // server: it is blocked reading standard input, which nothing can wake portably.
    context.stop_on_interrupt();
    let stdin = std::io::stdin();
    guacara::mcp::serve(
        &context.guacara,
        &context.agents,
        &context.interrupted,
        stdin.lock(),
        &mut *context.out,
    )?;
    context.out.flush()?;
    Ok(super::DONE)
}
