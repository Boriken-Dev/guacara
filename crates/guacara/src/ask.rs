//! The host's callback for a person. The library never prompts: with no [`Asker`], or a caller nobody sits behind, a
//! locked instance answers `Locked` with `needs_person` and the call returns at once.

use guacara_api::Caller;
use guacara_api::guatiao::{Schema, TryAsRef, Value};

use crate::guacara::Guacara;

/// What the library wants from a person.
#[derive(Debug)]
#[non_exhaustive]
pub struct Ask {
    /// A line for the person: what is being unlocked.
    pub title: String,
    /// A Guatiao schema of what is wanted: a sensitive string for a secret, an object for a form, a boolean for a yes
    /// or no.
    pub wants: Value,
    /// The instance it is for.
    pub instance: String,
    /// The item it is for, when it is for one.
    pub item: Option<String>,
    /// Why the provider says it is locked, when it said.
    pub why: Option<String>,
}

/// What the person did.
#[derive(Debug)]
#[non_exhaustive]
pub enum Asked {
    /// They answered. The value is sensitive: text for a secret, an object for a form. To a yes or no, only `true` is
    /// a yes.
    Answered(Value),
    /// They chose not to answer.
    Declined,
    /// They closed the question.
    Cancelled,
    /// They did not answer in time.
    TimedOut,
    /// Nobody could be asked.
    Nobody,
}

/// The host's way to ask a person. Called from the thread that called the library, which waits for the answer.
pub trait Asker: Send + Sync {
    /// Asks, and answers one of [`Asked`]. Never to be called for a caller that is not attended.
    fn ask(&self, ask: Ask) -> Asked;
}

/// What a person said to a yes or no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Confirmed {
    Yes,
    No,
    Nobody,
}

impl Confirmed {
    /// Why it is not a yes, for a record of the request.
    pub(crate) fn why(self) -> &'static str {
        match self {
            Self::Yes => "",
            Self::No => "the person did not allow it",
            Self::Nobody => "it needs a person's word and nobody can be asked",
        }
    }
}

impl Guacara {
    /// Asks the person behind `caller` a yes or no about `item` of `instance`. What is not a plain yes is a no.
    pub(crate) fn confirm(
        &self,
        caller: &Caller,
        title: String,
        instance: &str,
        item: &str,
        why: String,
    ) -> Confirmed {
        let Some(asker) = self.asker.as_ref().filter(|_| caller.attended) else {
            return Confirmed::Nobody;
        };
        let asked = asker.ask(Ask {
            title,
            wants: <bool as Schema>::schema().unwrap_or_else(|_| Value::null()),
            instance: instance.to_owned(),
            item: Some(item.to_owned()),
            why: Some(why),
        });
        match asked {
            Asked::Answered(value) if TryAsRef::<bool>::try_as_ref(&value) == Some(&true) => {
                Confirmed::Yes
            }
            Asked::Nobody => Confirmed::Nobody,
            _ => Confirmed::No,
        }
    }
}
