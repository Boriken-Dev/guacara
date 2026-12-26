//! Shared by the integration tests: a registry that links the memory provider and a probe that wraps it, and the
//! plugin library cargo builds beside the test binary.
#![allow(dead_code, clippy::field_reassign_with_default)]

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use guacara_api::guatiao::library::{ProviderError, Registry};
use guacara_api::guatiao::{FromValue, Provider, Schema, ToValue, Value};
use guacara_api::{
    Acting, Answer, Caller, Host, Listed, Listing, Lock, LockState, Locking, Looked, Looking,
    Placed, Placing, ProviderInfo, Read, Reading, Removing, SecretProvider, Stating, Unlocked,
    Unlocking, Writing, Written,
};
use guacara_secrets_memory::{Memory, MemorySettings, SeedField, SeedItem};

/// What a test turns on a probe instance, found by the `tag` in its settings.
#[derive(Default)]
pub struct Control {
    pub reads: AtomicUsize,
    pub unlocks: AtomicUsize,
    pub unreachable: AtomicBool,
    pub expires_in: AtomicU64,
    pub ask_again_in: AtomicU64,
    pub system_open: AtomicBool,
    pub field_expires_in: AtomicU64,
    /// The provider's own store, so a test can change it behind the library's back.
    pub memory: Mutex<Option<Arc<Memory>>>,
    /// The caller of every call that reached the provider, in order.
    pub callers: Mutex<Vec<Caller>>,
}

pub fn control(tag: &str) -> Arc<Control> {
    static ALL: OnceLock<Mutex<HashMap<String, Arc<Control>>>> = OnceLock::new();
    let mut all = ALL.get_or_init(Mutex::default).lock().unwrap();
    Arc::clone(all.entry(tag.to_owned()).or_default())
}

#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq, Default)]
#[map(default, deny_unknown_fields, crate = ::guacara_api::guatiao)]
pub struct ProbeSettings {
    pub tag: String,
    pub memory: MemorySettings,
    /// Locked until the system opens it: `unlock` with no secret answers waiting.
    pub system_lock: bool,
    /// With `system_lock`: the system cannot show a window ahead, so `unlock` answers `Locked` for a person.
    pub system_by_use: bool,
    /// An item is found by its id in any letter case and by its title, as some providers do.
    pub loose: bool,
    /// A setting that is a secret, to be given by reference.
    pub api_key: Option<guacara_api::guatiao::Secret<String>>,
}

#[derive(Provider)]
#[provider(SecretProvider, config = ProbeSettings, id = "probe", name = "Probe", crate = ::guacara_api::guatiao)]
pub struct Probe {
    memory: Arc<Memory>,
    control: Arc<Control>,
    system_lock: bool,
    system_by_use: bool,
    loose: bool,
    api_key: Option<String>,
}

impl Probe {
    /// The stored id `asked` finds, when it is found loosely.
    fn found(&self, asked: &str, caller: &Caller, host: &dyn Host) -> String {
        let mut listing = Listing::default();
        listing.caller = caller.clone();
        let listed = self.memory.list(listing, host).map(|listed| listed.items);
        listed
            .unwrap_or_default()
            .into_iter()
            .filter(|_| self.loose)
            .find(|item| {
                item.id.eq_ignore_ascii_case(asked) || item.title.as_deref() == Some(asked)
            })
            .map_or_else(|| asked.to_owned(), |item| item.id)
    }

    pub fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }
}

impl TryFrom<ProbeSettings> for Probe {
    type Error = ProviderError;
    fn try_from(settings: ProbeSettings) -> Result<Self, ProviderError> {
        let control = control(&settings.tag);
        PROBE_KEYS
            .get_or_init(Mutex::default)
            .lock()
            .unwrap()
            .insert(
                settings.tag.clone(),
                settings.api_key.as_ref().map(|k| k.expose().clone()),
            );
        let memory = Arc::new(Memory::try_from(settings.memory)?);
        *control.memory.lock().unwrap() = Some(Arc::clone(&memory));
        Ok(Self {
            memory,
            control,
            system_lock: settings.system_lock,
            system_by_use: settings.system_by_use,
            loose: settings.loose,
            api_key: settings.api_key.map(|k| k.expose().clone()),
        })
    }
}

/// The api key each probe was built with, by tag.
pub static PROBE_KEYS: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

pub fn api_key_of(tag: &str) -> Option<Option<String>> {
    PROBE_KEYS.get()?.lock().unwrap().get(tag).cloned()
}

impl SecretProvider for Probe {
    fn describe(&self) -> Result<ProviderInfo, ProviderError> {
        let mut info = self.memory.describe()?;
        info.can_lock = info.can_lock || self.system_lock;
        Ok(info)
    }

    fn read(&self, mut request: Reading, host: &dyn Host) -> Result<Value, ProviderError> {
        request.item = self.found(&request.item, &request.caller, host);
        self.control
            .callers
            .lock()
            .unwrap()
            .push(request.caller.clone());
        self.control.reads.fetch_add(1, Ordering::SeqCst);
        if self.system_lock && !self.control.system_open.load(Ordering::SeqCst) {
            return Read::not(guacara_api::Outcome::Locked, "the system holds it")
                .needing_a_person()
                .to_answer();
        }
        if self.control.unreachable.load(Ordering::SeqCst) {
            return Read::not(guacara_api::Outcome::Unreachable, "down for the test").to_answer();
        }
        let mut read = Read::from_answer(&self.memory.read(request, host)?)?;
        if read.outcome.is_done() && !read.unchanged {
            let expires = self.control.expires_in.load(Ordering::SeqCst);
            let again = self.control.ask_again_in.load(Ordering::SeqCst);
            if expires > 0 {
                read.expires_in = Some(expires);
            }
            if again > 0 {
                read.ask_again_in = Some(again);
            }
            let field = self.control.field_expires_in.load(Ordering::SeqCst);
            if field > 0 {
                for each in &mut read.fields {
                    each.expires_in = Some(field);
                }
            }
        }
        read.to_answer()
    }

    fn state(&self, request: Stating, host: &dyn Host) -> Result<Lock, ProviderError> {
        if self.system_lock && !self.control.system_open.load(Ordering::SeqCst) {
            return Ok(Lock::locked("the system holds it", false));
        }
        self.memory.state(request, host)
    }

    fn unlock(&self, request: Unlocking, host: &dyn Host) -> Result<Value, ProviderError> {
        self.control.unlocks.fetch_add(1, Ordering::SeqCst);
        if self.system_lock && self.system_by_use {
            let mut answer = Unlocked::not(guacara_api::Outcome::Locked, "the prompt comes on use");
            answer.needs_person = true;
            return answer.to_answer();
        }
        if self.system_lock {
            return Unlocked::not(
                guacara_api::Outcome::Waiting,
                "waiting for the system window",
            )
            .to_answer();
        }
        self.memory.unlock(request, host)
    }

    fn lock(&self, request: Locking, host: &dyn Host) -> Result<Lock, ProviderError> {
        self.memory.lock(request, host)
    }

    fn list(&self, request: Listing, host: &dyn Host) -> Result<Listed, ProviderError> {
        self.control
            .callers
            .lock()
            .unwrap()
            .push(request.caller.clone());
        if self.system_lock && !self.control.system_open.load(Ordering::SeqCst) {
            let mut listed = Listed::not(guacara_api::Outcome::Locked, "the system holds it");
            listed.needs_person = true;
            return Ok(listed);
        }
        self.memory.list(request, host)
    }

    fn look(&self, mut request: Looking, host: &dyn Host) -> Result<Looked, ProviderError> {
        request.item = self.found(&request.item, &request.caller, host);
        self.control
            .callers
            .lock()
            .unwrap()
            .push(request.caller.clone());
        self.memory.look(request, host)
    }

    fn places(&self, request: Placing, host: &dyn Host) -> Result<Placed, ProviderError> {
        self.control
            .callers
            .lock()
            .unwrap()
            .push(request.caller.clone());
        self.memory.places(request, host)
    }

    fn write(&self, mut request: Writing, host: &dyn Host) -> Result<Value, ProviderError> {
        if let Some(item) = &request.item {
            request.item = Some(self.found(item, &request.caller, host));
        }
        self.control
            .callers
            .lock()
            .unwrap()
            .push(request.caller.clone());
        self.memory.write(request, host)
    }

    fn remove(&self, request: Removing, host: &dyn Host) -> Result<Written, ProviderError> {
        self.memory.remove(request, host)
    }

    fn act(&self, request: Acting, host: &dyn Host) -> Result<Value, ProviderError> {
        self.memory.act(request, host)
    }
}

mod linked {
    guacara_api::guatiao::local_providers!(
        id = "guacara-test-memory",
        version = "0",
        providers = [guacara_secrets_memory::Memory]
    );
    pub mod probe {
        guacara_api::guatiao::local_providers!(
            id = "guacara-test-probe",
            version = "0",
            providers = [super::super::Probe]
        );
    }
}

/// A registry that links the memory provider and the probe.
pub fn registry() -> Registry {
    let mut registry = Registry::new("guacara-tests", "0");
    registry
        .register_local("memory", linked::library)
        .expect("memory registers");
    registry
        .register_local("probe", linked::probe::library)
        .expect("probe registers");
    registry
}

/// The library cargo built for the plugin crate, found as `guacara_api::testing::plugin_library` does.
pub fn plugin_library() -> PathBuf {
    guacara_api::testing::plugin_library("guacara-secrets-memory-plugin")
}

/// An instance of the probe over `items` that finds an item by any spelling of its id and by its title.
pub fn loose(tag: &str, items: Vec<SeedItem>) -> guacara::InstanceSettings {
    let settings = ProbeSettings {
        tag: tag.to_owned(),
        memory: MemorySettings {
            items,
            ..MemorySettings::default()
        },
        loose: true,
        ..ProbeSettings::default()
    };
    instance("probe", settings.to_value().expect("a value"))
}

pub fn item(id: &str, field: &str, value: &str) -> SeedItem {
    SeedItem {
        id: id.to_owned(),
        fields: vec![SeedField {
            name: field.to_owned(),
            value: value.to_owned().into(),
            ..SeedField::default()
        }],
        ..SeedItem::default()
    }
}

pub fn attended() -> Caller {
    let mut caller = Caller::new("test");
    caller.attended = true;
    caller
}

pub fn unattended() -> Caller {
    Caller::new("test")
}

#[allow(unused)]
fn _uses(_: LockState) {}

/// An instance of `provider` with `settings`.
pub fn instance(provider: &str, settings: Value) -> guacara::InstanceSettings {
    guacara::InstanceSettings {
        provider: provider.to_owned(),
        settings: guacara_api::guatiao::TryAsRef::<guacara_api::guatiao::Map>::try_as_ref(
            &settings,
        )
        .expect("a map")
        .clone(),
        unlock_with: None,
    }
}

/// A name for one test's own endpoint: a socket in a directory of its own, or a named pipe.
pub struct Endpoint {
    path: PathBuf,
}

impl Endpoint {
    pub fn new(name: &str) -> Self {
        let own = format!("guacara-test-{name}-{}", std::process::id());
        #[cfg(windows)]
        let path = PathBuf::from(format!(r"\\.\pipe\{own}"));
        #[cfg(not(windows))]
        let path = {
            use std::os::unix::fs::DirBuilderExt as _;
            // A socket's path is short: the target directory's may be too long for one.
            let dir = std::env::temp_dir().join(own);
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)
                .expect("a directory");
            dir.join("agent.sock")
        };
        Self { path }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        #[cfg(not(windows))]
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// SSH keys made for one test, and the items that hold them. None is kept in the repository.
#[cfg(feature = "sign")]
pub mod keys {
    use guacara_api::guatiao::Secret;
    use guacara_secrets_memory::{SeedField, SeedItem};
    use ssh_key::getrandom::SysRng;
    use ssh_key::rand_core::UnwrapErr;
    use ssh_key::{Algorithm, LineEnding, PrivateKey};

    pub fn made(algorithm: Algorithm) -> PrivateKey {
        PrivateKey::random(&mut UnwrapErr(SysRng), algorithm).expect("a key")
    }

    pub fn field(name: &str, value: &str, public: bool) -> SeedField {
        SeedField {
            name: name.to_owned(),
            value: Secret::new(value.to_owned()),
            kind: String::new(),
            public,
        }
    }

    /// An item of kind `key` that holds `key`, with its public half beside it when `public`.
    pub fn item(id: &str, key: &PrivateKey, public: bool) -> SeedItem {
        let mut fields = vec![field(
            "private_key",
            &key.to_openssh(LineEnding::LF).expect("text"),
            false,
        )];
        if public {
            let text = key.public_key().to_openssh().expect("text");
            fields.push(field("public_key", &text, true));
        }
        SeedItem {
            id: id.to_owned(),
            kind: "key".to_owned(),
            fields,
            ..SeedItem::default()
        }
    }
}

/// Sends one message of the SSH agent protocol and reads its answer.
#[cfg(feature = "ssh-agent")]
pub fn exchange(stream: &coqui_transport_pipe::Stream, request: &[u8]) -> Option<Vec<u8>> {
    use std::io::{Read as _, Write as _};
    let mut stream = stream;
    let mut framed = u32::try_from(request.len()).unwrap().to_be_bytes().to_vec();
    framed.extend_from_slice(request);
    stream.write_all(&framed).ok()?;
    let mut length = [0; 4];
    stream.read_exact(&mut length).ok()?;
    let mut body = vec![0; usize::try_from(u32::from_be_bytes(length)).unwrap()];
    stream.read_exact(&mut body).ok()?;
    Some(body)
}
