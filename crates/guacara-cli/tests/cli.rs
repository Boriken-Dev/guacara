//! The built binary, run with real arguments against a configuration that names memory instances.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

use guacara_api::guatiao::Alloc;
use guatiao_serde::Presentation;

const MARKER: &str = "MARKER-SECRET-123";

fn config() -> PathBuf {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(write_config).clone()
}

fn write_config() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("guacara-cli");
    std::fs::create_dir_all(&dir).expect("a directory");
    let path = dir.join("guacara.toml");
    let text = format!(
        r#"
[instances.vault]
provider = "guacara_secrets_memory"
[instances.vault.settings]
[[instances.vault.settings.items]]
id = "github"
title = "GitHub"
hosts = ["github.com"]
places = ["Work/Code"]
lendable = true
[[instances.vault.settings.items.fields]]
name = "password"
value = "{MARKER}"
[[instances.vault.settings.items.fields]]
name = "username"
value = "octo"
public = true

[[instances.vault.settings.items]]
id = "pin"
[[instances.vault.settings.items.fields]]
name = "password"
value = "ab"

[instances.locked]
provider = "guacara_secrets_memory"
[instances.locked.settings]
password = "open sesame"
[[instances.locked.settings.items]]
id = "x"
[[instances.locked.settings.items.fields]]
name = "password"
value = "inside"

[instances.chained]
provider = "guacara_secrets_memory"
unlock_with = "secret:vault/github#password"
[instances.chained.settings]
password = "{MARKER}"
[[instances.chained.settings.items]]
id = "y"
[[instances.chained.settings.items.fields]]
name = "password"
value = "deep"
"#
    );
    std::fs::write(&path, text).expect("written");
    path
}

fn run(args: &[&str], stdin: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_guacara"));
    command
        .arg("--config")
        .arg(config())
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
    assert!(!err.contains(MARKER), "the secret reached stderr: {err}");
    output
}

fn status(output: &Output) -> i32 {
    output.status.code().expect("an exit status")
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn check(args: &[&str], stdin: Option<&str>, expected: i32) -> Output {
    let output = run(args, stdin);
    assert_eq!(status(&output), expected, "{args:?}: {}", err(&output));
    output
}

#[test]
fn providers_and_instances_list_without_a_value() {
    let providers = check(&["providers"], None, 0);
    assert!(out(&providers).contains("guacara_secrets_memory"));
    let instances = check(&["instances"], None, 0);
    let text = out(&instances);
    assert!(text.contains("vault") && text.contains("locked") && text.contains("chained"));
    assert!(!text.contains(MARKER) && !text.contains("open sesame"));
    let json = check(&["--format", "json", "instances"], None, 0);
    assert!(!out(&json).contains(MARKER) && !out(&json).contains("open sesame"));
    guatiao_serde::text::json::from_str(&out(&json), Alloc::rust(), Presentation::new())
        .expect("one JSON document");
}

#[test]
fn state_says_locked_with_its_own_status() {
    check(&["state", "vault"], None, 0);
    let locked = check(&["state", "locked"], None, 3);
    assert!(out(&locked).contains("locked"));
    check(&["state"], None, 3);
    check(&["state", "nope"], None, 2);
}

#[test]
fn list_and_look_never_hold_a_value() {
    let listed = check(&["list", "vault"], None, 0);
    assert!(out(&listed).contains("github") && !out(&listed).contains(MARKER));
    let json = check(&["--format", "json", "list", "vault"], None, 0);
    assert!(out(&json).contains("\"id\": \"github\"") && !out(&json).contains(MARKER));
    guatiao_serde::text::json::from_str(&out(&json), Alloc::rust(), Presentation::new())
        .expect("JSON");
    assert!(out(&check(&["list", "vault", "--host", "github.com"], None, 0)).contains("github"));
    assert!(!out(&check(&["list", "vault", "--host", "other.org"], None, 0)).contains("github"));
    assert!(!out(&check(&["list", "vault", "--query", "zzz"], None, 0)).contains("github"));
    check(&["list", "locked"], None, 3);
    assert!(out(&check(&["look", "secret:vault/github"], None, 0)).contains("GitHub"));
    check(&["look", "secret:vault/none"], None, 4);
}

#[test]
fn places_draw_a_tree_and_a_listing_keeps_to_a_place() {
    let tree = out(&check(&["places", "vault", "--deep"], None, 0));
    assert_eq!(
        tree, "Work  [folder]  0 items\n  Code  [folder]  1 item\n",
        "{tree}"
    );
    let json = out(&check(
        &["--format", "json", "places", "vault", "--under", "Work"],
        None,
        0,
    ));
    assert!(
        json.contains("\"place\": \"Work/Code\"") && json.contains("\"Code\""),
        "{json}"
    );
    guatiao_serde::text::json::from_str(&json, Alloc::rust(), Presentation::new()).expect("JSON");
    let direct = out(&check(&["list", "vault", "--under", "Work"], None, 0));
    assert!(!direct.contains("github"), "{direct}");
    let deep = out(&check(
        &["list", "vault", "--under", "Work", "--deep"],
        None,
        0,
    ));
    assert!(deep.contains("github") && !deep.contains("pin"), "{deep}");
    let top = out(&check(&["list", "vault", "--under", "/"], None, 0));
    assert!(top.contains("pin") && !top.contains("github"), "{top}");
    let looked = out(&check(&["look", "secret:vault/github"], None, 0));
    assert!(looked.contains("place: Work/Code"), "{looked}");
    check(&["list", "vault", "--deep"], None, 2);
    check(&["places", "locked"], None, 3);
}

#[test]
fn get_prints_a_value_only_with_show_and_alone() {
    let plain = check(&["get", "secret:vault/github#password"], None, 0);
    let text = out(&plain);
    assert!(text.contains("password") && !text.contains(MARKER));
    let json = check(&["--format", "json", "get", "secret:vault/github"], None, 0);
    assert!(!out(&json).contains(MARKER));

    let shown = check(&["get", "--show", "secret:vault/github#password"], None, 0);
    assert_eq!(out(&shown), format!("{MARKER}\n"));
    assert!(err(&shown).is_empty());
    let main = check(&["get", "--show", "secret:vault/github"], None, 0);
    assert_eq!(out(&main), format!("{MARKER}\n"));
    let json = check(
        &["--format", "json", "get", "--show", "secret:vault/github"],
        None,
        0,
    );
    assert!(out(&json).contains(MARKER));

    check(&["get", "secret:vault/none"], None, 4);
    check(&["get", "secret:vault/github#nofield"], None, 4);
    let locked = check(&["get", "secret:locked/x"], None, 3);
    assert!(err(&locked).contains("locked") && err(&locked).contains("person"));
    check(&["get", "secret:nope/x"], None, 2);
    check(&["get", "not-a-reference"], None, 2);
}

#[test]
fn one_instance_unlocks_another_through_the_command_line() {
    let shown = check(&["get", "--show", "secret:chained/y"], None, 0);
    assert_eq!(out(&shown), "deep\n");
}

#[test]
fn set_takes_its_value_from_standard_input_never_an_argument() {
    check(
        &["set", "secret:vault/new#password"],
        Some("typed-value\n"),
        0,
    );
    check(
        &["set", "--create-only", "secret:vault/github"],
        Some("x\n"),
        1,
    );
    check(
        &["set", "secret:vault/new#password", "typed-value"],
        None,
        2,
    );
    check(&["set", "secret:nope/new"], Some("v"), 2);
    check(&["set", "secret:locked/new"], Some("v"), 3);
}

#[test]
fn remove_needs_yes_and_can_be_dry() {
    check(&["remove", "secret:vault/github"], None, 2);
    let dry = check(&["remove", "--dry-run", "secret:vault/github"], None, 0);
    assert!(out(&dry).contains("would remove"));
    check(&["remove", "--yes", "secret:vault/github"], None, 0);
    check(&["remove", "--yes", "secret:vault/none"], None, 4);
    check(&["remove", "--dry-run", "secret:vault/none"], None, 4);
}

#[test]
fn act_checks_an_item_out_and_says_the_status_without_a_lease() {
    let acted = check(&["act", "secret:vault/github", "check_out"], None, 0);
    assert!(out(&acted).contains("checked_out"));
    let json = check(
        &[
            "--format",
            "json",
            "act",
            "secret:vault/github",
            "check_out",
        ],
        None,
        0,
    );
    assert!(!out(&json).contains("lease"));
    check(&["act", "secret:vault/none", "check_out"], None, 4);
    check(
        &[
            "act",
            "secret:vault/github",
            "check_out",
            "--input",
            "novalue",
        ],
        None,
        2,
    );
    check(&["act", "vault", "anything"], None, 1);
}

#[test]
fn unlock_takes_its_secret_from_standard_input_and_a_wrong_one_is_refused() {
    check(&["unlock", "locked"], Some("open sesame\n"), 0);
    let wrong = check(&["unlock", "locked"], Some("wrong\n"), 6);
    assert!(err(&wrong).contains("refused"));
    check(&["unlock", "locked", "open sesame"], None, 2);
    check(&["lock", "locked"], None, 0);
    check(&["lock", "vault"], None, 1);
}

#[test]
fn a_wrong_invocation_is_status_two_and_help_is_zero() {
    check(&[], None, 2);
    check(&["frobnicate"], None, 2);
    check(&["get"], None, 2);
    let help = Command::new(env!("CARGO_BIN_EXE_guacara"))
        .arg("--help")
        .output()
        .expect("runs");
    assert_eq!(help.status.code(), Some(0));
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(
        text.contains("GUACARA_CONFIG") && text.contains("GUACARA_LOG") && text.contains("130")
    );
}

#[test]
fn a_missing_or_misspelled_configuration_is_a_failure_that_quotes_nothing() {
    let missing = Command::new(env!("CARGO_BIN_EXE_guacara"))
        .args(["--config", "/no/such/guacara.toml", "providers"])
        .output()
        .expect("runs");
    assert_eq!(missing.status.code(), Some(1));
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("guacara-cli");
    let bad = dir.join("bad.toml");
    std::fs::write(
        &bad,
        format!("[instances.x]\nprovider = \"p\"\nsecretz = \"{MARKER}\"\n"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_guacara"))
        .arg("--config")
        .arg(&bad)
        .arg("providers")
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&output.stderr).contains(MARKER));
    assert!(String::from_utf8_lossy(&output.stderr).contains("secretz"));
}

#[test]
fn the_environment_names_the_configuration() {
    let output = Command::new(env!("CARGO_BIN_EXE_guacara"))
        .arg("providers")
        .env("GUACARA_CONFIG", config())
        .env_remove("GUACARA_LOG")
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn no_prompt_with_nothing_on_standard_input_is_a_wrong_invocation_or_a_locked_answer() {
    // Standard input is empty and not a terminal: an empty secret is read, and the wrong one is refused.
    check(&["--no-prompt", "unlock", "locked"], None, 6);
    check(&["--no-prompt", "get", "secret:locked/x"], None, 3);
}

#[test]
fn unlocking_an_instance_that_is_already_unlocked_asks_nothing_and_is_done() {
    // A secret on standard input that would be refused is never read.
    let done = check(&["unlock", "vault"], Some("wrong\n"), 0);
    assert!(out(&done).contains("already unlocked"));
}

/// A shell command for the platform the tests run on: `sh -c` where there is one, else `cmd /c`.
fn shell(unix: &str, windows: &str) -> Vec<String> {
    if cfg!(windows) {
        vec!["cmd".to_owned(), "/c".to_owned(), windows.to_owned()]
    } else {
        vec!["sh".to_owned(), "-c".to_owned(), unix.to_owned()]
    }
}

/// `guacara run <options> -- <program>`.
fn run_program(options: &[&str], program: &[String], stdin: Option<&str>) -> Output {
    let mut args: Vec<&str> = vec!["run"];
    args.extend_from_slice(options);
    args.push("--");
    args.extend(program.iter().map(String::as_str));
    run(&args, stdin)
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("guacara-run");
    std::fs::create_dir_all(&dir).expect("a directory");
    dir.join(name)
}

#[test]
fn run_gives_a_child_the_value_and_masks_it_in_the_output() {
    let show = shell("printf '%s' \"$V\"", "echo %V%");
    let masked = run_program(&["--env", "V=secret:vault/github#password"], &show, None);
    assert_eq!(status(&masked), 0, "{}", err(&masked));
    assert!(out(&masked).contains("****") && !out(&masked).contains(MARKER));
    let plain = run_program(
        &["--no-mask", "--env", "V=secret:vault/github#password"],
        &show,
        None,
    );
    assert!(out(&plain).contains(MARKER));
    // The item's main field, and standard error too.
    let to_error = shell("printf '%s' \"$V\" >&2", "echo %V% 1>&2");
    let masked = run_program(&["--env", "V=secret:vault/github"], &to_error, None);
    assert!(err(&masked).contains("****") && !err(&masked).contains(MARKER));
    assert!(out(&masked).is_empty());
}

#[test]
fn run_writes_a_value_to_the_childs_standard_input_and_closes_it() {
    let cat = if cfg!(windows) {
        vec!["sort".to_owned()]
    } else {
        vec!["cat".to_owned()]
    };
    let masked = run_program(&["--stdin", "secret:vault/github#password"], &cat, None);
    assert_eq!(status(&masked), 0, "{}", err(&masked));
    assert!(out(&masked).contains("****") && !out(&masked).contains(MARKER));
    let plain = run_program(
        &["--no-mask", "--stdin", "secret:vault/github#password"],
        &cat,
        Some("not forwarded\n"),
    );
    assert!(out(&plain).contains(MARKER) && !out(&plain).contains("not forwarded"));
    // Without a value for it, the command's own input is the child's.
    let forwarded = run_program(&[], &cat, Some("passed on\n"));
    assert!(out(&forwarded).contains("passed on"));
}

#[test]
fn run_hands_a_value_in_a_private_file_that_is_gone_afterwards() {
    let script = shell(
        "echo \"$F\"; cat \"$F\"; echo; [ \"$(find \"$F\" -perm 600 -print)\" = \"$F\" ] && echo mode-600",
        "echo %F% & type %F%",
    );
    let output = run_program(
        &["--no-mask", "--file", "F=secret:vault/github#password"],
        &script,
        None,
    );
    assert_eq!(status(&output), 0, "{}", err(&output));
    let text = out(&output);
    assert!(text.contains(MARKER), "the file held the value: {text}");
    if cfg!(unix) {
        assert!(text.contains("mode-600"), "{text}");
    }
    let path = text.lines().next().expect("the path").trim().to_owned();
    assert!(!path.is_empty() && !std::path::Path::new(&path).exists());
    assert!(
        !std::path::Path::new(&path)
            .parent()
            .is_some_and(std::path::Path::exists),
        "the private directory is gone too"
    );
}

#[test]
fn run_with_a_reference_that_is_not_done_never_starts_the_program() {
    let marker = scratch("never-started");
    let _ = std::fs::remove_file(&marker);
    let path = marker.to_string_lossy().into_owned();
    let touch = shell(&format!("echo x > '{path}'"), &format!("echo x > {path}"));
    for (reference, expected) in [
        ("V=secret:vault/none#password", 4),
        ("V=secret:vault/github#nofield", 4),
        ("V=secret:locked/x#password", 3),
        ("V=secret:nope/x", 2),
    ] {
        let output = run_program(&["--env", reference], &touch, None);
        assert_eq!(status(&output), expected, "{reference}: {}", err(&output));
        assert!(err(&output).contains("not started"), "{}", err(&output));
        assert!(!marker.exists(), "the program ran for {reference}");
    }
    // One that is not there among others that are.
    let output = run_program(
        &[
            "--env",
            "A=secret:vault/github#password",
            "--file",
            "B=secret:vault/none",
        ],
        &touch,
        None,
    );
    assert_eq!(status(&output), 4);
    assert!(!marker.exists());
    // The same variable twice is a wrong invocation.
    let output = run_program(
        &[
            "--env",
            "A=secret:vault/github#password",
            "--env",
            "A=secret:vault/github#username",
        ],
        &touch,
        None,
    );
    assert_eq!(status(&output), 2);
    assert!(!marker.exists());
}

#[test]
fn run_passes_the_childs_exit_status_through() {
    let exit = shell("exit 7", "exit 7");
    let output = run_program(&["--env", "V=secret:vault/github#password"], &exit, None);
    assert_eq!(status(&output), 7);
    let missing = run_program(&[], &["no-such-program-guacara".to_owned()], None);
    assert_eq!(status(&missing), 127);
    assert!(err(&missing).contains("could not be started"));
}

#[test]
fn run_ends_a_program_that_passes_its_time_limit() {
    let sleep = if cfg!(windows) {
        vec![
            "ping".to_owned(),
            "-n".to_owned(),
            "30".to_owned(),
            "127.0.0.1".to_owned(),
        ]
    } else {
        vec!["sleep".to_owned(), "30".to_owned()]
    };
    let started = std::time::Instant::now();
    let output = run_program(&["--timeout", "1"], &sleep, None);
    assert_eq!(status(&output), 124, "{}", err(&output));
    assert!(started.elapsed().as_secs() < 20);
}

#[test]
fn run_says_once_that_a_short_value_is_not_masked() {
    let show = shell("printf '%s' \"$V\"", "echo %V%");
    let output = run_program(&["--env", "V=secret:vault/pin"], &show, None);
    assert_eq!(status(&output), 0, "{}", err(&output));
    assert_eq!(err(&output).matches("shorter than 4 bytes").count(), 1);
    assert!(out(&output).contains("ab"));
}

#[test]
fn run_takes_no_secret_as_an_argument_and_needs_a_program() {
    check(&["run", "--env", "V=secret:vault/github"], None, 2);
    check(&["run", "--env", "not-a-pair", "--", "x"], None, 2);
    check(&["run", "--mask", "--no-mask", "--", "x"], None, 2);
}

/// Like `run`, with one more variable in the command's own environment.
fn run_with_env(args: &[&str], name: &str, value: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_guacara"));
    command
        .arg("--config")
        .arg(config())
        .args(args)
        .env_remove("GUACARA_LOG")
        .env_remove("GUACARA_CONFIG")
        .env(name, value)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.output().expect("the binary runs")
}

#[test]
fn set_keeps_fields_from_the_environment_a_file_and_the_random_source() {
    const FROM_ENV: &str = "ENV-VALUE-98765";
    const FROM_FILE: &str = "FILE-VALUE-54321";
    let file = scratch("value.txt");
    std::fs::write(&file, format!("{FROM_FILE}\n")).unwrap();
    let path = file.to_string_lossy().into_owned();

    let output = run_with_env(
        &[
            "set",
            "secret:vault/made",
            "--from-env",
            "token=GUACARA_TEST_VALUE",
            "--from-file",
            &format!("key={path}"),
            "--generate",
            "generated=20",
            "--public",
            "user=octo",
            "--title",
            "Made",
            "--kind",
            "login",
            "--host",
            "example.org",
        ],
        "GUACARA_TEST_VALUE",
        FROM_ENV,
    );
    assert_eq!(status(&output), 0, "{}", err(&output));
    let (shown, errors) = (out(&output), err(&output));
    for value in [FROM_ENV, FROM_FILE] {
        assert!(!shown.contains(value) && !errors.contains(value));
    }
    assert!(shown.contains("done") && shown.contains("item: made"));

    // A value that is generated is printed only when asked, alone on a line.
    let hidden = check(&["set", "secret:vault/made2", "--generate", "pw"], None, 0);
    assert!(out(&hidden).starts_with("done"));
    let alone = check(
        &[
            "set",
            "secret:vault/made3",
            "--generate",
            "pw=30",
            "--charset",
            "digits",
            "--show",
        ],
        None,
        0,
    );
    let line = out(&alone);
    assert_eq!(line.trim_end().len(), 30, "{line}");
    assert!(line.trim_end().chars().all(|c| c.is_ascii_digit()));
    let json = check(
        &[
            "--format",
            "json",
            "set",
            "secret:vault/made4",
            "--generate",
            "pw=12",
            "--show",
        ],
        None,
        0,
    );
    assert!(out(&json).contains("\"generated\"") && out(&json).contains("\"pw\""));
    let json = check(
        &[
            "--format",
            "json",
            "set",
            "secret:vault/made4",
            "--generate",
            "pw=12",
        ],
        None,
        0,
    );
    assert!(!out(&json).contains("\"pw\""));
}

#[test]
fn set_meets_its_conditions_and_refuses_what_it_cannot_read() {
    // The item is there: create-only and a stale revision are conflicts.
    check(
        &[
            "set",
            "--create-only",
            "secret:vault/github",
            "--generate",
            "pw",
        ],
        None,
        1,
    );
    check(
        &[
            "set",
            "--expect",
            "stale",
            "secret:vault/github",
            "--generate",
            "pw",
        ],
        None,
        1,
    );
    // Changing the item's own words and taking a field away needs no value.
    check(
        &[
            "set",
            "secret:vault/github",
            "--title",
            "Octo",
            "--host",
            "a.org",
            "--host",
            "b.org",
        ],
        None,
        0,
    );
    check(
        &["set", "secret:vault/github", "--drop", "username"],
        None,
        0,
    );
    // A variable or a file that is not there, a name twice, an empty name, and a value that cannot be made.
    let missing = check(
        &[
            "set",
            "secret:vault/x",
            "--from-env",
            "a=GUACARA_NOT_SET_ANYWHERE",
        ],
        None,
        2,
    );
    assert!(err(&missing).contains("GUACARA_NOT_SET_ANYWHERE"));
    check(
        &["set", "secret:vault/x", "--from-file", "a=/no/such/file"],
        None,
        2,
    );
    check(
        &[
            "set",
            "secret:vault/x",
            "--generate",
            "a",
            "--public",
            "a=b",
        ],
        None,
        2,
    );
    check(&["set", "secret:vault/x", "--generate", "a=0"], None, 2);
    check(
        &["set", "secret:vault/x", "--generate", "a", "--charset", "q"],
        None,
        2,
    );
    check(&["set", "secret:vault/x", "--generate", "=3"], None, 2);
    check(&["set", "secret:locked/x", "--generate", "a"], None, 3);
    // A value on standard input goes to the field `--field` names.
    check(
        &[
            "set",
            "secret:vault/viastdin",
            "--field",
            "token",
            "--public",
            "user=u",
        ],
        Some("typed\n"),
        0,
    );
}

#[test]
fn copy_reads_one_and_writes_the_other_and_prints_no_value() {
    let copied = check(
        &["copy", "secret:vault/github#password", "secret:vault/dup"],
        None,
        0,
    );
    assert!(!out(&copied).contains(MARKER) && out(&copied).contains("item: dup"));
    let json = check(
        &[
            "--format",
            "json",
            "copy",
            "secret:vault/github",
            "secret:vault/dup#token",
        ],
        None,
        0,
    );
    assert!(!out(&json).contains(MARKER));
    check(
        &[
            "copy",
            "--create-only",
            "secret:vault/github",
            "secret:vault/pin",
        ],
        None,
        1,
    );
    let missing = check(&["copy", "secret:vault/none", "secret:vault/dup"], None, 4);
    assert!(err(&missing).contains("nothing was copied"));
    check(&["copy", "secret:locked/x", "secret:vault/dup"], None, 3);
    check(&["copy", "secret:vault/github", "secret:locked/y"], None, 3);
    check(&["copy", "secret:vault/github", "secret:nope/y"], None, 2);
}

#[test]
fn list_and_look_in_json_hold_no_secret_field_value_and_mark_public_ones() {
    for args in [
        vec!["--format", "json", "list", "vault"],
        vec!["--format", "json", "look", "secret:vault/github"],
    ] {
        let output = check(&args, None, 0);
        let text = out(&output);
        assert!(!text.contains(MARKER), "{args:?}: {text}");
        // The one value given is the public user name, which tells two logins of a site apart.
        assert!(text.contains("\"public\": true") && text.contains("\"username\""));
        assert!(text.contains("\"username\": \"octo\""), "{args:?}: {text}");
        let document =
            guatiao_serde::text::json::from_str(&text, Alloc::rust(), Presentation::new())
                .expect("one JSON document");
        let _ = document;
    }
}
