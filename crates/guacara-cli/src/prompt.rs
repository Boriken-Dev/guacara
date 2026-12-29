//! Asking the person at the terminal: a secret a command needs, from standard input when it is not a terminal and else
//! from a prompt that does not echo; and the library's questions, which a command that serves asks at any moment.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::io::{IsTerminal, Read, Write};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use guacara_api::guatiao::{Alloc, Map, Secret, Text, TryAsRef, Value};
use zeroize::Zeroizing;

use super::{Context, Fail};
use guacara::{Ask, Asked, Asker};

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

/// A new secret for `what`, which a person types twice: a slip would keep them out of what it opens.
///
/// # Errors
///
/// As [`secret`]; wrong invocation when the two differ.
pub(crate) fn new_secret(context: &mut Context<'_>, what: &str) -> Result<Secret<String>, Fail> {
    let first = secret(context, what)?;
    if std::io::stdin().is_terminal() {
        let again = read_hidden(&format!("{what} again"), &context.interrupted)?;
        same(&first, &again)?;
    }
    Ok(first)
}

fn same(first: &Secret<String>, again: &Secret<String>) -> Result<(), Fail> {
    if first.expose() == again.expose() {
        return Ok(());
    }
    Err(Fail::usage(
        "the two are not the same, so nothing was changed",
    ))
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

/// Asks the person at the terminal. Built only when standard input and error are terminals.
pub(crate) struct Terminal {
    interrupted: Arc<AtomicBool>,
    /// One question at a time: a command that serves asks from many threads. Whether one was asked before.
    asking: Mutex<bool>,
}

/// How long a question may take from when it was asked, its turn included: whoever waits for it gives up not much
/// later, and a yes is for that request alone.
const ANSWERED_WITHIN: Duration = Duration::from_secs(120);
/// The least a person is given: a question whose turn comes later than that is not shown.
const LEAST: Duration = Duration::from_secs(5);
/// How long the keyboard has to be quiet before a question is shown.
const QUIET: Duration = Duration::from_millis(30);
/// The same after another question: a yes on its way to that one is not for this one.
const QUIET_BETWEEN: Duration = Duration::from_millis(700);
/// How often a waiting question looks whether the command was stopped.
const LOOK: Duration = Duration::from_millis(200);

impl Terminal {
    pub(crate) fn new(interrupted: Arc<AtomicBool>) -> Self {
        Self {
            interrupted,
            asking: Mutex::new(false),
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

/// A key, as far as a question tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Text(char),
    Enter,
    Back,
    /// Takes the whole line away.
    Clear,
    /// Ends the input, or the command: no answer.
    End,
    Interrupt,
    Other,
}

/// Where a question's keys come from.
trait Keys {
    /// The next key, `None` when none comes `within`.
    fn next(&mut self, within: Duration) -> std::io::Result<Option<Key>>;
}

/// The terminal giving each key as it is pressed and echoing none, until this is dropped.
struct Raw;

impl Raw {
    fn new() -> std::io::Result<Self> {
        crossterm::terminal::enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

impl Keys for Raw {
    fn next(&mut self, within: Duration) -> std::io::Result<Option<Key>> {
        use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, poll, read};
        if !poll(within)? {
            return Ok(None);
        }
        let Event::Key(key) = read()? else {
            return Ok(Some(Key::Other));
        };
        // Ctrl with Alt is how some keyboards type a character.
        let control = key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        Ok(Some(match key.code {
            _ if key.kind == KeyEventKind::Release => Key::Other,
            KeyCode::Char('c') if control => Key::Interrupt,
            KeyCode::Char('d') if control => Key::End,
            KeyCode::Char('u') if control => Key::Clear,
            KeyCode::Char('j' | 'm') if control => Key::Enter,
            KeyCode::Char('h') if control => Key::Back,
            KeyCode::Char(_) if control => Key::Other,
            KeyCode::Char(c) => Key::Text(c),
            KeyCode::Enter => Key::Enter,
            KeyCode::Backspace => Key::Back,
            KeyCode::Esc => Key::End,
            _ => Key::Other,
        }))
    }
}

/// How a question at the terminal ended.
#[derive(Debug, PartialEq, Eq)]
enum Typed {
    Line(Zeroizing<String>),
    Cancelled,
    Interrupted,
    TimedOut,
}

/// Shows `what` once no key was pressed for `quiet`, those pressed before it thrown away, and takes a line until `until`.
/// `echo` shows what is typed.
fn typed(
    keys: &mut dyn Keys,
    err: &mut dyn Write,
    what: &str,
    echo: bool,
    quiet: Duration,
    until: Instant,
    stop: &AtomicBool,
) -> std::io::Result<Typed> {
    while keys.next(quiet)?.is_some() {
        if Instant::now() >= until {
            return Ok(Typed::TimedOut);
        }
    }
    write!(err, "{what}: ")?;
    err.flush()?;
    // Room for what people type, so a secret is not left behind by a string that moved.
    let mut line = Zeroizing::new(String::with_capacity(1024));
    loop {
        if stop.load(Ordering::SeqCst) {
            return Ok(Typed::Interrupted);
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(Typed::TimedOut);
        }
        let shown = match keys.next(left.min(LOOK))? {
            None | Some(Key::Other) => continue,
            Some(Key::Enter) => return Ok(Typed::Line(line)),
            Some(Key::End) => return Ok(Typed::Cancelled),
            Some(Key::Interrupt) => return Ok(Typed::Interrupted),
            Some(Key::Text(c)) => {
                line.push(c);
                c.to_string()
            }
            Some(Key::Back) => match line.pop() {
                Some(_) => "\u{8} \u{8}".to_owned(),
                None => continue,
            },
            Some(Key::Clear) => {
                let erased = "\u{8} \u{8}".repeat(line.chars().count());
                line.clear();
                erased
            }
        };
        if echo {
            write!(err, "{shown}")?;
            err.flush()?;
        }
    }
}

/// Whether a line is a yes: `y` or `yes`, and nothing else is.
fn is_yes(line: &str) -> bool {
    let word = line.trim();
    word.eq_ignore_ascii_case("y") || word.eq_ignore_ascii_case("yes")
}

impl Asker for Terminal {
    fn ask(&self, ask: Ask) -> Asked {
        let until = Instant::now() + ANSWERED_WITHIN;
        let mut before = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
        if until.saturating_duration_since(Instant::now()) < LEAST {
            return Asked::TimedOut;
        }
        let mut what = match &ask.why {
            Some(why) => format!("{} ({why})", ask.title),
            None => ask.title.clone(),
        };
        let yes_or_no = is_yes_or_no(&ask.wants);
        if yes_or_no {
            what.push_str(" [y/N]");
        }
        let quiet = if core::mem::replace(&mut *before, true) {
            QUIET_BETWEEN
        } else {
            QUIET
        };
        let mut err = std::io::stderr();
        let answer = Raw::new().and_then(|mut keys| {
            typed(
                &mut keys,
                &mut err,
                &what,
                yes_or_no,
                quiet,
                until,
                &self.interrupted,
            )
        });
        let _ = writeln!(err);
        match answer {
            Ok(Typed::Line(line)) if yes_or_no => {
                if is_yes(&line) {
                    Asked::Answered(Value::from(true))
                } else {
                    Asked::Declined
                }
            }
            Ok(Typed::Line(line)) => Text::new_in(Alloc::wiping(), &line)
                .map(|text| Asked::Answered(Value::from(text)))
                .unwrap_or(Asked::Cancelled),
            Ok(Typed::TimedOut) => {
                let _ = writeln!(err, "guacara: nobody answered in time: refused");
                Asked::TimedOut
            }
            Ok(Typed::Interrupted) => {
                self.interrupted.store(true, Ordering::SeqCst);
                Asked::Cancelled
            }
            Ok(Typed::Cancelled) | Err(_) => Asked::Cancelled,
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::collections::VecDeque;

    use super::*;

    /// Keys pressed before the question, and after it. A `None` is a moment with none.
    struct Script {
        before: VecDeque<Key>,
        after: VecDeque<Option<Key>>,
        quiet: bool,
    }

    impl Keys for Script {
        fn next(&mut self, within: Duration) -> std::io::Result<Option<Key>> {
            if !self.quiet {
                let key = self.before.pop_front();
                self.quiet = key.is_none();
                return Ok(key);
            }
            if let Some(key) = self.after.pop_front() {
                return Ok(key);
            }
            std::thread::sleep(within);
            Ok(None)
        }
    }

    fn keys(text: &str) -> impl Iterator<Item = Key> + '_ {
        text.chars().map(|c| match c {
            '\n' => Key::Enter,
            '<' => Key::Back,
            '^' => Key::Clear,
            c => Key::Text(c),
        })
    }

    fn asked(before: &str, after: &str, echo: bool) -> (Typed, String) {
        let mut script = Script {
            before: keys(before).collect(),
            after: keys(after).map(Some).collect(),
            quiet: false,
        };
        let mut shown = Vec::new();
        let until = Instant::now() + Duration::from_millis(100);
        let stop = AtomicBool::new(false);
        let answer = typed(&mut script, &mut shown, "Sign", echo, QUIET, until, &stop).unwrap();
        (answer, String::from_utf8(shown).unwrap())
    }

    fn line(text: &str) -> Typed {
        Typed::Line(Zeroizing::new(text.to_owned()))
    }

    #[test]
    fn what_was_typed_before_a_question_answers_nothing() {
        for before in ["y\n", "yes\ny\n", "y"] {
            assert_eq!(
                asked(before, "", true),
                (Typed::TimedOut, "Sign: ".to_owned())
            );
            // The `y` left without its end is not the answer's either.
            assert_eq!(asked(before, "\n", true).0, line(""));
        }
        assert_eq!(asked("n\n", "y\n", true).0, line("y"));
    }

    /// Keys that come some time after the one before.
    struct Paced(VecDeque<(Duration, Key)>);

    impl Keys for Paced {
        fn next(&mut self, within: Duration) -> std::io::Result<Option<Key>> {
            match self.0.front_mut() {
                Some((after, _)) if *after > within => *after -= within,
                Some(_) => return Ok(self.0.pop_front().map(|(_, key)| key)),
                None => std::thread::sleep(within),
            }
            Ok(None)
        }
    }

    #[test]
    fn a_yes_on_its_way_to_one_question_does_not_answer_the_next() {
        let late = |quiet| {
            let pace = Duration::from_millis(300);
            let mut keys = Paced([(pace, Key::Text('y')), (pace, Key::Enter)].into());
            let until = Instant::now() + Duration::from_millis(100);
            let stop = AtomicBool::new(false);
            typed(&mut keys, &mut Vec::new(), "", true, quiet, until, &stop).unwrap()
        };
        assert_eq!(late(QUIET_BETWEEN), Typed::TimedOut);
        assert_eq!(late(QUIET), line("y"), "typed after it was shown");
    }

    #[test]
    fn a_question_nobody_answers_ends_by_itself() {
        let started = Instant::now();
        assert_eq!(asked("", "ye", true).0, Typed::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));
        for (key, end) in [
            (Key::End, Typed::Cancelled),
            (Key::Interrupt, Typed::Interrupted),
        ] {
            let mut script = Script {
                before: VecDeque::new(),
                after: [Some(Key::Text('y')), None, Some(Key::Other), Some(key)].into(),
                quiet: false,
            };
            let until = Instant::now() + Duration::from_secs(60);
            let stop = AtomicBool::new(false);
            let answer = typed(&mut script, &mut Vec::new(), "", true, QUIET, until, &stop);
            assert_eq!(answer.unwrap(), end);
            stop.store(true, Ordering::SeqCst);
            let answer = typed(&mut script, &mut Vec::new(), "", true, QUIET, until, &stop);
            assert_eq!(answer.unwrap(), Typed::Interrupted);
        }
    }

    #[test]
    fn a_new_secret_typed_differently_the_second_time_is_refused() {
        let secret = |text: &str| Secret::new(text.to_owned());
        assert!(same(&secret("one"), &secret("one")).is_ok());
        let refused = same(&secret("marker-1"), &secret("marker-2")).unwrap_err();
        assert!(!format!("{refused:?}").contains("marker"));
    }

    #[test]
    fn a_line_is_edited_and_a_secret_is_not_shown() {
        assert_eq!(asked("", "no^yx<es\n", true).0, line("yes"));
        let (answer, shown) = asked("", "hunter3<2\n", false);
        assert_eq!((answer, shown.as_str()), (line("hunter2"), "Sign: "));
        for (text, yes) in [
            ("y", true),
            (" YES ", true),
            ("", false),
            ("yep", false),
            ("n", false),
        ] {
            assert_eq!(is_yes(text), yes, "{text:?}");
        }
    }
}
