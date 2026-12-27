//! A provider no host knows: its settings, its items' kinds, its places, its second step and its action are words of
//! its own. The tests load it as a library and use it through the app, which must need nothing written for it.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use guacara_api::guatiao::library::ProviderError;
use guacara_api::guatiao::{FromValue, Provider, Schema, Secret, ToValue, Value};
use guacara_api::{
    Acted, Acting, ActionInfo, Answer as _, Field, FieldInfo, Host, ItemInfo, Listed, Listing,
    Lock, Locking, Looked, Looking, Outcome, Place, PlaceInfo, Placed, Placing, ProviderInfo, Read,
    Reading, SecretProvider, Stating, Unlocked, Unlocking,
};

/// Which shelf it looks on.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[map(rename_all = "snake_case", crate = ::guacara_api::guatiao)]
pub enum Shelf {
    /// The high one.
    #[default]
    Upper,
    /// The low one.
    Lower,
}

/// A drawer below the shelves. Nothing says which field names one.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct Drawer {
    /// What is in it.
    pub holds: String,
    /// The key of its lock.
    pub key: Option<Secret<String>>,
}

/// Which cupboard. Unknown keys are refused.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct CupboardSettings {
    /// The room it stands in.
    #[schema(title = "Room", destination)]
    pub room: String,
    /// The shelf.
    #[schema(title = "Shelf")]
    pub shelf: Shelf,
    /// The key of its door, kept in another vault.
    #[schema(title = "Door key")]
    pub door_key: Option<Secret<String>>,
    /// Its drawers.
    pub drawers: Vec<Drawer>,
}

/// What the second step asks.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(crate = ::guacara_api::guatiao)]
struct Riddle {
    /// What has a neck and no head.
    #[schema(title = "What has a neck and no head?")]
    answer: String,
}

/// What stirring takes.
#[derive(ToValue, FromValue, Schema, Debug, Clone, Default)]
#[map(crate = ::guacara_api::guatiao)]
struct Stirring {
    /// How many times.
    #[schema(title = "Times")]
    times: u64,
}

/// A cupboard with one jar in it.
#[derive(Provider)]
#[provider(
    SecretProvider,
    config = CupboardSettings,
    id = "cupboard",
    name = "A cupboard",
    crate = ::guacara_api::guatiao
)]
pub struct Cupboard {
    settings: CupboardSettings,
    open: AtomicBool,
    stirred: AtomicU64,
}

impl core::fmt::Debug for Cupboard {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Cupboard").finish_non_exhaustive()
    }
}

impl TryFrom<CupboardSettings> for Cupboard {
    type Error = ProviderError;

    fn try_from(settings: CupboardSettings) -> Result<Self, ProviderError> {
        Ok(Self {
            settings,
            open: AtomicBool::new(false),
            stirred: AtomicU64::new(0),
        })
    }
}

impl Cupboard {
    fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    fn place(&self) -> Place {
        let shelf = match self.settings.shelf {
            Shelf::Upper => "Upper shelf",
            Shelf::Lower => "Lower shelf",
        };
        Place::new([self.settings.room.as_str(), shelf])
    }

    fn jar(&self) -> ItemInfo {
        let mut label = FieldInfo::new("label", "text");
        label.public = true;
        let mut recipe = FieldInfo::new("recipe", "recipe");
        recipe.main = true;
        let mut stir = ActionInfo::default();
        stir.name = "stir".into();
        stir.title = Some("Stir it".into());
        stir.form = Stirring::schema().ok();
        let status = match self.stirred.load(Ordering::SeqCst) {
            0 => None,
            times => Some(format!("stirred {times} times")),
        };
        ItemInfo::new("jar", "jam")
            .with_title(Some("Guava jam".into()))
            .with_fields(vec![label, recipe], Vec::new())
            .with_places(vec![self.place()])
            .with_status(status, None, vec![stir])
    }
}

const SHUT: &str = "the cupboard is shut";

impl SecretProvider for Cupboard {
    fn describe(&self) -> Result<ProviderInfo, ProviderError> {
        let mut info = ProviderInfo::new(format!("The cupboard in the {}", self.settings.room));
        info.can_list = true;
        info.can_look = true;
        info.can_lock = true;
        info.can_act = true;
        info.can_place = true;
        Ok(info)
    }

    fn state(&self, _: Stating, _: &dyn Host) -> Result<Lock, ProviderError> {
        Ok(if self.is_open() {
            Lock::unlocked()
        } else {
            Lock::locked(SHUT, true)
        })
    }

    fn unlock(&self, request: Unlocking, _: &dyn Host) -> Result<Value, ProviderError> {
        if request.token.is_some() {
            let said = request.input.as_ref().map(Riddle::from_value);
            return if matches!(said, Some(Ok(riddle)) if riddle.answer == "a bottle") {
                self.open.store(true, Ordering::SeqCst);
                Unlocked::done(Lock::unlocked())
            } else {
                Unlocked::not(Outcome::Refused, "that is not it")
            }
            .to_answer();
        }
        let said = request
            .secret
            .as_ref()
            .map(|secret| secret.expose().as_str());
        if said != Some("sesame") {
            return Unlocked::not(Outcome::Refused, "it stays shut").to_answer();
        }
        let mut asks = Unlocked::not(Outcome::NeedsInput, "it asks a riddle");
        asks.form = Riddle::schema().ok();
        asks.token = Some(Secret::new("the-riddle".to_owned()));
        asks.to_answer()
    }

    fn lock(&self, _: Locking, _: &dyn Host) -> Result<Lock, ProviderError> {
        self.open.store(false, Ordering::SeqCst);
        Ok(Lock::locked(SHUT, true))
    }

    fn list(&self, request: Listing, _: &dyn Host) -> Result<Listed, ProviderError> {
        if !self.is_open() {
            return Ok(Listed::not(Outcome::Locked, SHUT));
        }
        let jar = self.jar();
        let wanted = request.host.is_none()
            && request.admits(&jar)
            && request
                .query
                .as_deref()
                .is_none_or(|query| "guava jam".contains(&query.to_lowercase()));
        Ok(Listed::of(
            if wanted { vec![jar] } else { Vec::new() },
            None,
        ))
    }

    fn look(&self, request: Looking, _: &dyn Host) -> Result<Looked, ProviderError> {
        Ok(if !self.is_open() {
            Looked::not(Outcome::Locked, SHUT)
        } else if request.item == "jar" {
            Looked::of(self.jar())
        } else {
            Looked::not(Outcome::Missing, "there is no such jar")
        })
    }

    fn read(&self, request: Reading, _: &dyn Host) -> Result<Value, ProviderError> {
        if !self.is_open() {
            return Read::not(Outcome::Locked, SHUT).to_answer();
        }
        if request.item != "jar" {
            return Read::not(Outcome::Missing, "there is no such jar").to_answer();
        }
        let mut label = Field::new("label", "Guava, 2026");
        label.kind = Some("text".into());
        label.public = true;
        let mut recipe = Field::new("recipe", "guava, sugar, patience");
        recipe.kind = Some("recipe".into());
        let fields = [label, recipe]
            .into_iter()
            .filter(|field| {
                if request.fields.is_empty() {
                    field.name == "recipe"
                } else {
                    request.fields.contains(&field.name)
                }
            })
            .collect();
        Read::of(fields).to_answer()
    }

    fn places(&self, request: Placing, _: &dyn Host) -> Result<Placed, ProviderError> {
        if !self.is_open() {
            return Ok(Placed::not(Outcome::Locked, SHUT));
        }
        let shelf = self.place();
        let room = Place::new([self.settings.room.as_str()]);
        Ok(Placed::of(
            [(room, "room"), (shelf, "shelf")]
                .into_iter()
                .filter(|(place, _)| request.admits(place))
                .map(|(place, kind)| {
                    let mut info = PlaceInfo::new(place);
                    info.kind = Some(kind.into());
                    info
                })
                .collect(),
        ))
    }

    fn act(&self, request: Acting, _: &dyn Host) -> Result<Value, ProviderError> {
        if !self.is_open() {
            return Acted::not(Outcome::Locked, SHUT, None).to_answer();
        }
        if request.item.as_deref() != Some("jar") || request.action != "stir" {
            return Acted::not(Outcome::Missing, "there is nothing to do so to", None).to_answer();
        }
        match request.input.as_ref().map(Stirring::from_value) {
            Some(Ok(stirring)) => {
                self.stirred.fetch_add(stirring.times, Ordering::SeqCst);
                Acted::done(Some(self.jar())).to_answer()
            }
            _ => {
                let mut asks = Acted::not(Outcome::NeedsInput, "how many times?", None);
                asks.form = Stirring::schema().ok();
                asks.to_answer()
            }
        }
    }
}

guacara_api::guatiao::providers!(Cupboard);
