//! The host a provider is lent by default: it runs programs with `std::process`.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::io::{Read, Write};
use std::process::{Command, Stdio};

use process_wrap::std::{CommandWrap, KillOnDrop};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Instant;

use guacara_api::error::internal;
use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{Value, Wipe};
use guacara_api::{Answer, Host, Ran, Run};

/// Runs a program to its end. Its base environment is the calling process's own, plus `Run.env` minus
/// `Run.remove_env`: right for a person's program, too much for a service, which supplies its own [`Host`] with the
/// minimal environment it wants its providers to start from.
///
/// `Run.timeout_ms` ends the program and every process it started (a job object on Windows, a process group on
/// Unix) and answers a [`Ran`] with no status; output past `Run.output_limit` ends them too and is a fault. A
/// program that exits but leaves a process behind is not done until that process ends. On Windows the program gets
/// no console window.
///
/// What it does not do: end a process that left the job or the group on its own (a daemon that starts its own
/// session), find programs anywhere but the person's `PATH`, or limit what the program may touch.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessHost;

const POLL: Duration = Duration::from_millis(10);

type Shared = Arc<Mutex<Vec<u8>>>;

impl Host for ProcessHost {
    fn run(&self, run: Run) -> Result<Value, ProviderError> {
        let mut command = Command::new(&run.program);
        command
            .args(&run.args)
            .stdin(if run.input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for var in &run.env {
            command.env(&var.name, var.value.expose());
        }
        for name in &run.remove_env {
            command.env_remove(name);
        }
        let mut command = CommandWrap::from(command);
        command.wrap(KillOnDrop);
        #[cfg(windows)]
        {
            // CREATE_NO_WINDOW
            command.wrap(process_wrap::std::CreationFlags(0x0800_0000));
            command.wrap(process_wrap::std::JobObject);
        }
        #[cfg(unix)]
        command.wrap(process_wrap::std::ProcessGroup::leader());
        let mut child = command
            .spawn()
            .map_err(|_| internal("the program could not be started"))?;

        if let (Some(input), Some(mut stdin)) = (run.input.as_ref(), child.stdin().take()) {
            let mut bytes = input.expose().clone().into_bytes();
            thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
                bytes.wipe();
            });
        }

        let limit = run
            .output_limit
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX));
        let over = Arc::new(AtomicBool::new(false));
        let out: Shared = Arc::default();
        let err: Shared = Arc::default();
        let readers = [
            child.stdout().take().map(|s| pump(s, &out, limit, &over)),
            child.stderr().take().map(|s| pump(s, &err, limit, &over)),
        ];

        let started = Instant::now();
        let deadline = run.timeout_ms.map(Duration::from_millis);
        let mut status = None;
        let mut stopped = false;
        loop {
            match child.try_wait() {
                Ok(Some(done)) => {
                    status = done.code();
                    break;
                }
                Ok(None) => {}
                Err(_) => return Err(internal("waiting for the program failed")),
            }
            let timed_out = deadline.is_some_and(|d| started.elapsed() >= d);
            if over.load(Ordering::Relaxed) || timed_out {
                let _ = child.start_kill();
                let _ = child.wait();
                stopped = true;
                break;
            }
            thread::sleep(POLL);
        }
        if !stopped {
            for reader in readers.into_iter().flatten() {
                let _ = reader.join();
            }
        }
        let mut output = take(&out);
        let mut error = take(&err);
        if over.load(Ordering::Relaxed) {
            output.wipe();
            error.wipe();
            return Err(internal("the program's output passed the limit"));
        }
        let mut ran = Ran::default();
        ran.status = status;
        ran.output = text(&mut output).into();
        ran.error = text(&mut error).into();
        ran.to_answer()
    }

    /// With the feature `http`: one exchange through the system's proxy and certificate verifier. Without it, the
    /// kind's default: unsupported.
    #[cfg(feature = "http")]
    fn fetch(&self, fetch: guacara_api::Fetch) -> Result<Value, ProviderError> {
        crate::fetch::fetch(fetch)
    }
}

fn pump<R: Read + Send + 'static>(
    mut source: R,
    sink: &Shared,
    limit: Option<usize>,
    over: &Arc<AtomicBool>,
) -> thread::JoinHandle<()> {
    let sink = Arc::clone(sink);
    let over = Arc::clone(over);
    thread::spawn(move || {
        let mut chunk = [0_u8; 4096];
        while let Ok(n) = source.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let mut held = sink.lock().unwrap_or_else(PoisonError::into_inner);
            held.extend_from_slice(&chunk[..n]);
            if limit.is_some_and(|l| held.len() > l) {
                over.store(true, Ordering::Relaxed);
                break;
            }
        }
        chunk.fill(0);
    })
}

fn take(shared: &Shared) -> Vec<u8> {
    core::mem::take(&mut *shared.lock().unwrap_or_else(PoisonError::into_inner))
}

fn text(bytes: &mut Vec<u8>) -> String {
    let text = String::from_utf8_lossy(bytes).into_owned();
    bytes.wipe();
    text
}
