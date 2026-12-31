//! What the app serves: the SSH agent over an endpoint of the test's own, and two machines paired over localhost. Keys,
//! identities and PINs are made by the tests.
#![allow(clippy::std_instead_of_core, clippy::std_instead_of_alloc)]

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use coqui_transport_pipe::{PipeName, Stream};
use guacara::Access;
use guacara_api::{Read, Reading};
use guacara_app::*;
use guacara_link::{Asks as _, Error, Identity, Link, PeerId, door};
use guatiao::{FromValue, Map, Secret, TryAsRef, Value};
use signature::Verifier as _;
use ssh_agent_lib::proto::{PublicCredential, Request as Message, Response, SignRequest};
use ssh_encoding::{Decode as _, Decoder, Encode as _};
use ssh_key::getrandom::SysRng;
use ssh_key::rand_core::UnwrapErr;
use ssh_key::{Algorithm, LineEnding, PrivateKey};

const WAIT: Duration = Duration::from_secs(20);
const PASSWORD: &str = "right-horse-7c1";
const SEEDED: &str = "seeded-secret-41d9";

/// One computer with the app on it: a folder with its configuration and identity, and an endpoint of its own.
struct Computer {
    app: AppProvider,
    config: PathBuf,
    endpoint: PathBuf,
    /// Where other programs ask, as the settings name it.
    door: String,
    key: PrivateKey,
}

fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("guacara-app-serving")
        .join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

fn endpoint(name: &str) -> PathBuf {
    let own = format!("guacara-app-test-{name}-{}", std::process::id());
    #[cfg(windows)]
    return PathBuf::from(format!(r"\\.\pipe\{own}"));
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        // A socket's path is short: the target directory's may be too long for one.
        let dir = std::env::temp_dir().join(own);
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .expect("a directory");
        dir.join("s")
    }
}

fn open(config: &Path) -> AppProvider {
    AppProvider::try_from(AppSettings {
        config: Some(config.display().to_string()),
        ..AppSettings::default()
    })
    .expect("opens")
}

impl Computer {
    fn new(name: &str) -> Self {
        let folder = folder(name);
        let endpoint = endpoint(name);
        let door = if cfg!(windows) {
            format!("pipe:guacara-app-door-{name}-{}", std::process::id())
        } else {
            format!("unix:{}", endpoint.with_file_name("d").display())
        };
        let key = PrivateKey::random(&mut UnwrapErr(SysRng), Algorithm::Ed25519).expect("a key");
        let (private, public) = (
            key.to_openssh(LineEnding::LF).expect("text"),
            key.public_key().to_openssh().expect("text"),
        );
        let config = folder.join("guacara.cfg");
        let text = format!(
            r#"
[ssh_agent]
endpoint = '{endpoint}'

[serve]
identity = "identity.pem"
door = '{door}'

[instances.home]
provider = "guacara_secrets_memory"
[instances.home.settings]
password = "{PASSWORD}"
[[instances.home.settings.items]]
id = "deploy"
title = "Deploy key"
kind = "key"
fields = [{{ name = "private_key", kind = "key", value = """{private}""" }}, {{ name = "public_key", value = "{public}", public = true }}]
[[instances.home.settings.items]]
id = "mail"
title = "Mail"
kind = "login"
fields = [{{ name = "password", value = "{SEEDED}", kind = "password" }}]
"#,
            endpoint = endpoint.display(),
            private = private.as_str(),
        );
        std::fs::write(&config, text).expect("written");
        Self {
            app: open(&config),
            config,
            endpoint,
            door,
            key,
        }
    }

    fn unlocked(name: &str) -> Self {
        let computer = Self::new(name);
        computer.unlock();
        computer
    }

    fn unlock(&self) {
        let request = Unlocking {
            secret: Some(Secret::new(PASSWORD.to_owned())),
            input: None,
        };
        let answer = self.app.unlock("home", request).expect("answers");
        let answer = Unlocked::from_value(&answer).expect("an Unlocked");
        assert_eq!(answer.outcome, Outcome::Done);
    }

    fn sharing(&self) -> Sharing {
        self.app.sharing().expect("answers")
    }

    /// Waits for a request to be put to the person.
    fn question(&self) -> Request {
        until("a request", || self.sharing().question)
    }

    fn answer(&self, yes: bool) -> Request {
        let question = self.question();
        self.app.answer_request(question.id, yes).expect("answers");
        question
    }

    /// Asks the agent's endpoint for a signature, on a thread: whether it came, once it was verified.
    fn sign(&self) -> Receiver<bool> {
        let (tell, told) = channel();
        let (endpoint, key) = (self.endpoint.clone(), self.key.public_key().clone());
        thread::spawn(move || {
            let request = Message::SignRequest(SignRequest {
                credential: PublicCredential::Key(key.key_data().clone()),
                data: b"data".to_vec(),
                flags: 0,
            });
            let signed = match asked(&endpoint, &request) {
                Some(Response::SignResponse(signature)) => {
                    key.key_data()
                        .verify(b"data", &signature)
                        .expect("it verifies");
                    true
                }
                _ => false,
            };
            let _ = tell.send(signed);
        });
        told
    }

    /// Has the program that holds `tool` read the login, on a thread of its own.
    fn read_by(&self, tool: &Identity) -> Receiver<Result<Read, Error>> {
        let (tell, told) = channel();
        let knock = self.knock(tool);
        thread::spawn(move || {
            let read = knock().and_then(|link| {
                let mut reading = Reading::default();
                reading.item = "home/mail".to_owned();
                link.read(reading, None)
            });
            let _ = tell.send(read);
        });
        told
    }

    /// Links the program that holds `tool`, when it is called.
    fn knock(&self, tool: &Identity) -> impl Fn() -> Result<Link, Error> + Send + use<> {
        let here = self.app.machines().expect("answers").id.expect("an id");
        let (door, tool) = (self.door.clone(), tool.clone());
        move || {
            let door = door::named(&door).map_err(|error| Error::Unreachable {
                why: error.to_string(),
            })?;
            Link::knock(&door, &tool, here.parse::<PeerId>().expect("an id"))
        }
    }

    /// Makes the configuration file one that cannot be written.
    fn block_file(&self) {
        std::fs::remove_file(&self.config).expect("removed");
        std::fs::create_dir_all(self.config.join("in the way")).expect("a folder");
    }

    fn listed(&self) -> usize {
        match asked(&self.endpoint, &Message::RequestIdentities) {
            Some(Response::IdentitiesAnswer(keys)) => keys.len(),
            other => panic!("{other:?}"),
        }
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        #[cfg(not(windows))]
        if let Some(dir) = self.endpoint.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(started.elapsed() < WAIT, "{what} never came");
        thread::sleep(Duration::from_millis(20));
    }
}

/// One message of the SSH agent protocol and its answer.
fn asked(endpoint: &Path, message: &Message) -> Option<Response> {
    let stream = Stream::connect(&PipeName::at(endpoint).expect("a name")).ok()?;
    let mut request = Vec::new();
    message.encode(&mut request).expect("encoded");
    let mut stream = &stream;
    let length = u32::try_from(request.len()).expect("short");
    stream.write_all(&length.to_be_bytes()).ok()?;
    stream.write_all(&request).ok()?;
    let mut length = [0; 4];
    stream.read_exact(&mut length).ok()?;
    let mut body = vec![0; usize::try_from(u32::from_be_bytes(length)).expect("short")];
    stream.read_exact(&mut body).ok()?;
    Response::decode(&mut Decoder::from_bytes(&body).ok()?).ok()
}

fn done(saved: Result<Saved, guatiao::library::ProviderError>) {
    let saved = saved.expect("answers");
    assert_eq!(saved.outcome, Outcome::Done, "{:?}", saved.why);
}

fn grant(item: &str) -> Grant {
    Grant {
        vault: "home".to_owned(),
        item: Some(item.to_owned()),
    }
}

fn offer(ask: bool) -> SshKeys {
    SshKeys {
        keys: vec![OfferedKey {
            vault: "home".to_owned(),
            item: Some("deploy".to_owned()),
            ask,
        }],
    }
}

#[test]
fn the_agent_is_off_until_it_is_turned_on_and_asks_before_each_signature() {
    let desk = Computer::new("agent");
    let before = desk.sharing();
    assert!(!before.keys.on && !before.machines.on && before.keys.at.is_none());
    assert!(desk.app.ssh_keys().unwrap().keys.is_empty());
    assert!(asked(&desk.endpoint, &Message::RequestIdentities).is_none());

    done(desk.app.serve_keys(true));
    let on = desk.sharing().keys;
    assert_eq!(on.at.as_deref(), desk.endpoint.to_str(), "{:?}", on.why);
    done(desk.app.save_ssh_keys(offer(true)));
    assert_eq!(desk.listed(), 0, "the vault is locked, and is not opened");
    assert!(!desk.sign().recv_timeout(WAIT).unwrap());
    assert!(desk.sharing().question.is_none());

    desk.unlock();
    assert_eq!(desk.listed(), 1);
    let signed = desk.sign();
    let question = desk.answer(true);
    assert_eq!(question.wants, Wants::Sign);
    assert_eq!(
        (question.vault.as_str(), question.item.as_str()),
        ("home", "deploy")
    );
    assert_eq!(question.title.as_deref(), Some("Deploy key"));
    let program = question.program.expect("who asks");
    assert!(
        program.contains(&std::process::id().to_string()),
        "{program}"
    );
    assert!(question.machine.is_none() && !question.private_key);
    assert!(signed.recv_timeout(WAIT).unwrap());

    let refused = desk.sign();
    desk.answer(false);
    assert!(!refused.recv_timeout(WAIT).unwrap());

    done(desk.app.save_ssh_keys(offer(false)));
    assert!(
        desk.sign().recv_timeout(WAIT).unwrap(),
        "it is not asked about"
    );

    // The settings are the file's: the next start serves them.
    done(desk.app.serve_keys(false));
    assert!(asked(&desk.endpoint, &Message::RequestIdentities).is_none());
    assert!(!open(&desk.config).sharing().unwrap().keys.on);
    done(desk.app.serve_keys(true));
}

#[test]
fn a_request_that_waits_is_withdrawn_with_what_allowed_it_and_holds_nothing_up() {
    let desk = Computer::unlocked("withdrawn");
    done(desk.app.save_ssh_keys(offer(true)));
    done(desk.app.serve_keys(true));
    let first = desk.sign();
    desk.question();
    // The library answers everything meanwhile, and changes.
    let items = desk.app.list("home", Listing::default()).unwrap();
    assert_eq!(items.items.len(), 2);
    done(desk.app.save_ssh_keys(SshKeys::default()));
    assert!(!first.recv_timeout(WAIT).unwrap());
    assert!(desk.sharing().question.is_none());

    done(desk.app.save_ssh_keys(offer(true)));
    let second = desk.sign();
    desk.question();
    done(desk.app.serve_keys(false));
    assert!(!second.recv_timeout(WAIT).unwrap(), "it was turned off");
    assert!(desk.sharing().question.is_none());
}

#[test]
fn an_endpoint_another_agent_holds_is_said_in_words() {
    let first = Computer::unlocked("taken");
    done(first.app.serve_keys(true));
    let second = open(&first.config);
    let keys = second.sharing().unwrap().keys;
    assert!(keys.on && keys.at.is_none(), "it was left on in the file");
    let why = keys.why.expect("why not");
    assert!(why.contains("another program already answers at"), "{why}");
}

fn pairing(app: &AppProvider) -> Pairing {
    Pairing::from_value(&app.pairing().expect("answers")).expect("a Pairing")
}

fn begin(app: &AppProvider, name: &str, to: Option<&str>, pin: Option<&str>) {
    begin_with(app, name, to, pin, Access::None);
}

fn begin_with(app: &AppProvider, name: &str, to: Option<&str>, pin: Option<&str>, access: Access) {
    let request = PairingRequest {
        name: name.to_owned(),
        to: to.map(str::to_owned),
        certificate: None,
        pin: pin.map(|pin| Secret::new(pin.to_owned())),
        access,
        ask: None,
    };
    app.pair_machine(request).expect("answers");
}

fn ended(app: &AppProvider) -> Pairing {
    until("the end of a pairing", || {
        let now = pairing(app);
        matches!(now.step, PairingStep::Done | PairingStep::Failed).then_some(now)
    })
}

/// Pairs `laptop` with `desk`, which shows the PIN, and gives the laptop a vault `far` on the desk.
fn paired(desk: &Computer, laptop: &Computer, access: Access) {
    done(desk.app.serve_machines(true, "127.0.0.1:0"));
    let served = desk.sharing().machines;
    let at = served.at.expect("an address");
    begin_with(&desk.app, "laptop", None, None, access);
    let pin = until("a PIN", || pairing(&desk.app).pin);
    assert!(pairing(&desk.app).ends_in.is_some_and(|left| left > 0));
    begin(&laptop.app, "desk", Some(&at), Some(pin.expose()));
    let end = ended(&laptop.app);
    assert_eq!(end.step, PairingStep::Done, "{:?}", end.why);
    let end = ended(&desk.app);
    assert_eq!(end.name.as_deref(), Some("laptop"), "{:?}", end.why);
    assert!(end.pin.is_none());
    let machine = laptop.app.machines().unwrap().machines.remove(0);
    let mut settings = Map::new();
    settings.set("address", machine.address.as_deref().expect("where it is"));
    settings.set("peer", machine.id.as_str());
    let saving = SavingInstance {
        name: "far".to_owned(),
        provider: "remote".to_owned(),
        settings: Some(Value::from(settings)),
        ..SavingInstance::default()
    };
    let saved = laptop.app.save_instance(saving).expect("answers");
    done(Ok(Saved::from_value(&saved).expect("a Saved")));
}

fn read(laptop: &Computer, reference: &'static str) -> Receiver<Revealed> {
    // The laptop's window waits for its answer, so it is asked from a thread over a second opening of its settings.
    let (tell, told) = channel();
    let config = laptop.config.clone();
    thread::spawn(move || {
        let answer = open(&config).read_field(reference).expect("answers");
        let _ = tell.send(Revealed::from_value(&answer).expect("a Revealed"));
    });
    told
}

#[test]
fn two_machines_pair_and_one_reads_what_the_other_grants() {
    let (desk, laptop) = (Computer::unlocked("desk"), Computer::new("laptop"));
    assert!(
        desk.app.machines().unwrap().id.is_none(),
        "looking makes no key"
    );
    paired(&desk, &laptop, Access::None);
    let known = desk.app.machines().unwrap();
    assert!(known.id.is_some_and(|id| id.starts_with("sha256:")));
    assert!(!known.announces && known.not_announced.is_none());
    let mut machine = known.machines[0].clone();
    assert!(machine.keys.is_empty() && machine.secrets.is_empty() && machine.ask);
    let refused = read(&laptop, "secret:far/home/mail").recv_timeout(WAIT);
    assert_eq!(
        refused.unwrap().outcome,
        Outcome::Refused,
        "nothing is granted"
    );
    assert!(desk.sharing().question.is_none(), "and nobody was asked");

    machine.secrets = vec![grant("mail"), grant("deploy")];
    done(desk.app.save_machine(machine.clone()));
    let answer = read(&laptop, "secret:far/home/mail#password");
    let question = desk.answer(true);
    assert_eq!(question.wants, Wants::Read);
    assert_eq!(question.machine.as_deref(), Some("laptop"));
    assert_eq!(question.machine_id.as_deref(), Some(machine.id.as_str()));
    assert_eq!(question.fields, ["password"]);
    assert_eq!(question.title.as_deref(), Some("Mail"));
    assert!(question.program.is_none() && !question.private_key);
    let answer = answer.recv_timeout(WAIT).unwrap();
    assert_eq!(answer.value.expect("a value").expose(), SEEDED);

    // A private key is named as what it is, and several requests are refused at once.
    let first = read(&laptop, "secret:far/home/deploy#private_key");
    assert!(desk.question().private_key);
    let second = read(&laptop, "secret:far/home/mail");
    let shown = until("the second", || {
        let now = desk.sharing();
        (now.same == 1).then_some(now)
    });
    assert_eq!(shown.behind, 1);
    let shown = shown.question.expect("the first");
    desk.app.refuse_requests(shown.id).unwrap();
    for answer in [first, second] {
        let answer = answer.recv_timeout(WAIT).unwrap();
        assert_eq!(answer.outcome, Outcome::Refused);
        assert!(answer.value.is_none());
    }

    done(desk.app.remove_machine("laptop"));
    let gone = read(&laptop, "secret:far/home/mail");
    assert_ne!(gone.recv_timeout(WAIT).unwrap().outcome, Outcome::Done);
    assert!(desk.sharing().question.is_none());
}

#[test]
fn what_another_machine_shares_goes_on_once_it_is_turned_on() {
    let (desk, laptop) = (Computer::unlocked("on-desk"), Computer::new("on-laptop"));
    let tablet = Computer::new("on-tablet");
    paired(&desk, &laptop, Access::Read);
    paired(&laptop, &tablet, Access::Read);
    let known = laptop.app.machines().unwrap().machines;
    let mut machine = known.into_iter().find(|one| one.name == "laptop").unwrap();
    let id = machine.id.clone();
    machine.ask = false;
    done(laptop.app.save_machine(machine));
    let far = "secret:far/far/home/mail#password";
    let refused = read(&tablet, far).recv_timeout(WAIT).unwrap();
    assert_eq!(refused.outcome, Outcome::Refused, "it is off at first");
    assert!(desk.sharing().question.is_none());

    let form = || laptop.app.instance_settings("far").unwrap();
    assert!(!form().passes_on);
    let save = |passes_on| {
        let form = form();
        let saving = SavingInstance {
            name: "far".to_owned(),
            previous: Some("far".to_owned()),
            provider: form.provider,
            settings: Some(form.settings),
            passes_on,
            ..SavingInstance::default()
        };
        let saved = laptop.app.save_instance(saving).expect("answers");
        done(Ok(Saved::from_value(&saved).expect("a Saved")));
    };
    save(Some(true));
    save(None);
    assert!(form().passes_on, "a save that does not say leaves it");
    assert!(!form().passes_on_keys && !form().signs_sha1);
    let answer = laptop.app.save_instance(SavingInstance {
        name: "far".to_owned(),
        previous: Some("far".to_owned()),
        provider: "remote".to_owned(),
        settings: Some(form().settings),
        passes_on_keys: Some(true),
        signs_sha1: Some(true),
        ..SavingInstance::default()
    });
    done(Ok(
        Saved::from_value(&answer.expect("answers")).expect("a Saved")
    ));
    assert!(form().passes_on && form().passes_on_keys && form().signs_sha1);
    assert!(laptop.app.state("far").unwrap().passes_on_keys);
    assert!(laptop.app.state("far").unwrap().passes_on);
    let answer = read(&tablet, far);
    let question = desk.answer(true);
    assert_eq!(question.machine.as_deref(), Some("laptop"));
    assert_eq!(question.asked_first, Some(id));
    let answer = answer.recv_timeout(WAIT).unwrap();
    assert_eq!(answer.value.expect("a value").expose(), SEEDED);
}

#[test]
fn what_listens_for_this_computer_alone_is_not_announced() {
    let desk = Computer::unlocked("told");
    done(desk.app.announce_machines(true));
    let known = desk.app.machines().unwrap();
    assert!(
        known.announces && known.not_announced.is_none(),
        "nothing listens"
    );
    done(desk.app.serve_machines(true, "127.0.0.1:0"));
    let why = desk.app.machines().unwrap().not_announced.expect("why not");
    assert!(why.contains("this computer alone"), "{why}");
    done(desk.app.announce_machines(false));
    let known = desk.app.machines().unwrap();
    assert!(!known.announces && known.not_announced.is_none());
    assert_eq!(desk.app.near(false).unwrap(), Nearby::default());
}

#[test]
fn a_machine_paired_to_modify_changes_what_the_person_reads_and_removes_nothing() {
    let (desk, laptop) = (
        Computer::unlocked("level-desk"),
        Computer::new("level-laptop"),
    );
    paired(&desk, &laptop, Access::Modify);
    let mut machine = desk.app.machines().unwrap().machines.remove(0);
    assert_eq!(machine.access, Access::Modify);
    assert!(machine.ask, "asked unless said otherwise");
    let theirs = laptop.app.machines().unwrap().machines.remove(0);
    assert_eq!(theirs.access, Access::None, "each says what the other may");

    let write = |item: &str, title: &str| {
        let writing = Writing {
            item: Some(item.to_owned()),
            title: Some(title.to_owned()),
            hosts: Some(vec!["mail.example".to_owned()]),
            fields: vec![NewField {
                name: "password".to_owned(),
                value: Secret::new("changed-over-there".to_owned()),
                public: false,
                kind: None,
            }],
            ..Writing::default()
        };
        let (tell, told) = channel();
        let config = laptop.config.clone();
        thread::spawn(move || {
            let answer = open(&config).write("far", writing).expect("answers");
            let _ = tell.send(Written::from_value(&answer).expect("a Written"));
        });
        told
    };
    let answer = write("home/mail", "Post");
    let question = desk.answer(false);
    assert_eq!(question.wants, Wants::Change);
    assert_eq!(question.title.as_deref(), Some("Mail"));
    assert_eq!(question.renamed.as_deref(), Some("Post"));
    assert_eq!(question.sites, Some(vec!["mail.example".to_owned()]));
    assert_eq!(question.fields, ["password"]);
    let refused = answer.recv_timeout(WAIT).unwrap();
    assert_eq!(refused.outcome, Outcome::Refused);

    let answer = write("home/made", "Made there");
    let question = desk.answer(true);
    assert_eq!(question.wants, Wants::Add);
    assert_eq!(question.title.as_deref(), Some("Made there"));
    assert!(question.renamed.is_none());
    let made = answer.recv_timeout(WAIT).unwrap();
    assert_eq!(made.outcome, Outcome::Done, "{:?}", made.why);
    assert_eq!(made.item.as_deref(), Some("home/made"));
    let items = desk.app.list("home", Listing::default()).unwrap().items;
    assert_eq!(items.len(), 3);

    let removed = |app: &AppProvider| {
        app.remove("secret:far/home%2Fmade", Removing::default())
            .expect("answers")
            .outcome
    };
    assert_eq!(removed(&laptop.app), Outcome::Refused);
    machine.access = Access::Full;
    machine.ask = false;
    done(desk.app.save_machine(machine));
    assert_eq!(removed(&laptop.app), Outcome::Done);
    let items = desk.app.list("home", Listing::default()).unwrap().items;
    assert_eq!(items.len(), 2);
}

#[test]
fn a_pairing_that_cannot_be_says_why_and_one_given_up_leaves_nothing() {
    let (desk, laptop) = (Computer::new("pair-desk"), Computer::new("pair-laptop"));
    begin(&desk.app, "laptop", None, None);
    let why = ended(&desk.app).why.expect("why");
    assert!(why.contains("not listening"), "{why}");
    done(desk.app.serve_machines(true, "127.0.0.1:0"));
    begin(&desk.app, "not a name", None, None);
    assert_eq!(pairing(&desk.app).step, PairingStep::Failed);

    let at = desk.sharing().machines.at.expect("an address");
    begin(&desk.app, "laptop", None, None);
    let pin = until("a PIN", || pairing(&desk.app).pin);
    let wrong = if pin.expose().starts_with('1') {
        "2"
    } else {
        "1"
    };
    let wrong = format!("{wrong}{}", &pin.expose()[1..]);
    begin(&laptop.app, "desk", Some(&at), Some(&wrong));
    assert_eq!(ended(&laptop.app).step, PairingStep::Failed);
    assert!(laptop.app.machines().unwrap().machines.is_empty());

    desk.app.stop_pairing().unwrap();
    begin(&laptop.app, "desk", Some(&at), Some(pin.expose()));
    assert_eq!(
        ended(&laptop.app).step,
        PairingStep::Failed,
        "it was given up"
    );
    assert!(desk.app.machines().unwrap().machines.is_empty());

    let taken = open(&desk.config);
    done(taken.serve_machines(true, &at));
    let why = taken.sharing().unwrap().machines.why.expect("why");
    assert!(why.contains("another program already listens"), "{why}");
}

#[test]
fn what_else_is_said_of_a_machine_and_of_letting_machines_in_is_kept() {
    let (desk, laptop) = (Computer::unlocked("else"), Computer::new("else_laptop"));
    paired(&desk, &laptop, Access::Read);
    let held = || desk.app.machines().expect("answers");
    let machine = || held().machines.remove(0);
    assert_eq!(machine().beyond, Some(Vec::new()));
    let sessions = Beyond {
        vault: "home".to_owned(),
        sessions: true,
        ..Beyond::default()
    };
    done(desk.app.save_machine(Machine {
        beyond: Some(Vec::from([sessions.clone()])),
        certificate: Some("sha256:c1".to_owned()),
        ..machine()
    }));
    done(desk.app.save_machine(Machine {
        beyond: None,
        certificate: None,
        ..machine()
    }));
    assert_eq!(machine().beyond, Some(Vec::from([sessions])));
    assert_eq!(machine().certificate.as_deref(), Some("sha256:c1"));
    done(desk.app.save_machine(Machine {
        certificate: Some(String::new()),
        ..machine()
    }));
    assert_eq!(machine().certificate, None);

    // A vault kept by that machine is asked for by the certificate it is known by now.
    let there = laptop.app.machines().expect("answers").machines.remove(0);
    done(laptop.app.save_machine(Machine {
        certificate: Some("sha256:c2".to_owned()),
        ..there
    }));
    let form = laptop.app.instance_settings("far").expect("answers");
    let settings = Map::from_value(&form.settings).expect("a map");
    let shown: Option<&str> = settings
        .get("certificate")
        .and_then(|held| held.try_as_ref());
    assert_eq!(shown, Some("sha256:c2"));

    assert_eq!(held().serving, Serving::default());
    let more = Serving {
        most_through: Some(0),
        most_links: Some(8),
        most_links_of_one: Some(2),
        ..Serving::default()
    };
    done(desk.app.save_serving(more.clone()));
    assert_eq!(held().serving, more);
    assert!(desk.sharing().machines.at.is_some(), "it listens again");
    let refused = desk.app.save_serving(Serving {
        certificate: Some("chain.pem".to_owned()),
        ..more.clone()
    });
    assert_eq!(refused.expect("answers").outcome, Outcome::Refused);
    assert_eq!(held().serving, more);
}

#[test]
fn what_agents_may_do_is_kept_and_nothing_is_allowed_at_first() {
    let desk = Computer::new("agents");
    let mut agents = desk.app.agents().unwrap();
    assert!(agents.reveal.is_empty() && agents.programs.is_empty() && !agents.accept_values);
    assert!(agents.write.is_empty() && agents.variables.is_empty() && !agents.hosts);
    assert_eq!(agents.run, Running::Never);
    let config = desk.config.display().to_string();
    assert_eq!(agents.arguments, ["--config", config.as_str(), "mcp"]);
    agents.reveal = vec![grant("mail")];
    agents.run = Running::Allowlist;
    agents.programs = vec![" git ".to_owned(), String::new(), "git".to_owned()];
    agents.variables = vec!["TOKEN ".to_owned(), " ".to_owned(), "TOKEN".to_owned()];
    agents.write = vec![grant("mail")];
    agents.hosts = true;
    done(desk.app.save_agents(agents));
    let kept = open(&desk.config).agents().unwrap();
    assert_eq!(kept.variables, ["TOKEN"]);
    assert_eq!(kept.write, [grant("mail")]);
    assert!(kept.hosts);
    assert_eq!(kept.programs, ["git"]);
    assert_eq!(kept.reveal, [grant("mail")]);
    assert_eq!(kept.run, Running::Allowlist);
}

#[test]
fn a_program_gets_what_the_person_allowed_and_is_asked_about_once() {
    let computer = Computer::unlocked("programs");
    let on = computer.app.serve_programs(true).expect("answers");
    assert_eq!(on.outcome, Outcome::Done);
    let served = computer.sharing().programs;
    assert!(served.on && served.at.is_some(), "{served:?}");

    let tool = Identity::generate().expect("a key");
    let read = computer.read_by(&tool);
    let question = computer.question();
    assert_eq!(question.wants, Wants::Allow);
    assert_eq!(question.program_id, Some(tool.peer_id().to_string()));
    let this = std::env::current_exe().expect("a path");
    let path = question.program.clone().expect("where it runs from");
    assert_eq!(Path::new(&path).file_name(), this.file_name());
    assert_eq!(question.program_path.as_ref(), Some(&path));
    // Another that comes meanwhile is not queued behind it.
    let other = Identity::generate().expect("a key");
    assert!(
        computer
            .read_by(&other)
            .recv_timeout(WAIT)
            .expect("ends")
            .is_err()
    );
    computer
        .app
        .answer_request(question.id, true)
        .expect("answers");
    assert!(
        computer.sharing().question.is_some(),
        "a yes alone allows nothing"
    );
    let allowed = computer.app.allow_program(question.id, Access::Read, false);
    assert_eq!(allowed.expect("answers").question, None);
    let answer = read.recv_timeout(WAIT).expect("ends").expect("answered");
    assert_eq!(answer.outcome, guacara_api::Outcome::Done);
    assert_eq!(answer.fields[0].value.expose(), SEEDED);

    let held = computer.app.programs().expect("answers").programs;
    assert_eq!(held.len(), 1);
    assert_eq!((held[0].access, held[0].ask), (Access::Read, false));
    assert_eq!(held[0].path.as_deref(), Some(path.as_str()));
    let again = computer.read_by(&tool).recv_timeout(WAIT).expect("ends");
    assert_eq!(again.expect("answered").outcome, guacara_api::Outcome::Done);

    // A listing goes on from one request to the next.
    let link = computer.knock(&tool)().expect("a link");
    let mut listing = guacara_api::Listing::default();
    listing.limit = Some(1);
    let first = link.list(listing.clone(), None).expect("answered");
    listing.after = Some(first.next.expect("another page"));
    let second = link.list(listing, None).expect("answered");
    assert_eq!(second.outcome, guacara_api::Outcome::Done);
    assert_ne!(first.items[0].id, second.items[0].id);

    // A no is kept: the next request is refused with no question.
    let refused = computer.read_by(&other);
    computer.answer(false);
    assert!(refused.recv_timeout(WAIT).expect("ends").is_err());
    assert!(
        computer
            .read_by(&other)
            .recv_timeout(WAIT)
            .expect("ends")
            .is_err()
    );
    // Neither does another key get one asked: it runs from where the refused one does.
    let fresh = Identity::generate().expect("a key");
    let refused = computer.read_by(&fresh).recv_timeout(WAIT).expect("ends");
    assert!(refused.is_err());
    assert_eq!(computer.sharing().question, None);
    assert_eq!(computer.app.programs().expect("answers").programs.len(), 2);

    // What a locked vault holds is not there, whatever was allowed.
    computer.app.lock("home").expect("answers");
    let locked = computer.read_by(&tool).recv_timeout(WAIT).expect("ends");
    assert_eq!(
        locked.expect("answered").outcome,
        guacara_api::Outcome::Locked
    );
    computer.unlock();

    let mut none = held[0].clone();
    none.access = Access::None;
    assert_eq!(
        computer.app.save_program(none).expect("answers").outcome,
        Outcome::Done
    );
    assert!(
        computer
            .read_by(&tool)
            .recv_timeout(WAIT)
            .expect("ends")
            .is_err()
    );

    // A forgotten one is new again.
    let gone = computer.app.remove_program(&held[0].name).expect("answers");
    assert_eq!(gone.outcome, Outcome::Done);
    let asked = computer.read_by(&tool);
    assert_eq!(computer.answer(false).wants, Wants::Allow);
    assert!(asked.recv_timeout(WAIT).expect("ends").is_err());

    let off = computer.app.serve_programs(false).expect("answers");
    assert_eq!(off.outcome, Outcome::Done);
    assert!(
        computer
            .read_by(&tool)
            .recv_timeout(WAIT)
            .expect("ends")
            .is_err()
    );
}

#[test]
fn what_is_taken_away_is_gone_also_when_it_cannot_be_written() {
    let computer = Computer::unlocked("unwritten");
    done(computer.app.serve_programs(true));
    done(computer.app.serve_keys(true));
    let tool = Identity::generate().expect("a key");
    let read = computer.read_by(&tool);
    let question = computer.question();
    let allowed = computer.app.allow_program(question.id, Access::Read, true);
    allowed.expect("answers");
    let asked = computer.answer(true);
    assert_eq!(
        (asked.wants, asked.program_path),
        (Wants::Read, question.program)
    );
    assert!(read.recv_timeout(WAIT).expect("ends").is_ok());

    computer.block_file();
    let told = |saved: Result<Saved, _>| {
        let saved: Saved = saved.unwrap_or_else(|_| panic!("answers"));
        assert_eq!(saved.outcome, Outcome::Unavailable);
        assert!(saved.why.expect("why").contains("until the app is closed"));
    };
    let name = computer.app.programs().expect("answers").programs[0].clone();
    told(computer.app.save_program(Program {
        access: Access::None,
        ..name.clone()
    }));
    let refused = computer.read_by(&tool).recv_timeout(WAIT).expect("ends");
    assert!(refused.is_err());
    told(computer.app.remove_program(&name.name));
    assert!(
        computer
            .app
            .programs()
            .expect("answers")
            .programs
            .is_empty()
    );
    told(computer.app.serve_programs(false));
    assert!(computer.knock(&tool)().is_err());
    told(computer.app.serve_keys(false));
    assert!(asked_nothing(&computer.endpoint));
    // Nothing is turned on that could not be kept.
    let on = computer.app.serve_programs(true).expect("answers");
    assert_eq!(on.outcome, Outcome::Unavailable);
    assert!(!computer.sharing().programs.on);
}

fn asked_nothing(endpoint: &Path) -> bool {
    asked(endpoint, &Message::RequestIdentities).is_none()
}

/// The status and the text of the answer to `GET line` with `key`.
fn get(at: &str, line: &str, key: &str) -> (u16, String) {
    let mut stream = std::net::TcpStream::connect(at).expect("it answers");
    let asked = format!(
        "GET {line} HTTP/1.1\r\nHost: {at}\r\nAuthorization: Bearer {key}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(asked.as_bytes()).expect("sent");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("an answer");
    let status = answer.split(' ').nth(1).and_then(|code| code.parse().ok());
    (status.expect("a status"), answer)
}

#[test]
fn a_script_with_a_key_reads_over_http_what_it_may_until_the_key_is_removed() {
    let computer = Computer::unlocked("web");
    let app = &computer.app;
    let first = app.web().expect("answers");
    assert_eq!(
        (first.on, first.address.as_str()),
        (false, "127.0.0.1:7723")
    );
    assert!(!computer.sharing().web.on);
    let wanted = Web {
        on: true,
        address: "127.0.0.1:0".to_owned(),
        hosts: vec![" vaults.example.org ".to_owned(), String::new()],
        ..Web::default()
    };
    let saved = app.serve_web(wanted).expect("answers");
    assert_eq!(saved.outcome, Outcome::Done, "{:?}", saved.why);
    assert_eq!(app.web().expect("answers").hosts, ["vaults.example.org"]);
    let at = computer.sharing().web.at.expect("it listens");

    let add = |name: &str| {
        let made = app.add_key(name, Access::Read, false).expect("answers");
        KeyMade::from_value(&made).expect("a KeyMade")
    };
    let made = add("backup");
    assert_eq!(made.outcome, Outcome::Done, "{:?}", made.why);
    let key = made.key.expect("a key").into_inner();
    let kept = std::fs::read_to_string(&computer.config).expect("read");
    assert!(kept.contains("backup") && !kept.contains(&key));
    let again = add("backup");
    assert!(again.outcome == Outcome::Conflict && again.key.is_none());
    assert_eq!(add("no name").outcome, Outcome::Refused);

    let line = "/v1/items/home%2Fmail/fields";
    let (status, read) = get(&at, line, &key);
    assert!(status == 200 && read.contains(SEEDED), "{status}");
    assert_eq!(get(&at, line, "guacara_none").0, 401);

    let program = || app.programs().expect("answers").programs.remove(0);
    let mut held = program();
    assert!(held.by_key && held.runs_programs == Some(false));
    held.runs_programs = Some(true);
    assert_eq!(
        app.save_program(held).expect("answers").outcome,
        Outcome::Done
    );
    let mut held = program();
    held.runs_programs = None;
    held.access = Access::None;
    assert_eq!(
        app.save_program(held).expect("answers").outcome,
        Outcome::Done
    );
    assert_eq!(program().runs_programs, Some(true), "what is absent stays");
    let (status, refused) = get(&at, line, &key);
    assert!(status == 403 && !refused.contains(SEEDED));

    assert_eq!(
        app.remove_program("backup").expect("answers").outcome,
        Outcome::Done
    );
    assert_eq!(get(&at, line, &key).0, 401);
    assert_eq!(
        app.serve_web(Web::default()).expect("answers").outcome,
        Outcome::Done
    );
    assert!(std::net::TcpStream::connect(&at).is_err());
    assert_eq!(app.web().expect("answers").address, "127.0.0.1:0");
}
