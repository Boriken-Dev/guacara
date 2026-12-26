//! The kind the desktop app reaches the library by. Not pinned: it is the app's own contract, and changes with it.

// The kind attribute's expansion calls `to_string`.
#[allow(unused_imports)]
use alloc::string::ToString;

use guatiao::Value;
use guatiao::library::ProviderError;
use guatiao::library::kind::{Describe, Kind};

use crate::model::Generating;
use crate::model::{
    Acting, Browsers, Config, InstanceForm, InstanceRow, Instances, Items, Listing, Looked, Places,
    Providers, Removing, Saved, SavingInstance, Unlocking, Writing, Written,
};

/// The kinds of this crate, for `guatiao::library::kind::kind_document`.
pub const KINDS: &[Describe] = &[<dyn App as Kind>::describe];

/// Everything the app asks: the configuration, the instances and their locks, the items and one value at a time.
///
/// Every call blocks until the provider answers, which may be a server: an app calls from a thread or an isolate of
/// its own. Every call is made for the caller `guacara-app`, attended. A slot marked sensitive answers a `Value`
/// built in wiped memory (its model is named), and its own refusal reaches the app without words: such a slot says
/// what went wrong in its answer instead.
#[guatiao::kind(name = "guacara_app")]
pub trait App: Send + Sync {
    /// Where the configuration is and what went wrong reading it.
    fn config(&self) -> Result<Config, ProviderError>;

    /// What the library can make instances of, each with the schema of its settings.
    fn providers(&self) -> Result<Providers, ProviderError>;

    /// The configured instances, each with its lock state. Never a setting.
    fn instances(&self) -> Result<Instances, ProviderError>;

    /// One instance as it stands now. Refused as not found for an unknown name.
    fn state(&self, instance: &str) -> Result<InstanceRow, ProviderError>;

    /// Unlocks an instance and answers an [`Unlocked`](crate::Unlocked). With no secret and no input, on an instance
    /// that takes no secret, the system is asked to show its own window and the answer is `waiting`: ask `state`
    /// until it is unlocked. A second step's token is kept here and given with the next call.
    #[sensitive]
    fn unlock(&self, instance: &str, request: Unlocking) -> Result<Value, ProviderError>;

    /// Locks an instance, forgetting what unlocked it and any lease or token held for it.
    fn lock(&self, instance: &str) -> Result<InstanceRow, ProviderError>;

    /// Every item of an instance, the provider's pages taken one after the other. Never a value.
    fn list(&self, instance: &str, request: Listing) -> Result<Items, ProviderError>;

    /// Every place of an instance (folders, collections), parents before what they hold. Unavailable, with the
    /// provider's words, for one that keeps none.
    fn places(&self, instance: &str) -> Result<Places, ProviderError>;

    /// One item by its reference, with the values of its public fields.
    fn look(&self, reference: &str) -> Result<Looked, ProviderError>;

    /// One field's value, by a reference that names it (`secret:<instance>/<item>#<field>`; with none, the item's
    /// main field), and answers a [`Revealed`](crate::Revealed). Read under the lease this app holds, if any.
    #[sensitive]
    fn read_field(&self, reference: &str) -> Result<Value, ProviderError>;

    /// Makes or changes an item and answers a [`Written`].
    #[sensitive]
    fn write(&self, instance: &str, request: Writing) -> Result<Value, ProviderError>;

    /// Removes an item by its reference.
    fn remove(&self, reference: &str, request: Removing) -> Result<Written, ProviderError>;

    /// Runs an action of an item or of the instance and answers an [`Acted`](crate::Acted). A lease it answers is
    /// kept here and read under; a token for its next step too.
    #[sensitive]
    fn act(&self, instance: &str, request: Acting) -> Result<Value, ProviderError>;

    /// A password from the system's randomness, answered as a [`Generated`](crate::Generated).
    #[sensitive]
    fn generate(&self, request: Generating) -> Result<Value, ProviderError>;

    /// An instance's settings with every secret replaced by a placeholder, for a form. Refused as not found for an
    /// unknown name.
    fn instance_settings(&self, name: &str) -> Result<InstanceForm, ProviderError>;

    /// Checks an instance's settings, keeps them in the running library and writes the configuration file; answers
    /// a [`Saved`]. A secret must be a reference to another instance: one written as a value is refused, naming
    /// the setting.
    #[sensitive]
    fn save_instance(&self, request: SavingInstance) -> Result<Value, ProviderError>;

    /// Takes an instance out of the running library and of the configuration file.
    fn remove_instance(&self, name: &str) -> Result<Saved, ProviderError>;

    /// The browser link as it stands: whether it is on, the paired browsers, and the question that waits for the
    /// person. Waits for nothing: an app asks again and again while the link is on.
    fn browsers(&self) -> Result<Browsers, ProviderError>;

    /// Turns the browser link on or off. It is off when the library starts, and serves on threads of its own.
    fn serve_browsers(&self, on: bool) -> Result<Browsers, ProviderError>;

    /// Gives the person's answer to the question `question`; nothing for one that no longer waits.
    fn answer_browser(&self, question: u32, yes: bool) -> Result<Browsers, ProviderError>;

    /// Forgets a paired browser. The link it has ends, and it must be paired again.
    fn forget_browser(&self, peer: &str) -> Result<Browsers, ProviderError>;
}
