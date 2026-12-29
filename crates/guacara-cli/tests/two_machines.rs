//! Two `guacara` processes paired over localhost, each with a configuration and an identity of its own: one signs with a
//! key the other holds and reads the one secret it is granted.

extern crate alloc;

#[path = "../../guacara/tests/common/endpoint.rs"]
mod endpoint;
#[path = "../../guacara/tests/common/exchange.rs"]
mod exchange;
#[path = "../../guacara/tests/common/keys.rs"]
mod keys;

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Output, Stdio};

use coqui_transport_pipe::{PipeName, Stream};
use endpoint::Endpoint;
use keys::made;
use signature::Verifier;
use ssh_agent_lib::proto::{PublicCredential, Request, Response, SignRequest};
use ssh_encoding::{Decode, Decoder, Encode};
use ssh_key::{Algorithm, LineEnding, PublicKey};

const SECRET: &str = "marker-52c1";

struct Running(Child, BufReader<ChildStdout>);

impl Running {
    fn line(&mut self) -> String {
        let mut line = String::new();
        self.1.read_line(&mut line).expect("a line");
        line.trim_end().to_owned()
    }

    /// The rest of the line that starts with `word`.
    fn after(&mut self, word: &str) -> String {
        let line = self.line();
        line.strip_prefix(word)
            .unwrap_or_else(|| panic!("{line:?} is not {word:?}"))
            .to_owned()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// One machine: a directory that holds its configuration and its identity.
struct Machine(PathBuf);

impl Machine {
    fn new(name: &str, config: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("guacara-two-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        let machine = Self(dir);
        std::fs::write(
            machine.config(),
            format!(
                "# {name}\n[serve]\nidentity = \"identity.pem\"\nlisten = \"127.0.0.1:0\"\n{config}"
            ),
        )
        .expect("written");
        machine
    }

    fn config(&self) -> PathBuf {
        self.0.join("guacara.cfg")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_guacara"));
        command
            .arg("--config")
            .arg(self.config())
            .args(args)
            .env_remove("GUACARA_LOG")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn start(&self, args: &[&str]) -> Running {
        let mut child = self
            .command(args)
            .stderr(Stdio::null())
            .spawn()
            .expect("it starts");
        let out = BufReader::new(child.stdout.take().expect("its output"));
        Running(child, out)
    }

    fn run(&self, args: &[&str], input: Option<&str>) -> Output {
        let mut command = self.command(args);
        if input.is_some() {
            command.stdin(Stdio::piped());
        }
        let mut child = command.spawn().expect("it starts");
        if let Some(input) = input {
            let mut stdin = child.stdin.take().expect("its input");
            stdin.write_all(input.as_bytes()).expect("written");
        }
        child.wait_with_output().expect("it ends")
    }

    fn append(&self, text: &str) {
        let mut held = std::fs::read_to_string(self.config()).expect("read");
        held.push_str(text);
        std::fs::write(self.config(), held).expect("written");
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn sign(endpoint: &Path, key: &PublicKey) -> bool {
    let request = Request::SignRequest(SignRequest {
        credential: PublicCredential::Key(key.key_data().clone()),
        data: b"a challenge".to_vec(),
        flags: 0,
    });
    let mut body = Vec::new();
    request.encode(&mut body).unwrap();
    let stream = Stream::connect(&PipeName::at(endpoint).unwrap()).expect("connected");
    let answer = exchange::exchange(&stream, &body).expect("an answer");
    match Response::decode(&mut Decoder::from_bytes(&answer).unwrap()).unwrap() {
        Response::SignResponse(signature) => {
            key.key_data()
                .verify(b"a challenge", &signature)
                .expect("it verifies");
            true
        }
        _ => false,
    }
}

#[test]
fn a_paired_machine_signs_with_a_key_and_reads_the_secret_it_is_granted() {
    let key = made(Algorithm::Ed25519);
    let private = key.to_openssh(LineEnding::LF).unwrap();
    let holds = Machine::new(
        "holds",
        &format!(
            "[instances.vault]\nprovider = \"guacara_secrets_memory\"\n\
             [[instances.vault.settings.items]]\nid = \"github\"\n\
             [[instances.vault.settings.items.fields]]\nname = \"password\"\nvalue = \"{SECRET}-github\"\n\
             [[instances.vault.settings.items]]\nid = \"prod\"\n\
             [[instances.vault.settings.items.fields]]\nname = \"password\"\nvalue = \"{SECRET}-prod\"\n\
             [[instances.vault.settings.items]]\nid = \"key\"\nkind = \"key\"\n\
             [[instances.vault.settings.items.fields]]\nname = \"private_key\"\nvalue = '''\n{}'''\n",
            private.as_str()
        ),
    );
    let asks = Machine::new("asks", "");

    // A wrong PIN pairs nothing; the right one pairs both ways and grants nothing.
    let mut waiting = holds.start(&["peers", "pair", "laptop"]);
    let at = waiting.after("listening ");
    let pin = waiting.after("pin ");
    let wrong = if pin.starts_with('0') { "1" } else { "0" }.to_owned() + &pin[1..];
    let refused = asks.run(&["peers", "pair", "desk", "--to", &at], Some(&wrong));
    assert!(!refused.status.success());
    // The wrong one spent the PIN shown, and another is shown without starting again.
    waiting.after("it stands for ");
    let at = waiting.after("listening ");
    let pin = waiting.after("pin ");
    let paired = asks.run(&["peers", "pair", "desk", "--to", &at], Some(&pin));
    assert!(paired.status.success(), "{}", text(&paired.stderr));
    assert!(!text(&paired.stderr).contains(&pin));
    waiting.line();
    assert!(waiting.after("paired laptop ").starts_with("sha256:"));
    assert!(waiting.0.wait().unwrap().success());
    let again = holds.run(&["peers", "pair", "laptop"], None);
    assert_eq!(again.status.code(), Some(2), "a name is paired once");

    // What listens for this computer alone is served and not announced.
    let mut serving = holds.start(&["serve", "--announce"]);
    let at = serving.after("listening ");
    let id = serving.after("id ");
    let listed = text(&asks.run(&["peers", "list"], None).stdout);
    assert!(listed.contains(&id) && listed.contains("keys: none"));

    // This side's instance and the address it is served at now.
    let own = asks.0.join("identity.pem");
    let config = std::fs::read_to_string(asks.config()).unwrap();
    let line = config
        .lines()
        .find(|line| line.starts_with("address = "))
        .expect("the address was kept");
    let config = config.replace(line, &format!("address = \"{at}\""));
    std::fs::write(asks.config(), config).unwrap();
    asks.append(&format!(
        "\n[instances.desk]\nprovider = \"remote\"\n[instances.desk.settings]\naddress = \"{at}\"\npeer = \"{id}\"\nidentity = {:?}\n",
        own.display().to_string()
    ));
    let endpoint = Endpoint::new("two");
    let shown = endpoint.path().display().to_string();
    let mut agent = asks.start(&["ssh-agent", "--from", "desk", "--endpoint", &shown]);
    assert_eq!(agent.after("SSH_AUTH_SOCK="), shown);
    let get = |item: &str| {
        let reference = format!("secret:desk/vault%2F{item}#password");
        asks.run(&["get", "--show", &reference], None)
    };
    assert!(!sign(endpoint.path(), key.public_key()));
    assert_eq!(get("github").status.code(), Some(6), "paired, not granted");

    // Granted while it runs, still to be confirmed, with nobody to ask.
    holds.append("keys = [\"vault/key\"]\nsecrets = [\"vault/github\"]\n");
    assert!(!sign(endpoint.path(), key.public_key()));
    assert_eq!(get("github").status.code(), Some(6));
    holds.append("confirm = false\n");
    assert!(sign(endpoint.path(), key.public_key()));
    let given = get("github");
    assert_eq!(text(&given.stdout), format!("{SECRET}-github\n"));
    assert!(given.status.success());
    let other = get("prod");
    assert_eq!(other.status.code(), Some(6));
    assert!(!text(&other.stdout).contains(SECRET) && !text(&other.stderr).contains(SECRET));
    let items = text(&asks.run(&["list", "desk"], None).stdout);
    assert!(items.contains("vault/github") && !items.contains("prod"));

    // Removed: its table is gone, the rest of the file is as it was, and the standing link ends.
    let removed = holds.run(&["peers", "remove", "laptop"], None);
    assert!(removed.status.success(), "{}", text(&removed.stderr));
    let left = std::fs::read_to_string(holds.config()).unwrap();
    assert!(left.starts_with("# holds\n") && !left.contains("[peers."));
    assert!(!sign(endpoint.path(), key.public_key()));
    assert_ne!(get("github").status.code(), Some(0));
}

#[test]
fn a_machine_paired_with_a_level_does_what_the_level_says() {
    let holds = Machine::new(
        "level-holds",
        &format!(
            "[instances.vault]\nprovider = \"guacara_secrets_memory\"\n\
             [[instances.vault.settings.items]]\nid = \"github\"\n\
             [[instances.vault.settings.items.fields]]\nname = \"password\"\nvalue = \"{SECRET}-github\"\n"
        ),
    );
    let asks = Machine::new("level-asks", "");
    let mut waiting = holds.start(&["peers", "pair", "laptop", "--access", "modify"]);
    let at = waiting.after("listening ");
    let pin = waiting.after("pin ");
    let paired = asks.run(&["peers", "pair", "desk", "--to", &at], Some(&pin));
    assert!(paired.status.success(), "{}", text(&paired.stderr));
    waiting.line();
    waiting.after("paired laptop ");
    assert!(waiting.0.wait().unwrap().success());
    let listed = text(&holds.run(&["peers", "list"], None).stdout);
    assert!(listed.contains("access: modify") && listed.contains("confirm: true"));
    let there = text(&asks.run(&["peers", "list"], None).stdout);
    assert!(there.contains("access: none"), "{there}");

    // The level is this table's last line, so what is added belongs to it.
    holds.append("confirm = false\n");
    let mut serving = holds.start(&["serve"]);
    let at = serving.after("listening ");
    let id = serving.after("id ");
    let own = asks.0.join("identity.pem");
    asks.append(&format!(
        "\n[instances.desk]\nprovider = \"remote\"\n[instances.desk.settings]\naddress = \"{at}\"\npeer = \"{id}\"\nidentity = {:?}\n",
        own.display().to_string()
    ));
    let made = "secret:desk/vault%2Fmade#password";
    let set = asks.run(&["set", made], Some("made-over-there"));
    assert!(set.status.success(), "{}", text(&set.stderr));
    let given = asks.run(&["get", "--show", made], None);
    assert_eq!(text(&given.stdout), "made-over-there\n");
    let removed = asks.run(&["remove", "--yes", "secret:desk/vault%2Fmade"], None);
    assert_eq!(removed.status.code(), Some(6), "{}", text(&removed.stderr));

    // Kept back while it runs, and the machine is still taken out of the file whole.
    holds.append("\n[[peers.laptop.rules]]\non = \"vault/github\"\ndeny = [\"full\"]\n");
    let listed = text(&holds.run(&["peers", "list"], None).stdout);
    assert!(
        listed.contains("rule on vault/github: allow none; deny full"),
        "{listed}"
    );
    let kept = asks.run(
        &["get", "--show", "secret:desk/vault%2Fgithub#password"],
        None,
    );
    let said = text(&kept.stdout) + &text(&kept.stderr);
    assert!(!kept.status.success() && said.contains("refused"), "{said}");
    assert!(!said.contains(SECRET));
    let given = asks.run(&["get", "--show", made], None);
    assert_eq!(text(&given.stdout), "made-over-there\n");
    let gone = holds.run(&["peers", "remove", "laptop"], None);
    assert!(gone.status.success(), "{}", text(&gone.stderr));
    assert!(!text(&holds.run(&["peers", "list"], None).stdout).contains("rule on"));
}

#[test]
fn a_script_with_a_key_reads_over_http_and_not_once_it_is_taken_out() {
    let holds = Machine::new(
        "http",
        &format!(
            "[instances.vault]\nprovider = \"guacara_secrets_memory\"\n\
             [[instances.vault.settings.items]]\nid = \"mail\"\n\
             [[instances.vault.settings.items.fields]]\nname = \"password\"\nvalue = \"{SECRET}-mail\"\n"
        ),
    );
    let made = holds.run(
        &["clients", "add", "script", "--access", "read", "--unasked"],
        None,
    );
    assert!(made.status.success(), "{}", text(&made.stderr));
    let key = text(&made.stdout).trim_end().to_owned();
    assert!(key.starts_with("guacara_") && !text(&made.stderr).contains(&key));
    let kept = std::fs::read_to_string(holds.config()).expect("read");
    assert!(kept.starts_with("# http") && !kept.contains(&key));
    let listed = holds.run(&["clients", "list"], None);
    assert!(text(&listed.stdout).starts_with("script\tread\tunasked\tsha256:"));
    let again = holds.run(&["clients", "add", "script"], None);
    assert_eq!(again.status.code(), Some(2));

    let mut serving = holds.start(&["serve", "--http", "127.0.0.1:0"]);
    serving.after("listening ");
    serving.after("id ");
    let at = serving.after("http ");
    let read = || {
        let mut stream = std::net::TcpStream::connect(&at).expect("it answers");
        let request = format!(
            "GET /v1/items/vault%2Fmail/fields HTTP/1.1\r\nHost: {at}\r\nAuthorization: Bearer {key}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).expect("sent");
        let mut answer = String::new();
        std::io::Read::read_to_string(&mut stream, &mut answer).expect("an answer");
        answer
    };
    let answer = read();
    assert!(answer.starts_with("HTTP/1.1 200") && answer.contains(&format!("{SECRET}-mail")));
    let removed = holds.run(&["clients", "remove", "script"], None);
    assert!(removed.status.success(), "{}", text(&removed.stderr));
    let answer = read();
    assert!(
        answer.starts_with("HTTP/1.1 401") && !answer.contains(SECRET),
        "{answer}"
    );
    let gone = holds.run(&["clients", "remove", "script"], None);
    assert_eq!(gone.status.code(), Some(4));
}
