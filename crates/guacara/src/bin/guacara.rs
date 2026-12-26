//! The `guacara` command: parses arguments, configures the log from `GUACARA_LOG`, calls the library and turns what
//! it answers into an exit status.

use std::io::IsTerminal;
use std::process::ExitCode;

use clap::Parser;
use guacara::cli::{Cli, Command, USAGE, native_host, run, started_by_browser};
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
    let filter = EnvFilter::try_from_env("GUACARA_LOG")
        // What is served to others is recorded unless the person says otherwise.
        .unwrap_or_else(|_| EnvFilter::new("warn,guacara::served=info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none())
        .init();
    let arguments: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    if started_by_browser(&arguments) {
        return ExitCode::from(native_host());
    }
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            let status = if error.use_stderr() { USAGE } else { 0 };
            let _ = error.print();
            return ExitCode::from(status);
        }
    };
    if matches!(cli.command, Command::NativeHost) {
        return ExitCode::from(native_host());
    }
    // Not locked: a command that serves logs and asks from threads of its own.
    ExitCode::from(run(cli, &mut std::io::stdout(), &mut std::io::stderr()))
}
