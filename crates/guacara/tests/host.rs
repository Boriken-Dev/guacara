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
