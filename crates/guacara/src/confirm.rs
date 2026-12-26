//! A yes or no of a person's, before something is used for another program or machine.

use guacara_api::Caller;
use guacara_api::guatiao::{Schema, TryAsRef, Value};

use crate::ask::{Ask, Asked};
use crate::guacara::Guacara;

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
