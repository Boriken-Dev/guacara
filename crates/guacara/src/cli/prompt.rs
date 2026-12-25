//! Reading a secret: from standard input when it is not a terminal, else from a prompt that does not echo.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use std::io::{IsTerminal, Read, Write};

use guacara_api::guatiao::{Alloc, Secret, Text, Value};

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
}

impl Terminal {
    pub(crate) fn new(interrupted: Arc<AtomicBool>) -> Self {
        Self { interrupted }
    }
}

impl Asker for Terminal {
    fn ask(&self, ask: Ask) -> Asked {
        let what = match &ask.why {
            Some(why) => format!("{} ({why})", ask.title),
            None => ask.title.clone(),
        };
        match read_hidden(&what, &self.interrupted) {
            Ok(secret) => Text::new_in(Alloc::wiping(), secret.expose())
                .map(|text| Asked::Answered(Value::from(text)))
                .unwrap_or(Asked::Cancelled),
            Err(_) => Asked::Cancelled,
        }
    }
}
