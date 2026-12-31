//! The kind the desktop app reaches the library by. Not pinned: it is the app's own contract, and changes with it.

// The kind attribute's expansion calls `to_string`.
#[allow(unused_imports)]
use alloc::string::ToString;

use guacara::Access;
use guatiao::Value;
use guatiao::library::ProviderError;
use guatiao::library::kind::{Describe, Kind};

use crate::model::{
    Acting, Agents, BrowserSetup, Browsers, Config, Generating, InstanceForm, InstanceRow,
    Instances, Items, Listing, Looked, Machine, Machines, Nearby, PairingRequest, Places, Program,
    Programs, Providers, Removing, Routes, Saved, SavingInstance, SavingRoute, Serving, Sharing,
    SshKeys, Unlocking, Ways, Web, Writing, Written,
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

    /// Loads the provider library at `path`, a file or a folder of them, offers its providers at once and keeps it in
    /// the configuration. Refused, and not kept, when nothing there offers a provider. Its code runs in this process.
    fn add_library(&self, path: &str) -> Result<Saved, ProviderError>;

    /// Takes `path` out of the configuration. What it loaded is offered until the app ends.
    fn remove_library(&self, path: &str) -> Result<Saved, ProviderError>;

    /// The browser link as it stands: whether it is on, the paired browsers, and the question that waits for the
    /// person. Waits for nothing: an app asks again and again while the link is on.
    fn browsers(&self) -> Result<Browsers, ProviderError>;

    /// Turns the browser link on or off. It is off when the library starts, and serves on threads of its own.
    fn serve_browsers(&self, on: bool) -> Result<Browsers, ProviderError>;

    /// Gives the person's answer to the question `question`; nothing for one that no longer waits.
    fn answer_browser(&self, question: u32, yes: bool) -> Result<Browsers, ProviderError>;

    /// Forgets a paired browser. The link it has ends, and it must be paired again.
    fn forget_browser(&self, peer: &str) -> Result<Browsers, ProviderError>;

    /// Which program each browser of this user starts for the extension.
    fn browser_setup(&self) -> Result<BrowserSetup, ProviderError>;

    /// Has every browser of this user start the command this app came with, or, turned off, start none. What failed is
    /// in the answer's `why`.
    fn set_up_browsers(&self, on: bool) -> Result<BrowserSetup, ProviderError>;

    /// What this app serves to programs and machines, and the request that waits for the person. Waits for nothing: an
    /// app asks again and again while anything is served.
    fn sharing(&self) -> Result<Sharing, ProviderError>;

    /// Gives the person's answer to the request `request`; nothing for one that is not the one shown.
    fn answer_request(&self, request: u32, yes: bool) -> Result<Sharing, ProviderError>;

    /// Refuses the request `request` and every other that waits of the same program or machine.
    fn refuse_requests(&self, request: u32) -> Result<Sharing, ProviderError>;

    /// Turns the SSH agent on or off, now and when the app next starts. Why it does not run although it is on is in
    /// [`App::sharing`]; turning it on again tries again.
    fn serve_keys(&self, on: bool) -> Result<Saved, ProviderError>;

    /// The keys the SSH agent offers.
    fn ssh_keys(&self) -> Result<SshKeys, ProviderError>;

    /// Keeps which keys the SSH agent offers. It counts for the next request.
    fn save_ssh_keys(&self, request: SshKeys) -> Result<Saved, ProviderError>;

    /// Lets paired machines in at `listen` (`ADDRESS:PORT`; empty keeps the address the settings hold), or stops, now
    /// and when the app next starts. As with [`App::serve_keys`], why it does not listen is in [`App::sharing`].
    fn serve_machines(&self, on: bool, listen: &str) -> Result<Saved, ProviderError>;

    /// Tells the local network of this machine while it lets machines in, or no longer, now and when the app next starts.
    /// Everybody there can read its name and its port.
    fn announce_machines(&self, on: bool) -> Result<Saved, ProviderError>;

    /// The machines on the local network that say they share vaults. The first call with `listen` begins to listen, and
    /// each one after it answers those heard so far, at once; without `listen` it stops.
    fn near(&self, listen: bool) -> Result<Nearby, ProviderError>;

    /// This machine as others know it, and the paired machines with what each may use.
    fn machines(&self) -> Result<Machines, ProviderError>;

    /// Keeps what a paired machine may use, whether the person is asked, and its address. Its name and id stay. What is
    /// taken away counts at once, for a request that waits too.
    fn save_machine(&self, request: Machine) -> Result<Saved, ProviderError>;

    /// Forgets a paired machine: it cannot connect any more, and a link it holds ends.
    fn remove_machine(&self, name: &str) -> Result<Saved, ProviderError>;

    /// Begins to pair with a machine and answers a [`Pairing`](crate::Pairing), at once: [`App::pairing`] says how it
    /// goes on. A pairing that runs already ends. The machine is kept with nothing granted. While a PIN is shown here no
    /// paired machine is answered.
    #[sensitive]
    fn pair_machine(&self, request: PairingRequest) -> Result<Value, ProviderError>;

    /// The pairing that runs, a [`Pairing`](crate::Pairing). Waits for nothing.
    #[sensitive]
    fn pairing(&self) -> Result<Value, ProviderError>;

    /// Gives up the pairing that runs, and its PIN with it. Answers a [`Pairing`](crate::Pairing).
    #[sensitive]
    fn stop_pairing(&self) -> Result<Value, ProviderError>;

    /// What agents may do through `guacara mcp`, and how to start it over these settings.
    fn agents(&self) -> Result<Agents, ProviderError>;

    /// Keeps what agents may do; `arguments` is not looked at. An agent that runs keeps the settings it began with.
    fn save_agents(&self, request: Agents) -> Result<Saved, ProviderError>;

    /// Answers a browser's save question with the index of a vault, or of an update counted after the vaults.
    /// `answer_browser` with no cancels it.
    fn answer_browser_save(&self, question: u32, choice: u32) -> Result<Browsers, ProviderError> {
        let _ = (question, choice);
        self.browsers()
    }

    /// Lets other programs of this user ask for the vaults open here, or stops, now and when the app next starts. As with
    /// [`App::serve_keys`], why it does not is in [`App::sharing`].
    fn serve_programs(&self, on: bool) -> Result<Saved, ProviderError>;

    /// Allows the program whose request `request` is shown and asks to be allowed, and keeps what it may use. With
    /// `Access::None` it is refused for good; `answer_request` with no does the same.
    fn allow_program(
        &self,
        request: u32,
        access: Access,
        ask: bool,
    ) -> Result<Sharing, ProviderError>;

    /// The programs that asked, each with what it may use.
    fn programs(&self) -> Result<Programs, ProviderError>;

    /// Keeps what a program may use and whether the person is asked. Its name, id and path stay. What is taken away counts
    /// at once.
    fn save_program(&self, request: Program) -> Result<Saved, ProviderError>;

    /// Forgets a program: the person is asked about it when it next asks.
    fn remove_program(&self, name: &str) -> Result<Saved, ProviderError>;

    /// How scripts and agents ask over HTTP.
    fn web(&self) -> Result<Web, ProviderError>;

    /// Keeps `request` and answers there, or stops, now and when the app next starts. As with [`App::serve_keys`], why it does
    /// not is in [`App::sharing`].
    fn serve_web(&self, request: Web) -> Result<Saved, ProviderError>;

    /// Makes a key for a script or an agent to be called `name`: a [`KeyMade`](crate::KeyMade), the only time the key is told. From then on it is
    /// one of [`App::programs`].
    #[sensitive]
    fn add_key(&self, name: &str, access: Access, ask: bool) -> Result<Value, ProviderError>;

    /// Keeps what else is said about letting machines in, and listens again by it.
    fn save_serving(&self, request: Serving) -> Result<Saved, ProviderError>;

    /// The vaults that more than one way leads to, with the same content now. Other machines are asked for it.
    fn ways(&self) -> Result<Ways, ProviderError>;

    /// The ways to the network a vault's requests can take: the kinds there are, and those configured.
    fn routes(&self) -> Result<Routes, ProviderError>;

    /// Checks a route, keeps it in the running library and writes the configuration file. The vaults that name one that is
    /// renamed go with it, and are locked by that.
    fn save_route(&self, request: SavingRoute) -> Result<Saved, ProviderError>;

    /// Takes a route out. Refused, naming them, while vaults take it.
    fn remove_route(&self, name: &str) -> Result<Saved, ProviderError>;
}
