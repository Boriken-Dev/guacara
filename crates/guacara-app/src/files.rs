//! How many files the app may have open. Every program, machine and browser that asks takes some, and a vault's file must
//! still open beside them.

use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

/// More than every link takes at its most, and below what macOS allows a program to ask for (10240).
const ENOUGH: u64 = 4096;

/// Raises this process's limit to [`ENOUGH`], or as far as the system lets it. macOS starts a program with 256.
pub(crate) fn allow_enough() {
    let now = getrlimit(Resource::Nofile);
    let wanted = now.maximum.map_or(ENOUGH, |most| most.min(ENOUGH));
    if now.current.is_none_or(|current| current >= wanted) {
        return;
    }
    let raised = Rlimit {
        current: Some(wanted),
        maximum: now.maximum,
    };
    if let Err(error) = setrlimit(Resource::Nofile, raised) {
        tracing::warn!(%error, "the limit of open files stays as it is");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_limit_is_raised_and_a_higher_one_left() {
        let before = getrlimit(Resource::Nofile);
        let most = before.maximum.unwrap_or(u64::MAX);
        let set = |current| {
            setrlimit(
                Resource::Nofile,
                Rlimit {
                    current: Some(current),
                    maximum: before.maximum,
                },
            )
            .unwrap();
        };
        set(256.min(most));
        allow_enough();
        assert_eq!(getrlimit(Resource::Nofile).current, Some(ENOUGH.min(most)));
        if most > ENOUGH {
            set(ENOUGH + 1);
            allow_enough();
            assert_eq!(getrlimit(Resource::Nofile).current, Some(ENOUGH + 1));
        }
    }
}
