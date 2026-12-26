//! The built binary with a `file` instance and with the cache's offline copy: each run is a process of its own, so
//! what one run opens the next finds locked.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const MARKER: &str = "MARKER-FILE-SECRET-456";
const PASSWORD: &str = "file password";
const KEY_TEXT: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";

/// A directory of a test's own under cargo's temporary directory, with a configuration in it.
struct Setup {
    dir: PathBuf,
}

impl Setup {
    /// `cache` is the configuration's `[cache]` table, written after the instances.
    fn new(name: &str, cache: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("guacara-cli-file")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        let text = format!(
            r#"
[instances.vault]
provider = "guacara_secrets_memory"
[instances.vault.settings]
[[instances.vault.settings.items]]
id = "notes"
[[instances.vault.settings.items.fields]]
name = "password"
value = "{PASSWORD}"
[[instances.vault.settings.items]]
id = "cache"
[[instances.vault.settings.items.fields]]
name = "key"
value = "{KEY_TEXT}"
[[instances.vault.settings.items]]
id = "site"
[[instances.vault.settings.items.fields]]
name = "password"
value = "{MARKER}"

[instances.notes]
provider = "file"
[instances.notes.settings]
path = "notes.sealed"
create = true

[instances.chained]
provider = "file"
unlock_with = "secret:vault/notes#password"
[instances.chained.settings]
path = "notes.sealed"

{cache}
"#
        );
        // The provider's path is the process's: the runs start in this directory.
        std::fs::write(dir.join("guacara.toml"), text).expect("written");
        Self { dir }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn run(&self, args: &[&str], stdin: Option<&str>) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_guacara"));
        command
            .current_dir(&self.dir)
            .arg("--config")
            .arg(self.dir.join("guacara.toml"))
            .args(args)
            .env_remove("GUACARA_LOG")
            .env_remove("GUACARA_CONFIG")
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("the binary starts");
        if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
            pipe.write_all(text.as_bytes()).expect("stdin");
        }
        let output = child.wait_with_output().expect("it ends");
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(!err.contains(MARKER), "a secret reached stderr: {err}");
        assert!(!err.contains(PASSWORD), "a password reached stderr: {err}");
        output
    }

    fn check(&self, args: &[&str], stdin: Option<&str>, expected: i32) -> String {
        let output = self.run(args, stdin);
        let status = output.status.code().expect("an exit status");
        assert_eq!(
            status,
            expected,
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }
}

fn holds(path: &Path, text: &str) -> bool {
    let bytes = std::fs::read(path).expect("the file");
    bytes
        .windows(text.len())
        .any(|window| window == text.as_bytes())
}

#[test]
fn a_file_instance_is_set_up_written_and_found_locked_by_the_next_run() {
    let setup = Setup::new("instance", "");
    let state = setup.check(&["state", "notes"], None, 3);
    assert!(state.contains("locked"), "{state}");
    setup.check(
        &["act", "notes", "set_up", "--input", "password=-"],
        Some(&format!("{PASSWORD}\n")),
        0,
    );
    assert!(setup.file("notes.sealed").is_file());
    // A new run: the file is locked, and `chained` opens it with the password the vault holds.
    setup.check(&["set", "secret:chained/github#password"], Some(MARKER), 0);
    assert!(
        !holds(&setup.file("notes.sealed"), MARKER),
        "nothing in the clear"
    );
    let state = setup.check(&["state", "notes"], None, 3);
    assert!(state.contains("locked"), "{state}");
    let wrong = setup.run(&["unlock", "notes"], Some("not the password\n"));
    assert_eq!(wrong.status.code(), Some(6), "a wrong password is refused");
    setup.check(&["unlock", "notes"], Some(&format!("{PASSWORD}\n")), 0);
    let shown = setup.check(
        &["get", "--show", "secret:chained/github#password"],
        None,
        0,
    );
    assert!(shown.contains(MARKER));
    // Setting it up again finds it there.
    setup.check(
        &["act", "notes", "set_up", "--input", "password=-"],
        Some("another\n"),
        1,
    );
}

#[test]
fn set_puts_an_item_in_places_the_next_run_finds_and_takes_it_out_again() {
    let setup = Setup::new("places", "");
    setup.check(
        &["act", "notes", "set_up", "--input", "password=-"],
        Some(&format!("{PASSWORD}\n")),
        0,
    );
    setup.check(
        &[
            "set",
            "secret:chained/forge",
            "--generate",
            "password",
            "--place",
            "Work/Servers",
            "--place",
            "Shared/a\\/b",
        ],
        None,
        0,
    );
    let looked = setup.check(&["look", "secret:chained/forge"], None, 0);
    assert!(
        looked.contains("place: Work/Servers") && looked.contains("place: Shared/a\\/b"),
        "{looked}"
    );
    let tree = setup.check(&["places", "chained", "--deep"], None, 0);
    assert!(
        tree.contains("Shared  [folder]  0 items\n  a/b  [folder]  1 item\n"),
        "{tree}"
    );
    let json = setup.check(
        &["--format", "json", "places", "chained", "--deep"],
        None,
        0,
    );
    assert!(
        json.contains("\"a/b\""),
        "the segment comes back whole: {json}"
    );
    let under = setup.check(&["list", "chained", "--under", "Work/Servers"], None, 0);
    assert!(under.contains("forge"), "{under}");
    setup.check(&["set", "secret:chained/forge", "--no-place"], None, 0);
    let under = setup.check(&["list", "chained", "--under", "Work", "--deep"], None, 0);
    assert!(!under.contains("forge"), "{under}");
    let top = setup.check(&["list", "chained", "--under", "/"], None, 0);
    assert!(top.contains("forge"), "{top}");
    assert!(setup.check(&["places", "chained"], None, 0).is_empty());
    let both = setup.run(
        &[
            "set",
            "secret:chained/forge",
            "--no-place",
            "--place",
            "Work",
        ],
        None,
    );
    assert_eq!(
        both.status.code(),
        Some(2),
        "--place and --no-place together"
    );
}

#[test]
fn the_cache_file_is_unlocked_with_a_password_and_found_locked_by_the_next_run() {
    let setup = Setup::new(
        "cache-password",
        "[cache]\nenabled = true\n[cache.file]\npath = \"cache.sealed\"\n",
    );
    assert_eq!(setup.check(&["cache", "state"], None, 0).trim(), "locked");
    assert!(!setup.file("cache.sealed").exists());
    let open = setup.check(&["cache", "unlock"], Some("cache password\n"), 0);
    assert_eq!(open.trim(), "open");
    assert!(setup.file("cache.sealed").is_file(), "unlocking made it");
    assert_eq!(
        setup.check(&["cache", "state"], None, 0).trim(),
        "locked",
        "a new run"
    );
    let wrong = setup.run(&["cache", "unlock"], Some("wrong\n"));
    assert_eq!(wrong.status.code(), Some(6), "a wrong password is refused");
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("refused"));
    assert_eq!(
        setup
            .check(&["cache", "clear"], Some("cache password\n"), 0)
            .trim(),
        "open"
    );
    assert_eq!(setup.check(&["cache", "lock"], None, 0).trim(), "locked");
    setup.check(&["cache", "unlock", "cache password"], None, 2);
}

#[test]
fn the_cache_file_opens_by_its_key_and_keeps_what_a_run_read() {
    let setup = Setup::new(
        "cache-key",
        "[cache]\nenabled = true\n[cache.file]\npath = \"cache.sealed\"\nkey = \"secret:vault/cache#key\"\n",
    );
    assert_eq!(
        setup.check(&["cache", "unlock", "--key"], None, 0).trim(),
        "open"
    );
    let shown = setup.check(&["get", "--show", "secret:vault/site#password"], None, 0);
    assert!(shown.contains(MARKER));
    let file = setup.file("cache.sealed");
    assert!(file.is_file());
    assert!(!holds(&file, MARKER), "what it keeps is not in the clear");
    assert!(!holds(&file, KEY_TEXT), "nor its key");
}

#[test]
fn a_cache_file_the_settings_do_not_allow_is_refused() {
    let setup = Setup::new(
        "cache-refused",
        "[cache]\nenabled = true\nfile_allowed = false\n[cache.file]\npath = \"cache.sealed\"\n",
    );
    assert_eq!(setup.check(&["cache", "state"], None, 0).trim(), "off");
    let refused = setup.run(&["cache", "unlock"], Some("cache password\n"));
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("file_allowed"));
    assert!(!setup.file("cache.sealed").exists());
}
