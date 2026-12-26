//! What a provider is told about an agent: every call the server makes carries a caller named `mcp`.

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
