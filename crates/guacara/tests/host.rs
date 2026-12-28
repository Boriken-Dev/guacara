//! The default host runs programs with the person's environment, a time limit and an output limit.
// The models are `#[non_exhaustive]`: assigning their fields is how a test builds one.
#![allow(clippy::field_reassign_with_default)]

use guacara::ProcessHost;
use guacara_api::{Answer, EnvVar, Host, Ran, Run};

fn shell(script: &str) -> Run {
    if cfg!(windows) {
        Run::new("cmd", vec!["/C".into(), script.into()])
    } else {
        Run::new("sh", vec!["-c".into(), script.into()])
    }
}

fn ran(run: Run) -> Ran {
    Ran::from_answer(&ProcessHost.run(run).expect("it ran")).expect("a Ran")
}

fn var(name: &str) -> String {
    if cfg!(windows) {
        format!("%{name}%")
    } else {
        format!("${name}")
    }
}

#[test]
fn a_program_runs_with_the_environment_it_is_given() {
    let mut run = shell(&format!("echo {}", var("GUACARA_HOST_TEST")));
    run.env = vec![EnvVar::new("GUACARA_HOST_TEST", "given-value")];
    let ran = ran(run);
    assert_eq!(ran.status, Some(0));
    assert_eq!(ran.output.expose().trim(), "given-value");
}

#[test]
fn a_variable_can_be_taken_away() {
    // PATH is the person's own; removing it hides it from the program.
    let mut run = shell(&format!("echo [{}]", var("GUACARA_REMOVED")));
    run.env = vec![EnvVar::new("GUACARA_REMOVED", "x")];
    run.remove_env = vec!["GUACARA_REMOVED".into()];
    let output = ran(run).output;
    assert!(!output.expose().contains('x'), "{}", output.expose());

    let mut run = shell(&format!("echo {}", var("PATH")));
    run.program = if cfg!(windows) {
        std::env::var("ComSpec").expect("the shell's path")
    } else {
        "/bin/sh".to_owned()
    };
    run.remove_env = vec![if cfg!(windows) { "path" } else { "PATH" }.into()];
    let own = std::env::var("PATH").expect("this process has one");
    assert!(!ran(run).output.expose().contains(&own), "it is inherited");
}

#[test]
fn input_reaches_the_program_and_its_exit_status_is_kept() {
    let mut run = if cfg!(windows) {
        Run::new("cmd", vec!["/C".into(), "findstr .* & exit 3".into()])
    } else {
        Run::new("sh", vec!["-c".into(), "cat; exit 3".into()])
    };
    run.input = Some("piped-in".to_owned().into());
    let ran = ran(run);
    assert_eq!(ran.status, Some(3));
    assert!(ran.output.expose().contains("piped-in"));
}

#[test]
fn the_time_limit_ends_the_program() {
    let mut run = if cfg!(windows) {
        Run::new("ping", vec!["-n".into(), "30".into(), "127.0.0.1".into()])
    } else {
        Run::new("sleep", vec!["30".into()])
    };
    run.timeout_ms = Some(200);
    let started = std::time::Instant::now();
    let ran = ran(run);
    assert_eq!(ran.status, None);
    assert!(started.elapsed().as_secs() < 10);
}

#[test]
fn output_past_the_limit_is_a_fault_that_quotes_nothing() {
    let mut run = shell("echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    run.output_limit = Some(8);
    let error = ProcessHost.run(run).expect_err("over the limit");
    assert!(!error.message().contains("aaaa"));
}

#[test]
fn a_program_that_cannot_start_is_a_fault() {
    let run = Run::new("guacara-no-such-program", vec![]);
    assert!(ProcessHost.run(run).is_err());
}

/// A program that starts a long-lived child, writes the child's pid to `pid_file`, then prints `echo` and stays.
fn parent_of_a_sleeper(pid_file: &std::path::Path, echo: &str) -> Run {
    parent(pid_file, echo, true)
}

fn parent(pid_file: &std::path::Path, echo: &str, stays: bool) -> Run {
    let pid_file = pid_file.display();
    if cfg!(windows) {
        let script = format!(
            "$p = Start-Process ping -ArgumentList '-n','60','127.0.0.1' -PassThru -WindowStyle Hidden; \
             Set-Content -Path '{pid_file}' -Value $p.Id; Write-Output '{echo}'{}",
            if stays { "; Start-Sleep 60" } else { "" }
        );
        Run::new(
            "powershell",
            vec!["-NoProfile".into(), "-Command".into(), script],
        )
    } else {
        let script = format!(
            "sleep 60 & echo $! > '{pid_file}'; echo '{echo}'{}",
            if stays { "; wait" } else { "" }
        );
        Run::new("sh", vec!["-c".into(), script])
    }
}

fn alive(pid: u32) -> bool {
    use std::process::Command;
    if cfg!(windows) {
        let out = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
            .expect("tasklist runs");
        String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
    } else {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .expect("kill runs")
            .success()
    }
}

fn pid_in(file: &std::path::Path) -> u32 {
    std::fs::read_to_string(file)
        .expect("the program wrote its child's pid")
        .trim_matches(|c: char| !c.is_ascii_digit())
        .parse()
        .expect("a pid")
}

fn gone_within_seconds(pid: u32) -> bool {
    for _ in 0..50 {
        if !alive(pid) {
            return true;
        }
        std::thread::sleep(core::time::Duration::from_millis(100));
    }
    false
}

fn temp_pid_file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("guacara-host-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temp dir");
    dir.join("pid")
}

#[test]
fn the_time_limit_ends_what_the_program_started() {
    let file = temp_pid_file("timeout");
    // On a busy machine the shell alone may take longer than a short limit: then a longer one is tried.
    for limit in [6_000, 20_000, 60_000] {
        let mut run = parent_of_a_sleeper(&file, "started");
        run.timeout_ms = Some(limit);
        assert_eq!(ran(run).status, None);
        if file.exists() {
            break;
        }
    }
    let pid = pid_in(&file);
    let ended = gone_within_seconds(pid);
    let _ = std::fs::remove_dir_all(file.parent().expect("a dir"));
    assert!(ended, "the grandchild {pid} outlived the time limit");
}

#[test]
fn a_program_that_ended_is_not_waited_for_by_what_it_left() {
    let file = temp_pid_file("left");
    let started = std::time::Instant::now();
    let ran = ran(parent(&file, "started", false));
    assert_eq!(ran.status, Some(0));
    assert_eq!(ran.output.expose().trim(), "started");
    assert!(started.elapsed().as_secs() < 30);
    let pid = pid_in(&file);
    let ended = gone_within_seconds(pid);
    let _ = std::fs::remove_dir_all(file.parent().expect("a dir"));
    assert!(ended, "the process {pid} it left is still there");
}

#[test]
fn error_output_past_the_limit_is_a_fault_too() {
    let mut run = shell("echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa 1>&2");
    run.output_limit = Some(8);
    let error = ProcessHost.run(run).expect_err("over the limit");
    assert!(!error.message().contains("aaaa"));
}

#[test]
fn output_past_the_limit_ends_what_the_program_started() {
    let file = temp_pid_file("output");
    let mut run = parent_of_a_sleeper(
        &file,
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    );
    run.output_limit = Some(8);
    run.timeout_ms = Some(30_000);
    assert!(ProcessHost.run(run).is_err());
    let pid = pid_in(&file);
    let ended = gone_within_seconds(pid);
    let _ = std::fs::remove_dir_all(file.parent().expect("a dir"));
    assert!(ended, "the grandchild {pid} outlived the output limit");
}
