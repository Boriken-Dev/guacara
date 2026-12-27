//! Which programs the person may be asked to let in now. A program makes itself another key whenever it likes, so what is
//! counted is where it runs from: after a no it waits, longer after each.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use core::time::Duration;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// The most programs that are asked about at once.
const MOST_AT_ONCE: usize = 4;
/// The most places programs run from that are remembered; the one that may ask again soonest is forgotten first.
const MOST: usize = 256;
/// How long a program waits after a first no, and how many times longer after each that follows.
const RESTS: Duration = Duration::from_secs(60);
const LONGER: u32 = 5;
const RESTS_AT_MOST: Duration = Duration::from_secs(24 * 60 * 60);

/// Where a program runs from, when the system says.
type Place = Option<String>;

#[derive(Default)]
struct Asked {
    now: bool,
    noes: u32,
    not_before: Option<Instant>,
}

impl Asked {
    fn may_ask(&self) -> bool {
        !self.now && self.not_before.is_none_or(|then| then <= Instant::now())
    }
}

#[derive(Default)]
pub(crate) struct Introductions(Mutex<BTreeMap<Place, Asked>>);

/// The one question about programs of a place, until this is dropped.
pub(crate) struct Turn {
    all: Arc<Introductions>,
    place: Place,
}

impl Introductions {
    fn places(&self) -> MutexGuard<'_, BTreeMap<Place, Asked>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The turn to ask about a program that runs from `place`; `None` while another of it is asked about, while it waits
    /// after a no, and when too many programs are asked about.
    pub(crate) fn begin(self: &Arc<Self>, place: Option<&str>) -> Option<Turn> {
        let place = place.map(ToOwned::to_owned);
        let mut places = self.places();
        if places.values().filter(|asked| asked.now).count() >= MOST_AT_ONCE
            || places.get(&place).is_some_and(|asked| !asked.may_ask())
        {
            return None;
        }
        if places.len() >= MOST && !places.contains_key(&place) {
            let soonest = places
                .iter()
                .filter(|(_, asked)| !asked.now)
                .min_by_key(|(_, asked)| asked.not_before)
                .map(|(place, _)| place.clone());
            if let Some(soonest) = soonest {
                places.remove(&soonest);
            }
        }
        places.entry(place.clone()).or_default().now = true;
        drop(places);
        Some(Turn {
            all: Arc::clone(self),
            place,
        })
    }

    /// Lets programs that run from `place` ask again at once: the person said so.
    pub(crate) fn forget(&self, place: Option<&str>) {
        if let Some(asked) = self.places().get_mut(&place.map(ToOwned::to_owned)) {
            asked.noes = 0;
            asked.not_before = None;
        }
    }
}

impl Turn {
    /// The person said no, or nothing in time.
    pub(crate) fn refused(self) {
        if let Some(asked) = self.all.places().get_mut(&self.place) {
            let rests = RESTS.saturating_mul(LONGER.saturating_pow(asked.noes));
            asked.noes = asked.noes.saturating_add(1);
            asked.not_before = Some(Instant::now() + rests.min(RESTS_AT_MOST));
        }
    }

    pub(crate) fn allowed(self) {
        self.all.forget(self.place.as_deref());
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(asked) = self.all.places().get_mut(&self.place) {
            asked.now = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::vec::Vec;

    use super::*;

    fn waits(all: &Introductions, place: &str) -> Duration {
        let places = all.places();
        let then = places[&Some(place.to_owned())].not_before.expect("a wait");
        then.saturating_duration_since(Instant::now())
    }

    #[test]
    fn a_program_waits_longer_after_each_no_and_keeps_no_other_waiting() {
        let all = Arc::<Introductions>::default();
        let one = all.begin(Some("/a")).unwrap();
        assert!(all.begin(Some("/a")).is_none(), "one at a time");
        let other = all.begin(Some("/b")).expect("another program");
        one.refused();
        drop(other);
        assert!(all.begin(Some("/a")).is_none());
        assert!(all.begin(Some("/b")).is_some(), "it was not refused");
        let first = waits(&all, "/a");
        assert!(first <= RESTS && first > RESTS / 2);

        all.places()
            .get_mut(&Some("/a".to_owned()))
            .unwrap()
            .not_before = None;
        all.begin(Some("/a")).unwrap().refused();
        assert!(waits(&all, "/a") > RESTS * 4);
        all.forget(Some("/a"));
        all.begin(Some("/a")).unwrap().allowed();
        all.begin(Some("/a")).unwrap().refused();
        assert!(waits(&all, "/a") <= RESTS, "it begins again after a yes");
    }

    #[test]
    fn what_is_asked_at_once_and_remembered_has_an_end() {
        let all = Arc::<Introductions>::default();
        let turns: Vec<_> = (0..MOST_AT_ONCE)
            .map(|n| all.begin(Some(&format!("/{n}"))).unwrap())
            .collect();
        assert!(all.begin(None).is_none());
        for turn in turns {
            turn.refused();
        }
        for n in 0..2 * MOST {
            all.begin(Some(&format!("/more/{n}"))).unwrap().refused();
        }
        assert_eq!(all.places().len(), MOST);
        assert!(all.begin(None).is_some());
    }
}
