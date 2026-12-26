//! `guacara run [--env NAME=<reference>]... -- <program> [args...]`.

use core::time::Duration;

use clap::Args as ClapArgs;
use guacara_api::Reference;

use super::{Context, Fail, INTERRUPTED, Run, status_of, word};
use crate::inject::{
    Binding, Ended, LaunchError, Program, ResolveError, Stream, Target, launch, resolve,
};

/// The status when the time limit ended the program, as `timeout(1)` says it.
pub const TIMED_OUT: u8 = 124;
/// The status when the program was not found.
pub const NOT_FOUND: u8 = 127;
/// The status when the program was found and could not be started.
pub const NOT_STARTED: u8 = 126;

/// Runs a program with secrets handed to it, so a value is used and never read: in its environment, on its standard
/// input or in a file only the owner can read. Its output passes through with every value replaced by `****`.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// An environment variable of the program: `NAME=secret:<instance>/<item>#<field>`.
    #[arg(long = "env", value_name = "NAME=REFERENCE", value_parser = named)]
    envs: Vec<(String, Reference)>,
    /// Write the value to the program's standard input and close it. This command's own input is then not passed
    /// on.
    #[arg(long, value_name = "REFERENCE")]
    stdin: Option<Reference>,
    /// A file only the owner can read, in a private directory, removed when the program ends: its path is the
    /// value of the variable `NAME`.
    #[arg(long = "file", value_name = "NAME=REFERENCE", value_parser = named)]
    files: Vec<(String, Reference)>,
    /// Replace every value in the program's output with `****` (the default).
    #[arg(long, conflicts_with = "no_mask")]
    mask: bool,
    /// Pass the program's output through as it is.
    #[arg(long)]
    no_mask: bool,
    /// End the program and everything it started after this many seconds.
    #[arg(long, value_name = "SECONDS", value_parser = clap::value_parser!(u64).range(1..))]
    timeout: Option<u64>,
    /// The program and its arguments, after `--`. No argument is a secret.
    #[arg(last = true, required = true, value_name = "PROGRAM")]
    command: Vec<String>,
}

/// `NAME=secret:...` as two parts.
fn named(text: &str) -> Result<(String, Reference), String> {
    let (name, reference) = text
        .split_once('=')
        .ok_or("expected NAME=secret:<instance>/<item>")?;
    if name.is_empty() {
        return Err("the variable name is empty".to_owned());
    }
    let reference = reference.parse::<Reference>().map_err(|e| e.to_string())?;
    Ok((name.to_owned(), reference))
}

pub(crate) fn run(context: &mut Context<'_>, args: Args) -> Run {
    let mut bindings = Vec::new();
    for (name, reference) in args.envs {
        bindings.push(Binding {
            target: Target::Env(name),
            reference,
        });
    }
    if let Some(reference) = args.stdin {
        bindings.push(Binding {
            target: Target::Stdin,
            reference,
        });
    }
    for (name, reference) in args.files {
        bindings.push(Binding {
            target: Target::File(name),
            reference,
        });
    }
    let resolved = match resolve(&context.guacara, &bindings, &context.caller) {
        Ok(resolved) => resolved,
        Err(ResolveError::Invalid(why)) => return Err(Fail::usage(why)),
        Err(ResolveError::NotDone {
            reference,
            outcome,
            why,
            needs_person,
        }) => {
            let mut line = format!("guacara: {reference} is {}", word(&outcome));
            if let Some(why) = &why {
                line.push_str(": ");
                line.push_str(why);
            }
            if needs_person {
                line.push_str(
                    " (a person is needed: run it on a terminal, or configure unlock_with)",
                );
            }
            line.push_str("; the program was not started");
            let _ = writeln!(context.err, "{line}");
            return Ok(status_of(&outcome));
        }
        Err(ResolveError::Failed { reference, error }) => {
            let error = *error;
            let mut fail = Fail::from(error);
            fail.message = format!("{reference}: {}; the program was not started", fail.message);
            return Err(fail);
        }
    };
    let mask = !args.no_mask;
    if mask && resolved.short_values() > 0 {
        let _ = writeln!(
            context.err,
            "guacara: a value is shorter than {} bytes and is not masked in the program's output",
            crate::inject::MIN_MASKED
        );
    }
    let mut command = args.command.into_iter();
    let Some(program) = command.next() else {
        return Err(Fail::usage("no program given after --"));
    };
    let mut program = Program::new(program, command.collect());
    program.mask = mask;
    program.inherit_stdin = true;
    program.timeout = args.timeout.map(Duration::from_secs);

    // An interrupt ends the program and removes its files; where a handler is already installed, that one stays.
    let flag = alloc::sync::Arc::clone(&context.interrupted);
    let _ = ctrlc::set_handler(move || flag.store(true, core::sync::atomic::Ordering::SeqCst));

    let out = &mut *context.out;
    let err = &mut *context.err;
    let mut sink = |stream: Stream, bytes: &[u8]| {
        let _ = match stream {
            Stream::Out => out.write_all(bytes).and_then(|()| out.flush()),
            Stream::Err => err.write_all(bytes).and_then(|()| err.flush()),
        };
        true
    };
    match launch(&program, resolved, &context.interrupted, &mut sink) {
        Ok(Ended::Exited(code)) => Ok(u8::try_from(code).unwrap_or(u8::MAX)),
        Ok(Ended::TimedOut) => {
            let _ = writeln!(
                context.err,
                "guacara: the program ran past the time limit and was ended"
            );
            Ok(TIMED_OUT)
        }
        Ok(_) => Ok(INTERRUPTED),
        Err(error @ LaunchError::Start(_)) => {
            let status = if matches!(&error, LaunchError::Start(why) if why.starts_with("no such program"))
            {
                NOT_FOUND
            } else {
                NOT_STARTED
            };
            let _ = writeln!(context.err, "guacara: {error}");
            Ok(status)
        }
        Err(error) => Err(Fail::new(1, error.to_string())),
    }
}
