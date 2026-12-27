//! A save question and the writes it can authorize.

use guacara_api::{Field, Outcome as Kept};
use guatiao::Secret;

use super::*;
use crate::asking::UpdateLogin;

const MAX_LOGIN_VALUE: usize = 1024;

struct Update {
    vault: String,
    item: ItemInfo,
    field: String,
    revision: String,
}

impl Shared {
    fn updates(&self, site: &Site, vaults: &[String], username: &str) -> Vec<Update> {
        self.vaults
            .items()
            .into_iter()
            .filter_map(|(vault, item)| {
                if item.kind != login::KIND
                    || !vaults.contains(&vault)
                    || judge(site, item.hosts.iter().map(String::as_str)).fit != Some(Fit::Here)
                {
                    return None;
                }
                let revision = item.revision.clone()?;
                let field = login::password(&item)
                    .filter(|field| !field.public)?
                    .name
                    .clone();
                if self.public_username(&vault, &item).as_deref() != Some(username) {
                    return None;
                }
                Some(Update {
                    vault,
                    item,
                    field,
                    revision,
                })
            })
            .take(MAX_LISTED)
            .collect()
    }

    pub(super) fn save(
        &self,
        paired: &Paired,
        url: &str,
        username: Option<&str>,
        password: &Secret<String>,
        wait: Duration,
        gone: &dyn Fn() -> bool,
    ) -> Result<(), Refusal> {
        let site = Site::parse(url)
            .ok_or_else(|| Refusal::new(Outcome::Refused, "only web pages have logins to save"))?;
        if password.expose().is_empty() || too_long(password.expose()) {
            return Err(Refusal::new(
                Outcome::Refused,
                "the password must have 1 to 1,024 characters",
            ));
        }
        if username.is_some_and(|text| too_long(text) || text.chars().any(char::is_control)) {
            return Err(Refusal::new(
                Outcome::Refused,
                "the user name must have at most 1,024 characters and no control characters",
            ));
        }
        let username = username.filter(|name| !name.is_empty());
        let mut vaults = self.vaults.writable();
        vaults.sort();
        vaults.dedup();
        if vaults.is_empty() {
            return Err(if self.vaults.standing().locked > 0 {
                Refusal::new(
                    Outcome::Locked,
                    "unlock a writable vault in Guácara and try again",
                )
            } else {
                Refusal::new(
                    Outcome::Refused,
                    "add a writable vault in Guácara and try again",
                )
            });
        }
        let last = self
            .last_vault
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let preferred = last
            .as_ref()
            .and_then(|last| vaults.iter().position(|vault| vault == last));
        if let Some(index) = preferred.filter(|&index| index >= MAX_LOGINS) {
            vaults.swap(MAX_LOGINS - 1, index);
        }
        vaults.truncate(MAX_LOGINS);
        let updates = username.map_or_else(Vec::new, |name| self.updates(&site, &vaults, name));
        // Beside a login to update nothing is chosen beforehand: one way makes a second login, the other ends a password.
        let default_choice = last
            .as_ref()
            .and_then(|last| vaults.iter().position(|vault| vault == last))
            .or_else(|| (vaults.len() == 1).then_some(0))
            .filter(|_| updates.is_empty())
            .and_then(|index| u32::try_from(index).ok());
        let subject = Subject::Save {
            browser: plain(&paired.name, MAX_NAME),
            site: plain(&site.to_string(), MAX_SITE),
            username: username.map(|name| plain(name, MAX_TEXT)),
            vaults: vaults.iter().map(|vault| plain(vault, MAX_TEXT)).collect(),
            updates: updates
                .iter()
                .map(|update| UpdateLogin {
                    vault: plain(&update.vault, MAX_TEXT),
                    item: plain(&update.item.id, MAX_TEXT),
                    title: title(&update.item),
                })
                .collect(),
            default_choice,
        };
        let Verdict::Save(choice) = self.ask(subject, wait, gone)? else {
            return Err(Refusal::new(
                Outcome::Refused,
                "choose where to save the login",
            ));
        };
        self.paired(&paired.peer)?;
        let choice = choice as usize;
        let mut writing = Writing::default();
        let (vault, name) = if let Some(vault) = vaults.get(choice) {
            writing.title = Some(site.host());
            writing.kind = Some(login::KIND.to_owned());
            writing.hosts = Some(vec![site.saved_host()]);
            writing.create_only = true;
            if let Some(username) = username {
                let mut field = Field::new("username", username);
                field.kind = Some("text".to_owned());
                field.public = true;
                writing.fields.push(field);
            }
            (vault, "password")
        } else if let Some(update) = updates.get(choice - vaults.len()) {
            writing.item = Some(update.item.id.clone());
            writing.expect = Some(update.revision.clone());
            (&update.vault, update.field.as_str())
        } else {
            return Err(Refusal::new(
                Outcome::Refused,
                "that choice was not offered",
            ));
        };
        let mut field = Field::new(name, "");
        field.kind = Some("password".to_owned());
        field.value = password.clone();
        writing.fields.push(field);
        let outcome = self.vaults.write(vault, writing);
        if outcome.is_done() {
            *self
                .last_vault
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(vault.clone());
            Ok(())
        } else if outcome == Kept::Conflict {
            Err(Refusal::new(
                Outcome::Refused,
                "the login changed while you were deciding; try again",
            ))
        } else {
            let answer = ended(&outcome);
            Err(Refusal::new(answer.outcome, answer.why.unwrap_or_default()))
        }
    }
}

fn too_long(value: &str) -> bool {
    value.chars().nth(MAX_LOGIN_VALUE).is_some()
}

#[cfg(test)]
mod tests {
    use cabuya::peers::MemoryPeers;

    use super::*;

    /// Vaults with nothing in them: the writable ones named, and how many are locked.
    struct Bare {
        writable: &'static [&'static str],
        locked: u32,
    }

    impl Vaults for Bare {
        fn standing(&self) -> Standing {
            Standing {
                open: 1,
                locked: self.locked,
            }
        }

        fn items(&self) -> Vec<(String, ItemInfo)> {
            Vec::new()
        }

        fn look(&self, _vault: &str, _item: &str) -> Looked {
            unreachable!("a save looks at no item")
        }

        fn read(&self, _vault: &str, _item: &str, _fields: Vec<String>) -> Read {
            unreachable!("there is no item to read")
        }

        fn writable(&self) -> Vec<String> {
            self.writable
                .iter()
                .map(|vault| (*vault).to_owned())
                .collect()
        }

        fn write(&self, _vault: &str, _writing: Writing) -> Kept {
            panic!("nothing is written without an answer")
        }
    }

    fn outcome(vaults: Bare, wait: Duration) -> Outcome {
        let identity = Identity::from_secret(Method::Noise, &[1; 32]).expect("a key");
        let service = Service::new(Arc::new(vaults), Arc::new(MemoryPeers::default()), identity);
        let paired = Paired {
            peer: "a peer".to_owned(),
            name: "a browser".to_owned(),
            paired_at: None,
        };
        let password = Secret::new("MARKER".to_owned());
        let refusal = service
            .shared
            .save(
                &paired,
                "https://example.com",
                None,
                &password,
                wait,
                &|| false,
            )
            .expect_err("nothing is saved");
        let answer = Answer::from(refusal);
        assert!(!format!("{answer:?}").contains("MARKER"));
        assert!(service.asking().question().is_none());
        answer.outcome
    }

    #[test]
    fn a_save_nobody_answers_times_out() {
        let vaults = Bare {
            writable: &["home"],
            locked: 0,
        };
        assert_eq!(
            outcome(vaults, Duration::from_millis(20)),
            Outcome::TimedOut
        );
    }

    #[test]
    fn with_no_writable_vault_nobody_is_asked() {
        for (locked, expected) in [(0, Outcome::Refused), (1, Outcome::Locked)] {
            let vaults = Bare {
                writable: &[],
                locked,
            };
            assert_eq!(outcome(vaults, Duration::from_secs(20)), expected);
        }
    }
}
