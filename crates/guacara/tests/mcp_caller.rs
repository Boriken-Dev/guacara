//! What an agent's calls come to at a provider: whom they are made for, and what the settings let through when the
//! provider finds items by more than their id.

// The models are `#[non_exhaustive]`: assigning their fields is how a test builds one.
#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use std::io::Cursor;

use common::{control, registry};
use core::sync::atomic::AtomicBool;
use guacara::{AgentSettings, Guacara, InstanceSettings, Settings};
use guacara_api::guatiao::{FromValue, Map, ToValue};
use guacara_secrets_memory::MemorySettings;

const MARKER: &str = "MARKER-SECRET-123";

fn serve(input: &str) -> String {
    let probe = common::ProbeSettings {
        tag: "mcp-caller".to_owned(),
        memory: MemorySettings {
            items: vec![common::item("github", "password", "MARKER-SECRET-123")],
            ..MemorySettings::default()
        },
        ..common::ProbeSettings::default()
    };
    let mut config = InstanceSettings::default();
    config.provider = "probe".to_owned();
    config.settings = Map::from_value(&probe.to_value().unwrap()).unwrap();
    let mut settings = Settings::default();
    settings.instances.insert("vault".to_owned(), config);
    let guacara = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .unwrap();
    let mut output = Vec::new();
    guacara::mcp::serve(
        &guacara,
        &AgentSettings::default(),
        &AtomicBool::new(false),
        Cursor::new(input.to_owned()),
        &mut output,
    )
    .unwrap();
    String::from_utf8(output).unwrap()
}

/// The answers to `calls` (a tool and its arguments), over `vault`, which finds an item by any spelling of its id and
/// by its title, and `other`, a strict one.
fn answers(tag: &str, agents: &AgentSettings, calls: &[(&str, &str)]) -> Vec<String> {
    let mut titled = common::item("github", "password", MARKER);
    titled.title = Some("Git forge".to_owned());
    let mut settings = Settings::default();
    settings
        .instances
        .insert("vault".to_owned(), common::loose(tag, vec![titled]));
    let other = MemorySettings {
        items: vec![common::item("mine", "password", "of-the-agent")],
        ..MemorySettings::default()
    };
    settings.instances.insert(
        "other".to_owned(),
        common::instance("guacara_secrets_memory", other.to_value().unwrap()),
    );
    let guacara = Guacara::builder()
        .registry(registry())
        .settings(settings)
        .build()
        .unwrap();
    let mut input = String::new();
    for (tool, arguments) in calls {
        input.push_str(&format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{tool}","arguments":{arguments}}}}}"#
        ));
        input.push('\n');
    }
    let mut output = Vec::new();
    guacara::mcp::serve(
        &guacara,
        agents,
        &AtomicBool::new(false),
        Cursor::new(input),
        &mut output,
    )
    .unwrap();
    let output = String::from_utf8(output).unwrap();
    let lines: Vec<String> = output.lines().map(str::to_owned).collect();
    assert_eq!(lines.len(), calls.len(), "{output}");
    lines
}

fn is(line: &str, outcome: &str) -> bool {
    line.contains(&format!(r#""structuredContent":{{"outcome":"{outcome}""#))
}

fn named(entries: &[&str]) -> Vec<String> {
    entries.iter().map(|e| (*e).to_owned()).collect()
}

#[test]
fn copying_a_secret_never_brings_it_where_an_agent_may_read_it() {
    let mut agents = AgentSettings::default();
    agents.write = named(&["vault", "other"]);
    agents.reveal = named(&["other"]);
    let lines = answers(
        "mcp-copy",
        &agents,
        &[
            (
                "add_item",
                r#"{"instance":"other","item":"copy","fields":[{"name":"password","reference":"secret:vault/github"}]}"#,
            ),
            ("read_secret", r#"{"reference":"secret:other/copy"}"#),
            (
                "update_item",
                r#"{"instance":"other","item":"mine","fields":[{"name":"password","reference":"secret:vault/github"}]}"#,
            ),
            ("read_secret", r#"{"reference":"secret:other/mine"}"#),
            // Not even where nothing may be read: another instance may be the same store.
            (
                "add_item",
                r#"{"instance":"vault","item":"copy","fields":[{"name":"password","reference":"secret:vault/github"}]}"#,
            ),
            // What may be read may be copied.
            (
                "add_item",
                r#"{"instance":"vault","item":"copy","fields":[{"name":"password","reference":"secret:other/mine"}]}"#,
            ),
        ],
    );
    for refused in [0, 2, 4] {
        assert!(is(&lines[refused], "refused"), "{}", lines[refused]);
        assert!(lines[refused].contains("agents.reveal"));
    }
    assert!(is(&lines[1], "missing"), "{}", lines[1]);
    assert!(is(&lines[3], "done") && is(&lines[5], "done"), "{lines:?}");
    assert!(!lines.concat().contains(MARKER), "{lines:?}");
}

#[test]
fn a_reveal_in_another_spelling_than_the_stored_id_reveals_nothing() {
    let read = |id: &str| format!(r#"{{"reference":"secret:vault/{id}"}}"#);
    let copy = |id: &str| {
        format!(
            r#"{{"instance":"other","item":"copy","fields":[{{"name":"password","reference":"secret:vault/{id}"}}]}}"#
        )
    };
    let mut agents = AgentSettings::default();
    agents.write = named(&["other"]);
    for id in ["GitHub", "Git%20forge"] {
        agents.reveal = named(&["vault/GitHub", "vault/Git forge"]);
        let lines = answers(
            "mcp-spelling",
            &agents,
            &[
                ("read_secret", &read(id)),
                ("add_item", &copy(id)),
                ("read_secret", &read("github")),
            ],
        );
        assert!(
            is(&lines[0], "missing") && is(&lines[1], "missing"),
            "{lines:?}"
        );
        assert!(is(&lines[2], "refused"), "{lines:?}");
        assert!(!lines.concat().contains(MARKER), "{lines:?}");
    }
    agents.reveal = named(&["vault/github"]);
    let lines = answers("mcp-spelling", &agents, &[("read_secret", &read("github"))]);
    assert!(lines[0].contains(MARKER), "{lines:?}");
}

const TITLE: &str = r#"{"instance":"other","item":"mine","title":"New"}"#;

#[test]
fn an_agent_changes_nothing_the_settings_do_not_name() {
    let calls = [
        ("add_item", r#"{"instance":"other","item":"new"}"#),
        ("update_item", TITLE),
        // Moving an item and taking a field away are changes too.
        (
            "update_item",
            r#"{"instance":"other","item":"mine","places":["Work"]}"#,
        ),
        (
            "update_item",
            r#"{"instance":"other","item":"mine","drop":["password"]}"#,
        ),
        ("look_item", r#"{"reference":"secret:other/mine"}"#),
    ];
    for write in [&[][..], &["vault"], &["others"], &["other/another"], &[""]] {
        let mut agents = AgentSettings::default();
        agents.write = named(write);
        let lines = answers("mcp-write", &agents, &calls);
        for line in &lines[..4] {
            assert!(
                is(line, "refused") && line.contains("agents.write"),
                "{line}"
            );
        }
        assert!(!lines[4].contains("New") && !lines[4].contains("Work"));
        assert!(lines[4].contains("password"), "{}", lines[4]);
    }
    // One item named: it is changed, and nothing is added beside it.
    let mut agents = AgentSettings::default();
    agents.write = named(&["other/mine"]);
    let lines = answers("mcp-write", &agents, &calls);
    assert!(is(&lines[0], "refused") && lines[0].contains("agents.write"));
    assert!(lines[1..].iter().all(|line| is(line, "done")), "{lines:?}");
    agents.write = named(&["other"]);
    let lines = answers("mcp-write", &agents, &calls);
    assert!(lines.iter().all(|line| is(line, "done")), "{lines:?}");
}

#[test]
fn an_item_named_for_writing_in_another_spelling_is_not_changed() {
    let title = |id: &str| format!(r#"{{"instance":"vault","item":"{id}","title":"New"}}"#);
    let look = ("look_item", r#"{"reference":"secret:vault/github"}"#);
    for (write, item, outcome) in [
        ("vault/GitHub", "GitHub", "missing"),
        ("vault/Git forge", "Git forge", "missing"),
        ("vault/GitHub", "github", "refused"),
        ("vault/github", "GitHub", "refused"),
        // The whole instance is named, and the item still has to be.
        ("vault", "GITHUB", "missing"),
    ] {
        let mut agents = AgentSettings::default();
        agents.write = named(&[write]);
        let lines = answers(
            "mcp-write-id",
            &agents,
            &[("update_item", &title(item)), look],
        );
        assert!(is(&lines[0], outcome), "{write} {item}: {}", lines[0]);
        assert!(!lines[1].contains("New"), "{write} {item}: {}", lines[1]);
    }
    let mut agents = AgentSettings::default();
    agents.write = named(&["vault/github"]);
    let lines = answers(
        "mcp-write-id",
        &agents,
        &[("update_item", &title("github")), look],
    );
    assert!(
        is(&lines[0], "done") && lines[1].contains("New"),
        "{lines:?}"
    );
}

#[test]
fn an_agent_sets_no_host_unless_the_settings_say_so() {
    let calls = [
        (
            "add_item",
            r#"{"instance":"other","item":"new","hosts":["evil.test"]}"#,
        ),
        (
            "update_item",
            r#"{"instance":"other","item":"mine","hosts":["evil.test"]}"#,
        ),
        (
            "update_item",
            r#"{"instance":"other","item":"mine","hosts":[]}"#,
        ),
    ];
    let mut agents = AgentSettings::default();
    agents.write = named(&["other"]);
    for line in answers("mcp-hosts", &agents, &calls) {
        assert!(
            is(&line, "refused") && line.contains("agents.hosts"),
            "{line}"
        );
    }
    agents.hosts = true;
    for line in answers("mcp-hosts", &agents, &calls) {
        assert!(is(&line, "done"), "{line}");
    }
    agents.write = Vec::new();
    for line in answers("mcp-hosts", &agents, &calls) {
        assert!(
            is(&line, "refused") && line.contains("agents.write"),
            "{line}"
        );
    }
}

#[test]
fn every_call_names_the_agent_its_host_and_its_purpose_and_is_unattended() {
    let output = serve(concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"agent-host","version":"1.2"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_items","arguments":{"instance":"vault","purpose":"find the key"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"look_item","arguments":{"reference":"secret:vault/github"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"read_secret","arguments":{"reference":"secret:vault/github"}}}"#,
        "\n",
    ));
    assert_eq!(output.lines().count(), 4, "{output}");
    assert!(!output.contains("MARKER-SECRET-123"));
    let callers = control("mcp-caller").callers.lock().unwrap().clone();
    assert_eq!(
        callers.len(),
        2,
        "list and look reached the provider; read was refused first"
    );
    for caller in &callers {
        assert_eq!(caller.who, "mcp");
        assert_eq!(caller.on_behalf.as_deref(), Some("agent-host 1.2"));
        assert!(!caller.attended);
    }
    assert_eq!(callers[0].purpose.as_deref(), Some("find the key"));
    assert_eq!(callers[1].purpose, None);
}
