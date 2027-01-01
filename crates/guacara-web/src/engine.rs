//! One vault, asked in JSON. What it needs of the page is lent to it: the network and the person.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;

use guacara::{Guacara, InstanceSettings, Settings};
use guacara_api::error::unsupported;
use guacara_api::{
    Acted, Acting, Caller, Carry, Fetch, Filing, Host, Lock, ProviderInfo, Run, SettingUse,
    Unlocked, Unlocking,
};
use guacara_browser::library::OpenVaults;
use guacara_browser::{Answer, Desk, Person, Request};
use guatiao::library::ProviderError;
use guatiao::{FromValue, Map, Schema, Secret, ToValue, Value};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;
use zeroize::Zeroizing;

/// Who the calls for the extension's own pages are made for.
const CALLER: &str = "guacara-extension";

/// What the extension asks.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq)]
#[map(tag = "op", rename_all = "snake_case")]
pub enum Question {
    /// The providers there are, each with the schema of its settings.
    Providers {},
    /// Sets the vault up from its settings; nothing is asked of its server yet.
    Open {
        /// What the vault is called.
        name: String,
        /// The vault's own id, under which the page keeps what its provider asks to have again. Without one nothing is kept.
        id: Option<String>,
        /// The provider's id.
        provider: String,
        /// The provider's settings.
        settings: Map,
        /// The id this browser gives the servers of providers that ask for one.
        installation: Option<String>,
    },
    /// How the vault stands.
    State {},
    /// Unlocks it, or goes on with a second step.
    Unlock {
        /// What unlocks it.
        secret: Option<Secret<String>>,
        /// What the form of the answer before asked for.
        #[schema(sensitive)]
        input: Option<Value>,
        /// The token of the answer before.
        token: Option<Secret<String>>,
    },
    /// Does one of the actions its state names.
    Act {
        /// The action's name.
        action: String,
        /// What the action's form asks for.
        #[schema(sensitive)]
        input: Option<Value>,
    },
    /// Locks it.
    Lock {},
    /// What a paired browser may ask the desktop app, asked of this vault.
    Ask {
        /// The request.
        request: Request,
    },
}

/// A provider that can be set up here.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq)]
pub struct Offered {
    /// Its id.
    pub id: String,
    /// Its name for people.
    pub name: String,
    /// The schema of its settings.
    pub settings: Option<Value>,
}

/// The answer: one of its parts, or why there is none.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default)]
pub struct Reply {
    /// Why the question has no answer, in words that hold no value.
    pub error: Option<String>,
    /// To [`Question::Providers`].
    pub providers: Option<Vec<Offered>>,
    /// To [`Question::Open`]: what the provider says it is.
    pub info: Option<ProviderInfo>,
    /// To [`Question::Open`], [`Question::State`] and [`Question::Lock`].
    pub lock: Option<Lock>,
    /// To [`Question::Unlock`].
    pub unlocked: Option<Unlocked>,
    /// To [`Question::Act`].
    pub acted: Option<Acted>,
    /// To [`Question::Ask`].
    pub answer: Option<Answer>,
}

impl Reply {
    fn error(why: impl Into<String>) -> Self {
        Self {
            error: Some(why.into()),
            ..Self::default()
        }
    }
}

struct Lent {
    host: Arc<dyn Host>,
    vault: Option<String>,
}

impl Host for Lent {
    fn run(&self, run: Run) -> Result<Value, ProviderError> {
        self.host.run(run)
    }

    fn fetch(&self, fetch: Fetch) -> Result<Value, ProviderError> {
        self.host.fetch(fetch)
    }

    fn carry(&self, carry: Carry) -> Result<Value, ProviderError> {
        self.host.carry(carry)
    }

    fn file(&self, filing: Filing) -> Result<Value, ProviderError> {
        self.host.file(filing)
    }

    /// The library names a piece `<provider>.<instance>.<piece>`, no part with a dot of its own. Here it is under the vault's id
    /// and not its name, which the person may change.
    fn keep(&self, mut piece: Filing) -> Result<Value, ProviderError> {
        let (Some(vault), Some((provider, _)), Some((_, name))) = (
            &self.vault,
            piece.name.split_once('.'),
            piece.name.rsplit_once('.'),
        ) else {
            return Err(unsupported("nothing is kept for this vault"));
        };
        piece.name = format!("{vault}/{provider}.{name}");
        self.host.keep(piece)
    }
}

struct Opened {
    guacara: Guacara,
    name: String,
    desk: Desk,
}

/// The engine: the providers there are, and the vault once it is set up.
pub struct Engine {
    host: Arc<dyn Host>,
    person: Arc<dyn Person + Send + Sync>,
    opened: Option<Opened>,
}

impl fmt::Debug for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine")
            .field("opened", &self.opened.is_some())
            .finish_non_exhaustive()
    }
}

fn caller() -> Caller {
    let mut caller = Caller::new(CALLER);
    caller.attended = true;
    caller
}

impl Engine {
    /// One with no vault yet, over the page's network and its person.
    pub fn new(host: impl Host + 'static, person: impl Person + Send + Sync + 'static) -> Self {
        Self {
            host: Arc::new(host),
            person: Arc::new(person),
            opened: None,
        }
    }

    /// Answers one question, both as JSON. The question's text is wiped by whoever holds it.
    #[must_use]
    pub fn ask(&mut self, question: &[u8]) -> Zeroizing<String> {
        let reply = core::str::from_utf8(question)
            .ok()
            .and_then(|text| json::from_str_as::<Question>(text, Presentation::new()).ok())
            .map_or_else(
                || Reply::error("not a question this engine knows"),
                |question| self.answer(question),
            );
        Zeroizing::new(
            json::to_string_of(&reply, Presentation::new())
                .unwrap_or_else(|_| r#"{"error":"the answer could not be written"}"#.to_owned()),
        )
    }

    /// Answers one question.
    pub fn answer(&mut self, question: Question) -> Reply {
        match question {
            Question::Providers {} => self.providers(),
            Question::Open {
                name,
                id,
                provider,
                settings,
                installation,
            } => match self.open(name, id, provider, settings, installation) {
                Ok(reply) => reply,
                Err(why) => Reply::error(why),
            },
            other => match &self.opened {
                Some(opened) => opened.answer(other, &*self.person),
                None => Reply::error("no vault is set up"),
            },
        }
    }

    fn guacara(&self, settings: Settings, vault: Option<String>) -> Result<Guacara, String> {
        Guacara::builder()
            .libraries(guacara_providers::all())
            .host(Lent {
                host: Arc::clone(&self.host),
                vault,
            })
            .settings(settings)
            .build()
            .map_err(|error| error.to_string())
    }

    fn providers(&self) -> Reply {
        let guacara = match self.guacara(Settings::default(), None) {
            Ok(guacara) => guacara,
            Err(why) => return Reply::error(why),
        };
        let providers = guacara
            .providers()
            .into_iter()
            .filter(|provider| provider.available)
            .map(|provider| Offered {
                settings: guacara.settings_schema(&provider.id),
                id: provider.id,
                name: provider.name,
            })
            .collect();
        Reply {
            providers: Some(providers),
            ..Reply::default()
        }
    }

    fn open(
        &mut self,
        name: String,
        id: Option<String>,
        provider: String,
        mut given: Map,
        installation: Option<String>,
    ) -> Result<Reply, String> {
        let mut guacara = self.guacara(Settings::default(), id)?;
        let key = guacara
            .settings_schema(&provider)
            .and_then(|schema| SettingUse::InstallationId.find(&schema));
        if let (Some(key), Some(id)) = (key, installation)
            && given.get(&key).is_none_or(|value| *value == Value::null())
        {
            given.set(&key, id);
        }
        let settings = InstanceSettings {
            provider,
            settings: given,
            ..InstanceSettings::default()
        };
        guacara
            .check_instance(&name, &settings)
            .and_then(|()| guacara.set_instance(&name, settings))
            .map_err(|error| error.to_string())?;
        let info = guacara
            .describe(&name, &caller())
            .map_err(|error| error.to_string())?;
        let library = guacara.clone();
        let opened = Opened {
            desk: Desk::new(Arc::new(OpenVaults::new(CALLER, move || library.clone()))),
            guacara,
            name,
        };
        let mut reply = opened.state();
        reply.info = Some(info);
        self.opened = Some(opened);
        Ok(reply)
    }
}

impl Opened {
    fn answer(&self, question: Question, person: &dyn Person) -> Reply {
        match question {
            Question::Unlock {
                secret,
                input,
                token,
            } => {
                let mut unlocking = Unlocking::default();
                unlocking.secret = secret;
                unlocking.input = input;
                unlocking.token = token;
                unlocking.caller = caller();
                match self.guacara.unlock(&self.name, unlocking) {
                    Ok(unlocked) => Reply {
                        unlocked: Some(unlocked),
                        ..Reply::default()
                    },
                    Err(error) => Reply::error(error.to_string()),
                }
            }
            Question::Act { action, input } => {
                let mut acting = Acting::default();
                acting.action = action;
                acting.input = input;
                match self.guacara.act(&self.name, acting, &caller()) {
                    Ok(acted) => Reply {
                        acted: Some(acted),
                        ..Reply::default()
                    },
                    Err(error) => Reply::error(error.to_string()),
                }
            }
            Question::Lock {} => match self.guacara.lock(&self.name, &caller()) {
                Ok(lock) => Reply {
                    lock: Some(lock),
                    ..Reply::default()
                },
                Err(error) => Reply::error(error.to_string()),
            },
            Question::Ask { request } => Reply {
                answer: Some(self.desk.answer("This browser", &request, person)),
                ..Reply::default()
            },
            Question::State {} | Question::Providers {} | Question::Open { .. } => self.state(),
        }
    }

    fn state(&self) -> Reply {
        match self.guacara.state(&self.name, &caller()) {
            Ok(lock) => Reply {
                lock: Some(lock),
                ..Reply::default()
            },
            Err(error) => Reply::error(format!("{}: {error}", self.name)),
        }
    }
}
