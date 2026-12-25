//! What every provider of secrets passes: a host that runs no program, and the contract written as functions.
//!
//! Each function of [`suite`] takes the provider as a `&dyn SecretProvider` and a [`Setup`] saying what the
//! provider under test is, and panics when the contract is broken. A provider that can do a thing is asked to do
//! it; one that cannot is asked, and must answer unsupported. [`suite::run_all`] runs them in order against one
//! provider, which each leaves unlocked and holding nothing the suite made.
//!
//! A panic message names the step and never a value.

use alloc::string::String;

use guatiao::Value;
use guatiao::library::ProviderError;

use crate::error::unsupported;
use crate::kinds::Host;
use crate::model::Run;

/// A [`Host`] that runs no program: every `run` answers unsupported.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoHost;

impl Host for NoHost {
    fn run(&self, run: Run) -> Result<Value, ProviderError> {
        let _ = run;
        Err(unsupported("this host runs no program"))
    }
}

/// What the provider under test is, beyond what its `describe` says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Setup {
    /// What unlocks it, for a provider that starts locked; absent for one that is not locked when built.
    pub password: Option<String>,
    /// An item it holds that offers actions, for a provider that says it can act.
    pub lendable: Option<String>,
}

impl Setup {
    /// A provider that is never locked and offers no actions.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// This, for a provider that starts locked and is unlocked by `password`.
    #[must_use]
    pub fn with_password(mut self, password: impl Into<String>) -> Self {
        self.password = Some(password.into());
        self
    }

    /// This, for a provider whose item `item` offers actions.
    #[must_use]
    pub fn with_lendable(mut self, item: impl Into<String>) -> Self {
        self.lendable = Some(item.into());
        self
    }
}

/// The contract, as functions that panic when a provider breaks it.
pub mod suite {
    use alloc::format;
    use alloc::string::{String, ToString};
    use alloc::vec;
    use alloc::vec::Vec;

    use super::{NoHost, Setup, caller};
    use crate::answer::Answer;
    use crate::error::is_unsupported;
    use crate::kinds::SecretProvider;
    use crate::model::{
        Acted, Acting, Field, ItemInfo, Listed, Listing, LockState, Outcome, Read, Reading,
        Removing, Unlocking, Writing, Written,
    };

    /// An item no provider holds.
    const NOBODY: &str = "guacara-suite/no-such-item";

    /// Runs every function of the suite, in order.
    ///
    /// # Panics
    ///
    /// When the provider breaks the contract.
    pub fn run_all(provider: &dyn SecretProvider, setup: &Setup) {
        describe_is_stable(provider);
        an_unknown_item_reads_as_missing(provider, setup);
        a_locked_provider_answers_locked(provider, setup);
        a_write_then_a_read_returns_the_fields(provider, setup);
        a_stale_revision_conflicts_and_leaves_the_value(provider, setup);
        removing_what_is_not_there_answers_missing(provider, setup);
        a_listing_never_holds_a_value_and_pages(provider, setup);
        an_action_in_a_listing_runs_and_changes_the_status(provider, setup);
        a_slot_the_provider_does_not_offer_answers_unsupported(provider, setup);
    }

    /// Unlocks the provider when it is locked.
    ///
    /// # Panics
    ///
    /// When it is locked and the setup names nothing that unlocks it, or it stays locked.
    pub fn open(provider: &dyn SecretProvider, setup: &Setup) {
        let lock = provider.state(&NoHost).expect("state answers");
        match lock.state {
            LockState::Unlocked => {}
            LockState::Locked => {
                let password = setup
                    .password
                    .as_deref()
                    .expect("a provider that starts locked needs the setup to name its password");
                let request = Unlocking {
                    secret: Some(password.to_string().into()),
                    caller: caller(),
                    ..Unlocking::default()
                };
                provider
                    .unlock(request, &NoHost)
                    .expect("the right secret unlocks it");
            }
            _ => panic!("the provider cannot answer here: it is unavailable"),
        }
        assert_eq!(
            provider.state(&NoHost).expect("state answers").state,
            LockState::Unlocked,
            "it is unlocked once unlocked"
        );
    }

    fn read(provider: &dyn SecretProvider, item: &str, fields: &[&str]) -> Read {
        let request = Reading {
            item: item.to_string(),
            fields: fields.iter().map(|name| (*name).to_string()).collect(),
            caller: caller(),
        };
        let answer = provider.read(request, &NoHost).expect("read answers");
        Read::from_answer(&answer).expect("a read answers a Read")
    }

    fn write(
        provider: &dyn SecretProvider,
        item: &str,
        fields: &[(&str, &str)],
        expect: Option<&str>,
    ) -> Written {
        let request = Writing {
            item: item.to_string(),
            fields: fields.iter().map(|(n, v)| Field::new(*n, *v)).collect(),
            expect: expect.map(ToString::to_string),
            caller: caller(),
        };
        let answer = provider.write(request, &NoHost).expect("write answers");
        Written::from_answer(&answer).expect("a write answers a Written")
    }

    fn remove(provider: &dyn SecretProvider, item: &str, expect: Option<&str>) -> Written {
        let request = Removing {
            item: item.to_string(),
            expect: expect.map(ToString::to_string),
            caller: caller(),
        };
        provider.remove(request, &NoHost).expect("remove answers")
    }

    fn list(
        provider: &dyn SecretProvider,
        query: Option<&str>,
        after: Option<&str>,
        limit: Option<u32>,
    ) -> Listed {
        let request = Listing {
            query: query.map(ToString::to_string),
            after: after.map(ToString::to_string),
            limit,
            caller: caller(),
        };
        provider.list(request, &NoHost).expect("list answers")
    }

    /// Every id the provider lists, a page of `limit` at a time.
    fn listed_ids(provider: &dyn SecretProvider, query: Option<&str>, limit: u32) -> Vec<ItemInfo> {
        let mut items = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..10_000 {
            let page = list(provider, query, after.as_deref(), Some(limit));
            assert_eq!(page.outcome, Outcome::Done, "an unlocked provider lists");
            assert!(
                page.items.len() <= limit as usize,
                "a page holds no more than the limit"
            );
            items.extend(page.items);
            match page.next {
                Some(next) => after = Some(next),
                None => return items,
            }
        }
        panic!("the pages never end");
    }

    /// `describe` answers the same every time, locked or not, and names the provider.
    ///
    /// # Panics
    ///
    /// When the provider breaks the contract.
    pub fn describe_is_stable(provider: &dyn SecretProvider) {
        let first = provider.describe().expect("describe answers");
        assert!(!first.title.is_empty(), "a provider has a title");
        for _ in 0..3 {
            assert_eq!(provider.describe().expect("describe answers"), first);
        }
    }

    /// An item that is not there reads as [`Outcome::Missing`], never as an error, with or without fields named.
    ///
    /// # Panics
    ///
    /// When the provider breaks the contract.
    pub fn an_unknown_item_reads_as_missing(provider: &dyn SecretProvider, setup: &Setup) {
        open(provider, setup);
        for fields in [&[][..], &["password"][..], &["password", "username"][..]] {
            let read = read(provider, NOBODY, fields);
            assert_eq!(read.outcome, Outcome::Missing);
            assert!(read.fields.is_empty(), "a missing item holds no field");
        }
    }

    /// A provider that locks answers locked to every slot that needs it, refuses a wrong secret and keeps its
    /// description whether it is locked or not. One that does not lock is covered by
    /// [`a_slot_the_provider_does_not_offer_answers_unsupported`].
    ///
    /// # Panics
    ///
    /// When the provider breaks the contract.
    pub fn a_locked_provider_answers_locked(provider: &dyn SecretProvider, setup: &Setup) {
        let info = provider.describe().expect("describe answers");
        if !info.can_lock {
            return;
        }
        open(provider, setup);
        let password = setup
            .password
            .as_deref()
            .expect("a provider that can lock needs the setup to name its password");

        let state = provider.lock(&NoHost).expect("lock answers");
        assert_eq!(state.state, LockState::Locked);
        assert!(
            state.takes_secret,
            "a locked provider says it takes a secret"
        );
        assert_eq!(
            provider.state(&NoHost).expect("state answers").state,
            LockState::Locked
        );
        assert_eq!(provider.describe().expect("describe answers"), info);

        let read = read(provider, NOBODY, &["password"]);
        assert_eq!(
            read.outcome,
            Outcome::Locked,
            "a locked provider says locked, not missing"
        );
        assert!(read.needs_person, "an unlock is for a person");
        assert!(read.fields.is_empty());
        if info.can_list {
            assert_eq!(list(provider, None, None, None).outcome, Outcome::Locked);
        }
        if info.can_write {
            let written = write(provider, "guacara-suite/locked", &[("password", "x")], None);
            assert_eq!(written.outcome, Outcome::Locked);
            assert_eq!(
                remove(provider, "guacara-suite/locked", None).outcome,
                Outcome::Locked
            );
        }

        let wrong = Unlocking {
            secret: Some(format!("{password}-wrong").into()),
            caller: caller(),
        };
        let refused = provider
            .unlock(wrong, &NoHost)
            .expect_err("a wrong secret is refused");
        assert!(refused.is_bad_value(), "a wrong secret is a bad value");
        assert!(
            !refused.message().contains(password),
            "a refusal quotes no secret"
        );
        assert_eq!(
            provider.state(&NoHost).expect("state answers").state,
            LockState::Locked,
            "a wrong secret leaves it locked"
        );
        let none = Unlocking {
            caller: caller(),
            ..Unlocking::default()
        };
        assert!(
            provider.unlock(none, &NoHost).is_err(),
            "no secret does not unlock it"
        );

        open(provider, setup);
        assert_eq!(provider.describe().expect("describe answers"), info);
    }

    /// What a write keeps, a read returns: every field, the ones named in the order asked, an unknown field as
    /// missing, and the fields of a write that are not named stay.
    ///
    /// # Panics
    ///
    /// When the provider breaks the contract.
    pub fn a_write_then_a_read_returns_the_fields(provider: &dyn SecretProvider, setup: &Setup) {
        if !provider.describe().expect("describe answers").can_write {
            return;
        }
        open(provider, setup);
        let item = "guacara-suite/fields";
        let written = write(
            provider,
            item,
            &[("username", "suite-user"), ("password", "suite-secret-1")],
            None,
        );
        assert_eq!(written.outcome, Outcome::Done);

        let all = read(provider, item, &[]);
        assert_eq!(all.outcome, Outcome::Done);
        assert_eq!(
            all.revision, written.revision,
            "a read says the revision a write left"
        );
        assert_eq!(value_of(&all, "password"), Some("suite-secret-1"));
        assert_eq!(value_of(&all, "username"), Some("suite-user"));

        let asked = read(provider, item, &["username", "password"]);
        let names: Vec<&str> = asked
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect();
        assert_eq!(
            names,
            ["username", "password"],
            "the fields come in the order asked"
        );
        let one = read(provider, item, &["password"]);
        assert_eq!(one.fields.len(), 1);

        let unknown = read(provider, item, &["password", "no-such-field"]);
        assert_eq!(
            unknown.outcome,
            Outcome::Missing,
            "an unknown field is missing, not a fault"
        );
        assert!(
            unknown.fields.is_empty(),
            "a read that is not done holds no field"
        );

        let again = write(provider, item, &[("password", "suite-secret-2")], None);
        assert_eq!(again.outcome, Outcome::Done);
        let kept = read(provider, item, &[]);
        assert_eq!(value_of(&kept, "password"), Some("suite-secret-2"));
        assert_eq!(
            value_of(&kept, "username"),
            Some("suite-user"),
            "a field a write does not name stays"
        );

        assert_eq!(remove(provider, item, None).outcome, Outcome::Done);
    }

    fn value_of<'a>(read: &'a Read, name: &str) -> Option<&'a str> {
        read.fields
            .iter()
            .find(|field| field.name == name)
            .map(|field| field.value.expose().as_str())
    }

    /// A write or a removal that names an old revision answers [`Outcome::Conflict`] and leaves the value, so an
    /// older value never replaces a newer one. A provider that keeps no revisions is not asked.
    ///
    /// # Panics
    ///
    /// When the provider breaks the contract.
    pub fn a_stale_revision_conflicts_and_leaves_the_value(
        provider: &dyn SecretProvider,
        setup: &Setup,
    ) {
        if !provider.describe().expect("describe answers").can_write {
            return;
        }
        open(provider, setup);
        let item = "guacara-suite/revisions";
        let first = write(provider, item, &[("password", "suite-secret-1")], None);
        assert_eq!(first.outcome, Outcome::Done);
        let Some(old) = first.revision.clone() else {
            assert_eq!(remove(provider, item, None).outcome, Outcome::Done);
            return;
        };

        let second = write(
            provider,
            item,
            &[("password", "suite-secret-2")],
            Some(&old),
        );
        assert_eq!(
            second.outcome,
            Outcome::Done,
            "the revision a read gave is the one to replace"
        );
        let new = second
            .revision
            .clone()
            .expect("a provider with revisions says the new one");
        assert_ne!(new, old, "a write makes a new revision");

        let stale = write(
            provider,
            item,
            &[("password", "suite-secret-3")],
            Some(&old),
        );
        assert_eq!(stale.outcome, Outcome::Conflict);
        assert_eq!(
            stale.revision.as_deref(),
            Some(new.as_str()),
            "a conflict says what it holds"
        );
        let kept = read(provider, item, &[]);
        assert_eq!(
            value_of(&kept, "password"),
            Some("suite-secret-2"),
            "a conflict leaves the value"
        );
        assert_eq!(kept.revision.as_deref(), Some(new.as_str()));

        assert_eq!(
            remove(provider, item, Some(&old)).outcome,
            Outcome::Conflict
        );
        assert_eq!(
            read(provider, item, &[]).outcome,
            Outcome::Done,
            "a conflict leaves the item"
        );

        assert_eq!(remove(provider, item, Some(&new)).outcome, Outcome::Done);
        assert_eq!(read(provider, item, &[]).outcome, Outcome::Missing);
    }

    /// Removing an item that is not there answers [`Outcome::Missing`], as does removing one twice.
    ///
    /// # Panics
    ///
    /// When the provider breaks the contract.
    pub fn removing_what_is_not_there_answers_missing(
        provider: &dyn SecretProvider,
        setup: &Setup,
    ) {
        if !provider.describe().expect("describe answers").can_write {
            return;
        }
        open(provider, setup);
        assert_eq!(remove(provider, NOBODY, None).outcome, Outcome::Missing);
        let item = "guacara-suite/removed";
        assert_eq!(
            write(provider, item, &[("password", "suite-secret")], None).outcome,
            Outcome::Done
        );
        assert_eq!(remove(provider, item, None).outcome, Outcome::Done);
        assert_eq!(read(provider, item, &[]).outcome, Outcome::Missing);
        assert_eq!(remove(provider, item, None).outcome, Outcome::Missing);
    }

    /// A listing names items and never holds a value; pages follow `next` through every item once, within the
    /// limit; a query keeps what holds it.
    ///
    /// # Panics
    ///
    /// When the provider breaks the contract.
    pub fn a_listing_never_holds_a_value_and_pages(provider: &dyn SecretProvider, setup: &Setup) {
        let info = provider.describe().expect("describe answers");
        if !info.can_list {
            return;
        }
        open(provider, setup);
        let marker = "suite-marker-value-4f1c";
        let made = [
            "guacara-suite/list/a",
            "guacara-suite/list/b",
            "guacara-suite/list/c",
        ];
        if info.can_write {
            for id in made {
                let written = write(
                    provider,
                    id,
                    &[("password", marker), ("username", marker)],
                    None,
                );
                assert_eq!(written.outcome, Outcome::Done);
            }
        }

        let everything = listed_ids(provider, None, 1);
        let mut ids: Vec<&str> = everything.iter().map(|item| item.id.as_str()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before, "paging gives each item once");
        let whole = list(provider, None, None, None);
        assert_eq!(whole.outcome, Outcome::Done);
        assert!(
            format!("{whole:?}").find(marker).is_none()
                && format!("{everything:?}").find(marker).is_none(),
            "a listing holds no value"
        );
        let one_page = listed_ids(provider, None, 1_000);
        assert_eq!(
            one_page.len(),
            everything.len(),
            "a page size changes where pages break, not what is listed"
        );
        if info.can_write {
            for id in made {
                assert!(ids.contains(&id), "a written item is listed");
            }
            let found = listed_ids(provider, Some("guacara-suite/list/b"), 10);
            assert!(
                found.iter().any(|item| item.id == made[1]),
                "a query keeps what holds it"
            );
            assert!(
                found
                    .iter()
                    .all(|item| item.id.contains("guacara-suite/list/b")
                        || item
                            .title
                            .as_deref()
                            .is_some_and(|t| t.contains("guacara-suite/list/b"))
                        || item
                            .hosts
                            .iter()
                            .any(|h| h.contains("guacara-suite/list/b"))),
                "a query keeps only what holds it"
            );
            for id in made {
                assert_eq!(remove(provider, id, None).outcome, Outcome::Done);
            }
        }
    }

    /// An action an item's listing names can be run, and running it changes the item's status; the action the
    /// item then offers puts the status back. A provider that offers no actions is covered by
    /// [`a_slot_the_provider_does_not_offer_answers_unsupported`].
    ///
    /// # Panics
    ///
    /// When the provider breaks the contract.
    pub fn an_action_in_a_listing_runs_and_changes_the_status(
        provider: &dyn SecretProvider,
        setup: &Setup,
    ) {
        let info = provider.describe().expect("describe answers");
        if !info.can_act {
            return;
        }
        assert!(info.can_list, "an action is named by a listing");
        open(provider, setup);
        let lendable = setup
            .lendable
            .as_deref()
            .expect("a provider that can act needs the setup to name an item that offers actions");

        let find = || -> ItemInfo {
            listed_ids(provider, Some(lendable), 100)
                .into_iter()
                .find(|item| item.id == lendable)
                .expect("the item is listed")
        };
        let before = find();
        let action = before
            .actions
            .first()
            .expect("the item offers an action")
            .name
            .clone();
        let acted = act(provider, lendable, &action);
        assert_eq!(
            acted.outcome,
            Outcome::Done,
            "an action the listing names runs"
        );
        let after = acted
            .item
            .clone()
            .expect("an action answers the item as it is after");
        assert_ne!(after.status, before.status, "an action changes the status");
        assert_eq!(
            find().status,
            after.status,
            "a listing says the status the action left"
        );

        let back = after
            .actions
            .first()
            .expect("the item then offers an action")
            .name
            .clone();
        let restored = act(provider, lendable, &back);
        assert_eq!(restored.outcome, Outcome::Done);
        assert_eq!(
            restored.item.expect("the item").status,
            before.status,
            "the action offered after puts the status back"
        );
    }

    fn act(provider: &dyn SecretProvider, item: &str, action: &str) -> Acted {
        let request = Acting {
            item: item.to_string(),
            action: action.to_string(),
            caller: caller(),
            ..Acting::default()
        };
        let answer = provider.act(request, &NoHost).expect("act answers");
        Acted::from_answer(&answer).expect("an act answers an Acted")
    }

    /// A slot the description does not claim answers the unsupported status, not another fault and not data.
    ///
    /// # Panics
    ///
    /// When the provider breaks the contract.
    pub fn a_slot_the_provider_does_not_offer_answers_unsupported(
        provider: &dyn SecretProvider,
        setup: &Setup,
    ) {
        let info = provider.describe().expect("describe answers");
        if !info.can_lock {
            assert_eq!(
                provider.state(&NoHost).expect("state answers").state,
                LockState::Unlocked,
                "a provider that cannot lock is unlocked"
            );
            let error = provider.lock(&NoHost).expect_err("it cannot lock");
            assert!(is_unsupported(&error), "lock is unsupported");
            let request = Unlocking {
                caller: caller(),
                ..Unlocking::default()
            };
            let error = provider
                .unlock(request, &NoHost)
                .expect_err("it cannot unlock");
            assert!(is_unsupported(&error), "unlock is unsupported");
        }
        open(provider, setup);
        if !info.can_list {
            let error = provider
                .list(Listing::default(), &NoHost)
                .expect_err("it cannot list");
            assert!(is_unsupported(&error), "list is unsupported");
        }
        if !info.can_write {
            let request = Writing {
                item: "guacara-suite/unsupported".to_string(),
                fields: vec![Field::new("password", "x")],
                ..Writing::default()
            };
            let error = provider
                .write(request, &NoHost)
                .expect_err("it cannot write");
            assert!(is_unsupported(&error), "write is unsupported");
            let request = Removing {
                item: "guacara-suite/unsupported".to_string(),
                ..Removing::default()
            };
            let error = provider
                .remove(request, &NoHost)
                .expect_err("it cannot remove");
            assert!(is_unsupported(&error), "remove is unsupported");
        }
        if !info.can_act {
            let request = Acting {
                item: "guacara-suite/unsupported".to_string(),
                action: "check_out".to_string(),
                ..Acting::default()
            };
            let error = provider.act(request, &NoHost).expect_err("it cannot act");
            assert!(is_unsupported(&error), "act is unsupported");
        }
    }
}

/// The caller every function of the suite names.
fn caller() -> crate::model::Caller {
    crate::model::Caller::new("guacara-suite")
}
