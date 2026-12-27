//! Real OpenSSH against `guacara ssh-agent`: `ssh-add` lists, `ssh-keygen -Y` signs and verifies, and `ssh` logs in to
//! an `sshd` of the test's own on localhost.
//!
//! Every key is made by `ssh-keygen` for the test. `SSH_AUTH_SOCK` is set on the test's own children only, always, so
//! no other agent is reached, and nothing below the home directory is read. A program that is not installed skips
//! what needs it, saying so.

extern crate alloc;

#[path = "../../guacara/tests/common/endpoint.rs"]
mod endpoint;

use core::time::Duration;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Instant;

use endpoint::Endpoint;

/// OpenSSH's program `name`: the system's own on Windows, where another build may not open named pipes.
fn openssh(name: &str) -> Option<PathBuf> {
    let found = if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")?;
        let path = Path::new(&root)
            .join("System32")
            .join("OpenSSH")
            .join(format!("{name}.exe"));
        path.is_file().then_some(path)
    } else {
        std::env::var_os("PATH")
            .into_iter()
            .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
            .chain([PathBuf::from("/usr/sbin")])
            .map(|dir| dir.join(name))
            .find(|path| path.is_file())
    };
    if found.is_none() {
        eprintln!("skipped: {name} is not installed");
    }
    found
}

/// A directory for one test, removed after it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("guacara-openssh-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A child that is ended with the test.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn done(what: &str, output: &Output) -> String {
    assert!(
        output.status.success(),
        "{what}: {}{}",
        text(&output.stdout),
        text(&output.stderr)
    );
    text(&output.stdout)
}

/// Asserts that `keygen` does not sign `data` with the key `public` through the agent. Some builds of `ssh-keygen` then ask for
/// the key's passphrase and wait for a console that is not there: they are ended.
fn does_not_sign(keygen: &Path, endpoint: &Endpoint, public: &Path, data: &Path) {
    let child = with_agent(keygen, endpoint)
        .args(["-Y", "sign", "-n", "file", "-f"])
        .arg(public)
        .arg(data)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("ssh-keygen runs");
    let mut child = Running(child);
    let end = Instant::now() + Duration::from_secs(30);
    while Instant::now() < end {
        if let Some(status) = child.0.try_wait().expect("its state") {
            assert!(!status.success(), "{} signs", public.display());
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(child);
    let mut signature = data.as_os_str().to_owned();
    signature.push(".sig");
    assert!(!Path::new(&signature).exists(), "nothing is signed");
}

/// The types of key made for a test, each with its item's name.
const TYPES: [(&str, &[&str]); 4] = [
    ("ed25519", &["-t", "ed25519"]),
    ("p256", &["-t", "ecdsa", "-b", "256"]),
    ("p384", &["-t", "ecdsa", "-b", "384"]),
    ("rsa", &["-t", "rsa", "-b", "2048"]),
];

/// Makes a key of each type and writes a configuration whose instance `vault` holds them, `offered` of them named to
/// the agent. Each private key file is removed once it is in the configuration, so only the agent can sign with it.
fn configured(scratch: &Scratch, keygen: &Path, offered: &[&str], more: &str) -> PathBuf {
    let mut config = format!(
        "[ssh_agent]\nkeys = [{}]\n{more}\n[instances.vault]\nprovider = \"guacara_secrets_memory\"\n[instances.vault.settings]\n",
        offered
            .iter()
            .map(|name| format!("\"vault/{name}\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    for (name, kind) in TYPES {
        let file = scratch.path(name);
        let made = Command::new(keygen)
            .args(["-q", "-N", "", "-C", name])
            .args(kind)
            .arg("-f")
            .arg(&file)
            .stdin(Stdio::null())
            .output()
            .expect("ssh-keygen runs");
        done("ssh-keygen makes a key", &made);
        let private = std::fs::read_to_string(&file).expect("the key");
        std::fs::remove_file(&file).expect("removed");
        config.push_str(&format!(
            "[[instances.vault.settings.items]]\nid = \"{name}\"\nkind = \"key\"\n\
             [[instances.vault.settings.items.fields]]\nname = \"private_key\"\nvalue = '''\n{private}'''\n"
        ));
    }
    let path = scratch.path("guacara.toml");
    std::fs::write(&path, config).expect("written");
    path
}

/// Starts `guacara ssh-agent` at `endpoint` and waits until it says it listens.
fn agent(config: &Path, endpoint: &Endpoint) -> Running {
    let mut child = Command::new(env!("CARGO_BIN_EXE_guacara"))
        .arg("--config")
        .arg(config)
        .args(["ssh-agent", "--endpoint"])
        .arg(endpoint.path())
        .env_remove("GUACARA_LOG")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the agent starts");
    let mut line = String::new();
    BufReader::new(child.stdout.take().expect("its output"))
        .read_line(&mut line)
        .expect("a line");
    let running = Running(child);
    assert_eq!(
        line.trim_end(),
        format!("SSH_AUTH_SOCK={}", endpoint.path().display())
    );
    running
}

fn with_agent(program: &Path, endpoint: &Endpoint) -> Command {
    let mut command = Command::new(program);
    command
        .env("SSH_AUTH_SOCK", endpoint.path())
        .stdin(Stdio::null());
    command
}

#[test]
fn ssh_add_lists_and_ssh_keygen_signs_with_each_type_of_key() {
    let (Some(keygen), Some(ssh_add)) = (openssh("ssh-keygen"), openssh("ssh-add")) else {
        return;
    };
    let scratch = Scratch::new("sign");
    let config = configured(&scratch, &keygen, &["ed25519", "p256", "rsa"], "");
    let endpoint = Endpoint::new("openssh-sign");
    let _agent = agent(&config, &endpoint);

    let listed = with_agent(&ssh_add, &endpoint)
        .arg("-L")
        .output()
        .expect("ssh-add runs");
    let listed = done("ssh-add -L", &listed);
    let key = |line: &str| {
        line.split(' ')
            .take(2)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let mut found: Vec<Vec<String>> = listed.lines().map(key).collect();
    let mut wanted: Vec<Vec<String>> = ["ed25519", "p256", "rsa"]
        .iter()
        .map(|name| key(&std::fs::read_to_string(scratch.path(&format!("{name}.pub"))).unwrap()))
        .collect();
    found.sort();
    wanted.sort();
    assert_eq!(found, wanted, "the offered keys and no other");
    assert!(!listed.contains("p384"));
    let short = with_agent(&ssh_add, &endpoint)
        .arg("-l")
        .output()
        .expect("ssh-add runs");
    assert_eq!(done("ssh-add -l", &short).lines().count(), 3);

    let data = scratch.path("data");
    std::fs::write(&data, b"what is signed\n").expect("written");
    for (name, _) in TYPES {
        let public = scratch.path(&format!("{name}.pub"));
        let signature = scratch.path("data.sig");
        let _ = std::fs::remove_file(&signature);
        if name == "p384" {
            // It is not offered.
            does_not_sign(&keygen, &endpoint, &public, &data);
            continue;
        }
        let signed = with_agent(&keygen, &endpoint)
            .args(["-Y", "sign", "-n", "file", "-f"])
            .arg(&public)
            .arg(&data)
            .output()
            .expect("ssh-keygen runs");
        done(name, &signed);
        let signers = scratch.path("signers");
        let line = std::fs::read_to_string(&public).expect("a public key");
        std::fs::write(&signers, format!("me {line}")).expect("written");
        let verified = with_agent(&keygen, &endpoint)
            .args(["-Y", "verify", "-I", "me", "-n", "file", "-f"])
            .arg(&signers)
            .arg("-s")
            .arg(&signature)
            .stdin(std::fs::File::open(&data).expect("the data"))
            .output()
            .expect("ssh-keygen runs");
        assert!(done(name, &verified).contains("Good \"file\" signature"));
    }

    // Adding and removing are refused, and the keys stay.
    let other = scratch.path("other");
    let made = Command::new(&keygen)
        .args(["-q", "-N", "", "-t", "ed25519", "-f"])
        .arg(&other)
        .output()
        .expect("ssh-keygen runs");
    done("another key", &made);
    for refused in [other.as_os_str(), "-D".as_ref()] {
        let output = with_agent(&ssh_add, &endpoint)
            .arg(refused)
            .output()
            .expect("ssh-add runs");
        assert!(!output.status.success(), "{refused:?}");
        let after = with_agent(&ssh_add, &endpoint)
            .arg("-l")
            .output()
            .expect("ssh-add runs");
        assert_eq!(done("ssh-add -l", &after).lines().count(), 3);
    }
}

#[test]
fn a_key_to_confirm_is_listed_and_does_not_sign_with_nobody_to_ask() {
    let (Some(keygen), Some(ssh_add)) = (openssh("ssh-keygen"), openssh("ssh-add")) else {
        return;
    };
    let scratch = Scratch::new("confirm");
    let config = configured(
        &scratch,
        &keygen,
        &["ed25519"],
        "confirm = [\"vault/ed25519\"]",
    );
    let endpoint = Endpoint::new("openssh-confirm");
    let _agent = agent(&config, &endpoint);
    let listed = with_agent(&ssh_add, &endpoint)
        .arg("-l")
        .output()
        .expect("ssh-add runs");
    assert_eq!(done("ssh-add -l", &listed).lines().count(), 1);
    let data = scratch.path("data");
    std::fs::write(&data, b"what is signed\n").expect("written");
    does_not_sign(&keygen, &endpoint, &scratch.path("ed25519.pub"), &data);
}

/// A login over real SSH, where an `sshd` can be run by an ordinary user.
#[cfg(unix)]
#[test]
fn ssh_logs_in_with_each_type_of_key() {
    let (Some(keygen), Some(ssh), Some(sshd)) =
        (openssh("ssh-keygen"), openssh("ssh"), openssh("sshd"))
    else {
        return;
    };
    let scratch = Scratch::new("login");
    let config = configured(&scratch, &keygen, &["ed25519", "p256", "p384", "rsa"], "");
    let endpoint = Endpoint::new("openssh-login");
    let _agent = agent(&config, &endpoint);

    let host_key = scratch.path("host");
    let made = Command::new(&keygen)
        .args(["-q", "-N", "", "-t", "ed25519", "-f"])
        .arg(&host_key)
        .output()
        .expect("ssh-keygen runs");
    done("a host key", &made);
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a port")
        .port();
    let accepted = scratch.path("accepted");
    std::fs::write(&accepted, "").expect("written");
    let server = scratch.path("sshd_config");
    std::fs::write(
        &server,
        format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\nPidFile none\n\
             StrictModes no\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\n",
            host_key.display(),
            accepted.display()
        ),
    )
    .expect("written");
    let _sshd = Running(
        Command::new(&sshd)
            .args(["-D", "-e", "-f"])
            .arg(&server)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("sshd starts"),
    );
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(core::time::Duration::from_millis(50));
    }
    let user = text(
        &Command::new("id")
            .arg("-un")
            .output()
            .expect("id runs")
            .stdout,
    );
    let login = |scratch: &Scratch| {
        with_agent(&ssh, &endpoint)
            .args(["-F", "/dev/null", "-p", &port.to_string()])
            .args(["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=no"])
            .args([
                "-o",
                "IdentityFile=none",
                "-o",
                "GlobalKnownHostsFile=/dev/null",
            ])
            .arg("-o")
            .arg(format!(
                "UserKnownHostsFile={}",
                scratch.path("known").display()
            ))
            .arg(format!("{}@127.0.0.1", user.trim()))
            .args(["echo", "logged", "in"])
            .output()
            .expect("ssh runs")
    };
    assert!(!login(&scratch).status.success(), "no key is accepted yet");
    for (name, _) in TYPES {
        std::fs::copy(scratch.path(&format!("{name}.pub")), &accepted).expect("copied");
        assert_eq!(done(name, &login(&scratch)), "logged in\n", "{name}");
    }
}
