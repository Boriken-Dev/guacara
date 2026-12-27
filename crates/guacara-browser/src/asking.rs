//! The questions the link puts to the person in the app: one at a time, on the asking thread, with the app reading the
//! question and giving the answer from any other.

use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// How often a waiting question looks whether whoever asked is still there.
const LOOK: Duration = Duration::from_millis(200);

/// What the person is asked. What comes from an item or the browser is made fit for one line of a question
/// ([`guacara_api::question`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Subject {
    /// Whether to pair a browser. The code is the one the browser shows.
    Pair {
        /// What the browser calls itself.
        browser: String,
        /// Six digits, both sides'.
        code: String,
    },
    /// Whether to give a login to a page it does not plainly belong to.
    Fill {
        /// The paired browser.
        browser: String,
        /// The login's title.
        title: String,
        /// The vault it is in.
        vault: String,
        /// The page, as the browser reports it.
        site: String,
        /// The first hosts the login is saved for, at most [`MAX_LISTED`](guacara_api::question::MAX_LISTED).
        saved_for: Vec<String>,
        /// How many more there are.
        more_hosts: u32,
        /// Whether one of those is of the page's registered domain.
        related: bool,
        /// Whether the page is plain `http`, which anyone on the way can read.
        exposed: bool,
    },
    /// Where to save a login brought from a page.
    Save {
        /// What the paired browser calls itself.
        browser: String,
        /// The page, as the browser reports it.
        site: String,
        /// The user name, when there is one.
        username: Option<String>,
        /// Open, writable vaults, in choice order.
        vaults: Vec<String>,
        /// Logins offered after the vault choices.
        updates: Vec<UpdateLogin>,
        /// The preferred new-login choice: none beside a login to update.
        default_choice: Option<u32>,
    },
}

/// A login that can be updated, as shown to the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateLogin {
    /// The vault's name.
    pub vault: String,
    /// The item's id.
    pub item: String,
    /// The item's title.
    pub title: String,
}

/// A question that waits for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Question {
    /// What [`Asking::answer`] names it by.
    pub id: u32,
    /// What is asked.
    pub subject: Subject,
}

/// How a question ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Verdict {
    /// The person said yes.
    Yes,
    /// The zero-based save choice.
    Save(u32),
    /// The person said no.
    No,
    /// Nobody answered in time.
    TimedOut,
    /// Another question is waiting.
    Busy,
    /// Whoever asked has gone, or the link was turned off.
    Gone,
}

#[derive(Debug, Default)]
struct Inner {
    last: u32,
    waiting: Option<Question>,
    verdict: Option<Verdict>,
    shows: u32,
    closed: bool,
}

/// The question that waits, if one does.
#[derive(Debug, Default)]
pub struct Asking {
    inner: Mutex<Inner>,
    changed: Condvar,
}

impl Asking {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The question that waits for the person now.
    #[must_use]
    pub fn question(&self) -> Option<Question> {
        self.inner().waiting.clone()
    }

    /// Gives the person's answer. False when that question no longer waits.
    pub fn answer(&self, id: u32, yes: bool) -> bool {
        self.give(id, if yes { Verdict::Yes } else { Verdict::No })
    }

    /// Answers a save question. The choice indexes the vaults followed by the updates. None cancels.
    pub fn answer_save(&self, id: u32, choice: Option<u32>) -> bool {
        self.give(id, choice.map_or(Verdict::No, Verdict::Save))
    }

    fn give(&self, id: u32, verdict: Verdict) -> bool {
        let mut inner = self.inner();
        let waits = inner.verdict.is_none()
            && inner.waiting.as_ref().is_some_and(|question| {
                question.id == id
                    && match verdict {
                        Verdict::Save(_) => matches!(question.subject, Subject::Save { .. }),
                        Verdict::Yes => !matches!(question.subject, Subject::Save { .. }),
                        _ => true,
                    }
            });
        if waits {
            inner.verdict = Some(verdict);
            self.changed.notify_all();
        }
        waits
    }

    /// How many times a browser has asked for the app's window. It only grows (and wraps).
    #[must_use]
    pub fn shows(&self) -> u32 {
        self.inner().shows
    }

    pub(crate) fn show(&self) {
        let mut inner = self.inner();
        inner.shows = inner.shows.wrapping_add(1);
    }

    /// Asks and waits, at most `wait`, while `gone` says the asker is still there.
    pub(crate) fn ask(&self, subject: Subject, wait: Duration, gone: &dyn Fn() -> bool) -> Verdict {
        let mut inner = self.inner();
        if inner.closed {
            return Verdict::Gone;
        }
        if inner.waiting.is_some() {
            return Verdict::Busy;
        }
        inner.last = inner.last.wrapping_add(1);
        inner.verdict = None;
        inner.waiting = Some(Question {
            id: inner.last,
            subject,
        });
        let started = Instant::now();
        let verdict = loop {
            if inner.closed || gone() {
                break Verdict::Gone;
            }
            if let Some(verdict) = inner.verdict {
                break verdict;
            }
            let Some(left) = wait.checked_sub(started.elapsed()) else {
                break Verdict::TimedOut;
            };
            inner = self
                .changed
                .wait_timeout(inner, left.min(LOOK))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        };
        inner.waiting = None;
        inner.verdict = None;
        verdict
    }

    /// Withdraws the question that waits and takes no other.
    pub(crate) fn close(&self) {
        self.inner().closed = true;
        self.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    fn pair() -> Subject {
        Subject::Pair {
            browser: "a browser".to_string(),
            code: "123 456".to_string(),
        }
    }

    fn waiting(asking: &Asking) -> Question {
        loop {
            if let Some(question) = asking.question() {
                return question;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn an_answer_ends_the_question_it_names_and_no_other() {
        for yes in [true, false] {
            let asking = Asking::default();
            thread::scope(|scope| {
                let asked = scope.spawn(|| asking.ask(pair(), LONG, &|| false));
                let question = waiting(&asking);
                assert!(!asking.answer(question.id.wrapping_add(1), true));
                assert_eq!(asking.ask(pair(), LONG, &|| false), Verdict::Busy);
                assert!(asking.answer(question.id, yes));
                let verdict = if yes { Verdict::Yes } else { Verdict::No };
                assert_eq!(asked.join().unwrap(), verdict);
                assert!(asking.question().is_none());
                assert!(!asking.answer(question.id, true), "it was answered");
            });
        }
    }

    #[test]
    fn a_question_ends_by_time_by_its_asker_and_by_closing() {
        let asking = Asking::default();
        let short = Duration::from_millis(20);
        assert_eq!(asking.ask(pair(), short, &|| false), Verdict::TimedOut);
        let gone = AtomicBool::new(false);
        thread::scope(|scope| {
            let asked = scope.spawn(|| asking.ask(pair(), LONG, &|| gone.load(Ordering::SeqCst)));
            waiting(&asking);
            gone.store(true, Ordering::SeqCst);
            assert_eq!(asked.join().unwrap(), Verdict::Gone);
            let asked = scope.spawn(|| asking.ask(pair(), LONG, &|| false));
            waiting(&asking);
            asking.close();
            assert_eq!(asked.join().unwrap(), Verdict::Gone);
        });
        assert_eq!(asking.ask(pair(), LONG, &|| false), Verdict::Gone);
    }
}
