//! The built binary as a browser starts it, against a link served by the test at a door of its own, and its
//! registration in a folder of the test's own.
#![allow(clippy::std_instead_of_core, clippy::std_instead_of_alloc)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use cabuya::auth::{Identity, Method};
use cabuya::peers::{MemoryPeers, PeerRecord, PeerStore};
use guacara_api::{ItemInfo, Looked, Outcome, Read as Answered};
use guacara_browser::message::LOGINS;
use guacara_browser::{EXTENSION, Host, Service, Standing, Vaults, door};

struct Empty;

impl Vaults for Empty {
    fn standing(&self) -> Standing {
        Standing { open: 1, locked: 0 }
    }

    fn items(&self) -> Vec<(String, ItemInfo)> {
        vec![]
    }

    fn look(&self, _: &str, _: &str) -> Looked {
        Looked::not(Outcome::Missing, "empty")
    }

    fn read(&self, _: &str, _: &str, _: Vec<String>) -> Answered {
        Answered::not(Outcome::Missing, "empty")
    }
}

fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        std::fs::remove_dir_all(&folder).unwrap();
    }
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn start(door: &str, arguments: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_guacara"))
        .args(arguments)
        .env(door::VARIABLE, door)
        .env("GUACARA_CONFIG", "there-is-no-such-file.toml")
        .env_remove("GUACARA_LOG")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn say(child: &mut Child, text: &str) -> String {
    let stdin = child.stdin.as_mut().unwrap();
    stdin
        .write_all(&u32::try_from(text.len()).unwrap().to_ne_bytes())
        .unwrap();
    stdin.write_all(text.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let stdout = child.stdout.as_mut().unwrap();
    let mut length = [0; 4];
    stdout.read_exact(&mut length).unwrap();
    let mut answer = vec![0; u32::from_ne_bytes(length) as usize];
    stdout.read_exact(&mut answer).unwrap();
    String::from_utf8(answer).unwrap()
}

/// Closes the program's input, as a browser does, and gives what it wrote to standard error.
fn end(mut child: Child) -> String {
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{:?}", output.status);
    assert!(output.stdout.is_empty(), "only frames on standard output");
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn a_browser_starts_it_and_reaches_the_app() {
    let own = if cfg!(windows) {
        format!("pipe:guacara-native-test-{}", std::process::id())
    } else {
        format!("unix:{}", folder("native-s").join("s").display())
    };
    let key = [5; 32];
    let open = |app: &str| {
        format!(
            r#"{{"id":7,"open":{{"key":"{}","app":"{app}"}}}}"#,
            STANDARD.encode(key)
        )
    };
    let origin = format!("chrome-extension://{EXTENSION}/");
    let app = Identity::generate(Method::Noise).unwrap();
    let id = app.peer_id().to_string();

    let mut child = start(&own, &[&origin, "--parent-window=0"]);
    let answer = say(&mut child, &open(&id));
    assert!(answer.contains(r#""outcome":"not_running""#), "{answer}");
    assert_eq!(end(child), "");

    let peers = MemoryPeers::default();
    let browser = Identity::from_secret(Method::Noise, &key).unwrap();
    let record = PeerRecord::new(&browser.peer_id().to_string()).granting(LOGINS);
    peers.put(&record).unwrap();
    let service = Service::new("A test's app", Arc::new(Empty), Arc::new(peers), app);
    let _host = Host::start(service, &door::doors(Some(&own)).unwrap()).unwrap();
    for arguments in [&[origin.as_str()][..], &["native-host"]] {
        let mut child = start(&own, arguments);
        let answer = say(&mut child, &open(&id));
        assert!(answer.contains(r#""id":7"#), "{answer}");
        assert!(answer.contains(r#""outcome":"done""#), "{answer}");
        let answer = say(&mut child, r#"{"id":8,"ask":{"op":"status"}}"#);
        assert!(answer.contains(r#""outcome":"done""#), "{answer}");
        assert_eq!(end(child), "");
    }
}

#[test]
fn it_registers_itself_in_a_profile_and_takes_that_back() {
    let profile = folder("native-profile");
    let run = |arguments: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_guacara"))
            .arg("native")
            .args(arguments)
            .arg("--profile")
            .arg(&profile)
            .output()
            .unwrap();
        (
            output.status.code().unwrap(),
            String::from_utf8(output.stdout).unwrap(),
        )
    };
    let (status, text) = run(&["status"]);
    assert_eq!(
        (status, text.as_str()),
        (4, "not registered with any browser\n")
    );
    let (status, text) = run(&["install"]);
    assert_eq!(status, 0, "{text}");
    let manifest = profile.join("NativeMessagingHosts/dev.boriken.guacara.json");
    let written = std::fs::read_to_string(&manifest).unwrap();
    assert!(written.contains(EXTENSION));
    let (status, text) = run(&["status", "--format", "json"]);
    assert!(status == 0 && text.contains(r#""works": true"#), "{text}");
    assert_eq!(run(&["install", "--extension", "*"]).0, 2);
    assert_eq!(run(&["uninstall"]).0, 0);
    assert!(!manifest.exists());
}
