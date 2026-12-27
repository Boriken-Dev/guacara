//! The requests of programs and machines that wait for the person: any number wait, each on the thread that asks, and
//! one at a time is put to the person.

use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use crate::model::{Request, Wants};
use crate::serving::Given;

/// How long a request waits. The other machine gives up later than this (`guacara_link::ANSWER_WITHIN`), so a yes is
/// never given to nobody.
pub(crate) const WAIT: Duration = Duration::from_secs(120);
/// How often a waiting request looks whether what it was asked under still stands.
const LOOK: Duration = Duration::from_millis(250);
/// The most requests of one program or machine that wait; one more is refused.
const MOST: usize = 16;

/// How a request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Yes,
    /// To a program that asked to be allowed, with what it was given.
    Allowed(Given),
    No,
    TimedOut,
    /// What it was asked under no longer stands, or too many wait.
    Withdrawn,
}

struct Waiting {
    request: Request,
    verdict: Option<Verdict>,
}

/// Who asks: a request's machine or program.
fn source(request: &Request) -> (Option<&str>, Option<&str>) {
    let id = request
        .machine_id
        .as_deref()
        .or(request.program_id.as_deref());
    (id, request.program.as_deref())
}

#[derive(Default)]
struct Inner {
    last: u32,
    waiting: Vec<Waiting>,
    /// The one put to the person.
    shown: Option<u32>,
    /// Whose request was put to the person last.
    turn: Option<(Option<String>, Option<String>)>,
}

impl Inner {
    /// The request to show: the one that is shown while it waits, else the oldest, of another source than the last when
    /// one waits, so that no machine keeps the others from being seen.
    fn show(&mut self) -> Option<&Request> {
        let open = |each: &&Waiting| each.verdict.is_none();
        let still = self
            .waiting
            .iter()
            .filter(open)
            .any(|each| Some(each.request.id) == self.shown);
        if !still {
            let last = self
                .turn
                .as_ref()
                .map(|(machine, program)| (machine.as_deref(), program.as_deref()));
            let next = self
                .waiting
                .iter()
                .filter(open)
                .find(|each| Some(source(&each.request)) != last)
                .or_else(|| self.waiting.iter().find(open))
                .map(|each| &each.request);
            self.shown = next.map(|request| request.id);
            if let Some(request) = next {
                let (id, program) = source(request);
                self.turn = Some((id.map(String::from), program.map(String::from)));
            }
        }
        self.waiting
            .iter()
            .map(|each| &each.request)
            .find(|request| Some(request.id) == self.shown)
    }
}

/// The requests that wait.
#[derive(Default)]
pub(crate) struct Requests {
    inner: Mutex<Inner>,
    changed: Condvar,
}

impl Requests {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The request to put to the person, how many more wait, and how many of those are of the same source.
    pub(crate) fn shown(&self) -> Option<(Request, u32, u32)> {
        let mut inner = self.inner();
        let request = inner.show()?.clone();
        let others = || {
            inner
                .waiting
                .iter()
                .filter(|each| each.verdict.is_none() && each.request.id != request.id)
        };
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let behind = count(others().count());
        let same = count(
            others()
                .filter(|each| source(&each.request) == source(&request))
                .count(),
        );
        Some((request, behind, same))
    }

    /// Gives the person's answer. It counts only for the request that is shown: no other can have been read. A program is
    /// not allowed by it: that says what it may use ([`Requests::allow`]).
    pub(crate) fn answer(&self, id: u32, yes: bool) {
        let verdict = if yes { Verdict::Yes } else { Verdict::No };
        self.say(id, verdict, |wants| !yes || wants != Wants::Allow);
    }

    /// Allows the program whose request is shown.
    pub(crate) fn allow(&self, id: u32, given: Given) {
        self.say(id, Verdict::Allowed(given), |wants| wants == Wants::Allow);
    }

    fn say(&self, id: u32, verdict: Verdict, answers: impl Fn(Wants) -> bool) {
        let mut inner = self.inner();
        if inner.shown != Some(id) {
            return;
        }
        for each in &mut inner.waiting {
            if each.request.id == id && each.verdict.is_none() && answers(each.request.wants) {
                each.verdict = Some(verdict);
            }
        }
        self.changed.notify_all();
    }

    /// Refuses the shown request and every other that waits of its machine or program.
    pub(crate) fn refuse_all(&self, id: u32) {
        let mut inner = self.inner();
        let Some(of) = inner
            .waiting
            .iter()
            .find(|each| each.request.id == id)
            .map(|each| each.request.clone())
        else {
            return;
        };
        for each in &mut inner.waiting {
            if each.verdict.is_none() && source(&each.request) == source(&of) {
                each.verdict = Some(Verdict::No);
            }
        }
        self.changed.notify_all();
    }

    /// Wakes every request that waits, to look whether it still stands.
    pub(crate) fn look_again(&self) {
        self.changed.notify_all();
    }

    /// Puts `request` to the person and waits, at most `wait`, while `stands` says it still may be answered.
    pub(crate) fn ask(
        &self,
        mut request: Request,
        wait: Duration,
        stands: &dyn Fn() -> bool,
    ) -> Verdict {
        let id = {
            let mut inner = self.inner();
            let held = inner
                .waiting
                .iter()
                .filter(|each| source(&each.request) == source(&request))
                .count();
            if held >= MOST {
                return Verdict::Withdrawn;
            }
            inner.last = inner.last.wrapping_add(1);
            request.id = inner.last;
            let id = request.id;
            inner.waiting.push(Waiting {
                request,
                verdict: None,
            });
            id
        };
        let started = Instant::now();
        let verdict = loop {
            // Asked without the lock: it reads the settings.
            let stands = stands();
            let inner = self.inner();
            let said = inner
                .waiting
                .iter()
                .find(|each| each.request.id == id)
                .and_then(|each| each.verdict);
            match said {
                _ if !stands => break Verdict::Withdrawn,
                Some(verdict) => break verdict,
                None => {}
            }
            let Some(left) = wait.checked_sub(started.elapsed()) else {
                break Verdict::TimedOut;
            };
            drop(
                self.changed
                    .wait_timeout(inner, left.min(LOOK))
                    .unwrap_or_else(PoisonError::into_inner),
            );
        };
        self.inner().waiting.retain(|each| each.request.id != id);
        verdict
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::string::ToString;
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    use guacara::Access;

    use super::*;

    fn from(machine: &str) -> Request {
        Request {
            id: 0,
            wants: Wants::Sign,
            machine: Some(machine.to_string()),
            machine_id: Some(format!("sha256:{machine}")),
            program: None,
            program_id: None,
            program_path: None,
            vault: "vault".to_string(),
            item: "key".to_string(),
            title: None,
            renamed: None,
            sites: None,
            kind: None,
            fields: Vec::new(),
            private_key: false,
            becomes: None,
            dropped: Vec::new(),
        }
    }

    fn until<T>(mut look: impl FnMut() -> Option<T>) -> T {
        let started = Instant::now();
        loop {
            if let Some(found) = look() {
                return found;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "it never came");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn waiting(requests: &Requests, many: usize) {
        until(|| (requests.inner().waiting.len() == many).then_some(()));
    }

    fn machine(requests: &Requests) -> String {
        requests
            .shown()
            .and_then(|(request, _, _)| request.machine)
            .expect("one is shown")
    }

    #[test]
    fn one_is_shown_at_a_time_and_only_it_is_answered() {
        let requests = Requests::default();
        thread::scope(|scope| {
            let first = scope.spawn(|| requests.ask(from("laptop"), WAIT, &|| true));
            waiting(&requests, 1);
            let second = scope.spawn(|| requests.ask(from("laptop"), WAIT, &|| true));
            waiting(&requests, 2);
            let (shown, behind, same) = requests.shown().unwrap();
            assert_eq!((shown.id, behind, same), (1, 1, 1));
            requests.answer(2, true);
            assert_eq!(requests.shown().unwrap().0.id, 1, "it was not on screen");
            requests.answer(1, true);
            assert_eq!(first.join().unwrap(), Verdict::Yes);
            assert_eq!(requests.shown().unwrap().0.id, 2);
            requests.answer(1, true);
            requests.answer(2, false);
            assert_eq!(second.join().unwrap(), Verdict::No);
            assert!(requests.shown().is_none());
        });
    }

    #[test]
    fn a_machine_that_asks_a_lot_does_not_hide_another_and_is_refused_at_once() {
        let requests = Requests::default();
        thread::scope(|scope| {
            let many: Vec<_> = (1..=MOST)
                .map(|at| {
                    let asked = scope.spawn(|| requests.ask(from("laptop"), WAIT, &|| true));
                    waiting(&requests, at);
                    asked
                })
                .collect();
            assert_eq!(
                requests.ask(from("laptop"), WAIT, &|| true),
                Verdict::Withdrawn,
                "one more than it may"
            );
            let other = scope.spawn(|| requests.ask(from("tablet"), WAIT, &|| true));
            waiting(&requests, MOST + 1);
            let (first, behind, same) = requests.shown().unwrap();
            assert_eq!(first.machine.as_deref(), Some("laptop"));
            assert_eq!((behind, same), (16, 15));
            requests.answer(first.id, false);
            until(|| (machine(&requests) == "tablet").then_some(()));
            let (shown, _, _) = requests.shown().unwrap();
            requests.answer(shown.id, true);
            assert_eq!(other.join().unwrap(), Verdict::Yes);
            let (shown, _, _) = requests.shown().unwrap();
            requests.refuse_all(shown.id);
            for asked in many {
                assert_eq!(asked.join().unwrap(), Verdict::No);
            }
            assert!(requests.shown().is_none());
        });
    }

    #[test]
    fn a_program_is_allowed_only_with_what_it_may_use() {
        let requests = Requests::default();
        let asks = Request {
            wants: Wants::Allow,
            ..from("tool")
        };
        let given = Given {
            access: Access::Read,
            confirm: false,
        };
        thread::scope(|scope| {
            let program = scope.spawn(|| requests.ask(asks, WAIT, &|| true));
            waiting(&requests, 1);
            assert_eq!(requests.shown().unwrap().0.id, 1);
            requests.answer(1, true);
            assert!(requests.shown().is_some(), "a yes alone allows nothing");
            requests.allow(1, given);
            assert_eq!(program.join().unwrap(), Verdict::Allowed(given));
            let read = scope.spawn(|| requests.ask(from("laptop"), WAIT, &|| true));
            waiting(&requests, 1);
            assert_eq!(requests.shown().unwrap().0.id, 2);
            requests.allow(2, given);
            assert!(requests.shown().is_some(), "it did not ask to be allowed");
            requests.answer(2, false);
            assert_eq!(read.join().unwrap(), Verdict::No);
        });
    }

    #[test]
    fn a_request_ends_by_time_and_when_what_it_stood_on_is_gone() {
        let requests = Requests::default();
        let short = Duration::from_millis(20);
        assert_eq!(
            requests.ask(from("laptop"), short, &|| true),
            Verdict::TimedOut
        );
        let stands = AtomicBool::new(true);
        thread::scope(|scope| {
            let asked = scope
                .spawn(|| requests.ask(from("laptop"), WAIT, &|| stands.load(Ordering::SeqCst)));
            waiting(&requests, 1);
            // A yes given to what no longer stands is none.
            stands.store(false, Ordering::SeqCst);
            let id = requests.shown().map(|(request, _, _)| request.id);
            requests.answer(id.unwrap_or_default(), true);
            assert_eq!(asked.join().unwrap(), Verdict::Withdrawn);
        });
    }
}
