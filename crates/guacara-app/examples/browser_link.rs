//! The app's side of the browser link with no window: `browser_link <configuration>`. The extension's end-to-end test
//! drives it, and stands in for the person.
//!
//! It serves until its input ends. Each line of input is a command: `unlock <vault> <password>`, `lock <vault>`,
//! `yes` or `no` (the answer to the question that waits), `save <choice>` (where a login goes), `forget` (every paired
//! browser). It prints `ready`, then each question once, as JSON.
#![allow(clippy::std_instead_of_core, clippy::std_instead_of_alloc)]

use std::error::Error;
use std::io::{BufRead as _, Write as _};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use guacara_app::{App, AppProvider, AppSettings, Unlocking};
use guatiao::Secret;
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

fn main() -> Result<(), Box<dyn Error>> {
    let app = AppProvider::try_from(AppSettings {
        config: std::env::args().nth(1),
        ..AppSettings::default()
    })?;
    let served = app.serve_browsers(true)?;
    if let Some(why) = served.why {
        return Err(why.into());
    }

    let (say, said) = channel();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if say.send(line).is_err() {
                return;
            }
        }
    });
    tell("ready")?;
    let mut last = None;
    loop {
        match said.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => obey(&app, &line)?,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        if let Some(question) = app.browsers()?.question
            && last != Some(question.id)
        {
            last = Some(question.id);
            tell(&json::to_string_of(&question, Presentation::new())?)?;
        }
    }
}

fn obey(app: &AppProvider, line: &str) -> Result<(), Box<dyn Error>> {
    let words: Vec<&str> = line.split_whitespace().collect();
    match words[..] {
        ["unlock", vault, password] => {
            let request = Unlocking {
                secret: Some(Secret::new(password.to_owned())),
                input: None,
            };
            app.unlock(vault, request)?;
        }
        ["lock", vault] => {
            app.lock(vault)?;
        }
        [answer @ ("yes" | "no")] => {
            if let Some(question) = app.browsers()?.question {
                app.answer_browser(question.id, answer == "yes")?;
            }
        }
        ["save", choice] => {
            if let Some(question) = app.browsers()?.question {
                app.answer_browser_save(question.id, choice.parse()?)?;
            }
        }
        ["forget"] => {
            for browser in app.browsers()?.paired {
                app.forget_browser(&browser.peer)?;
            }
        }
        _ => return Err("a command it does not know".into()),
    }
    Ok(())
}

fn tell(line: &str) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}
