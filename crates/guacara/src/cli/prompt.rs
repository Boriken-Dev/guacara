//! Reading a secret: from standard input when it is not a terminal, else from a prompt that does not echo.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::io::{IsTerminal, Read, Write};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use guacara_api::guatiao::{Alloc, Map, Secret, Text, TryAsRef, Value};

use super::{Context, Fail};
use crate::{Ask, Asked, Asker};

/// A secret for `what`. Never from an argument.
///
/// # Errors
///
/// Wrong invocation when standard input is a terminal and prompting is off; interrupted when the prompt is.
pub(crate) fn secret(context: &mut Context<'_>, what: &str) -> Result<Secret<String>, Fail> {
    if !std::io::stdin().is_terminal() {
        let mut text = String::new();
        std::io::stdin().lock().read_to_string(&mut text)?;
        if text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        return Ok(Secret::new(text));
    }
    if !context.prompting {
        return Err(Fail::usage(format!(
            "no {what} on standard input, and prompting is off"
        )));
    }
    read_hidden(what, &context.interrupted)
}

fn read_hidden(what: &str, interrupted: &AtomicBool) -> Result<Secret<String>, Fail> {
    let mut err = std::io::stderr();
    let _ = write!(err, "{what}: ");
    let _ = err.flush();
    match rpassword::read_password() {
        Ok(text) => Ok(Secret::new(text)),
        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
            interrupted.store(true, Ordering::SeqCst);
            Err(Fail::new(super::INTERRUPTED, "interrupted"))
        }
        Err(error) => Err(error.into()),
    }
}

/// Asks the person at the terminal, without echo. Built only when standard input and error are terminals.
pub(crate) struct Terminal {
    interrupted: Arc<AtomicBool>,
    /// One question at a time: a command that serves asks from many threads.
    asking: Mutex<()>,
}

/// How long a yes stands for the request it was asked about: one given later is for a request that is over.
const ANSWERED_WITHIN: Duration = Duration::from_secs(120);

impl Terminal {
    pub(crate) fn new(interrupted: Arc<AtomicBool>) -> Self {
        Self {
            interrupted,
            asking: Mutex::new(()),
        }
    }
}

/// Whether `wants` is the schema of a boolean.
fn is_yes_or_no(wants: &Value) -> bool {
    TryAsRef::<Map>::try_as_ref(wants)
        .and_then(|schema| schema.get("type"))
        .and_then(TryAsRef::<str>::try_as_ref)
        == Some("boolean")
}

/// Asks a yes or no at the terminal; only `y` or `yes` is a yes.
fn yes_or_no(what: &str) -> Asked {
    let asked = Instant::now();
    let mut err = std::io::stderr();
    let _ = write!(err, "{what} [y/N]: ");
    let _ = err.flush();
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => return Asked::Cancelled,
        Ok(_) if asked.elapsed() > ANSWERED_WITHIN => {
            let _ = writeln!(err, "that came too late: the request was refused");
            return Asked::TimedOut;
        }
        Ok(_) => {}
    }
    let word = line.trim();
    if word.eq_ignore_ascii_case("y") || word.eq_ignore_ascii_case("yes") {
        Asked::Answered(Value::from(true))
    } else {
        Asked::Declined
    }
}

impl Asker for Terminal {
    fn ask(&self, ask: Ask) -> Asked {
        let _one = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        let what = match &ask.why {
            Some(why) => format!("{} ({why})", ask.title),
            None => ask.title.clone(),
        };
        if is_yes_or_no(&ask.wants) {
            return yes_or_no(&what);
        }
        match read_hidden(&what, &self.interrupted) {
            Ok(secret) => Text::new_in(Alloc::wiping(), secret.expose())
                .map(|text| Asked::Answered(Value::from(text)))
                .unwrap_or(Asked::Cancelled),
            Err(_) => Asked::Cancelled,
        }
    }
}
