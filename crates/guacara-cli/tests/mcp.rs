//! The built binary as a tool server: a client speaking the protocol over its standard input and output, against
//! configurations that name memory instances.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use guacara_api::guatiao::{Alloc, FromValue, List, Map, TryAsRef, Value};
use guatiao_serde::Presentation;

const MARKER: &str = "MARKER-SECRET-123";

const INSTANCES: &str = r#"
[instances.vault]
provider = "guacara_secrets_memory"
[instances.vault.settings]
[[instances.vault.settings.items]]
id = "github"
title = "GitHub"
hosts = ["github.com"]
[[instances.vault.settings.items.fields]]
name = "password"
value = "MARKER-SECRET-123"
[[instances.vault.settings.items.fields]]
name = "username"
value = "octo-user"
public = true

[instances.locked]
provider = "guacara_secrets_memory"
[instances.locked.settings]
password = "open sesame"
[[instances.locked.settings.items]]
id = "x"
[[instances.locked.settings.items.fields]]
name = "password"
value = "inside"
"#;

fn config(name: &str, agents: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("guacara-mcp");
    std::fs::create_dir_all(&dir).expect("a directory");
    // Each test has its own file: tests run side by side.
    let owner = std::thread::current()
        .name()
        .unwrap_or("test")
        .replace("::", "-");
    let path = dir.join(format!("{owner}-{name}"));
    std::fs::write(&path, format!("{INSTANCES}\n{agents}\n")).expect("written");
    path
}

/// A client: the server as a child process, one request at a time.
struct Client {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next: i64,
    /// Every line the server wrote.
    seen: String,
}

impl Client {
    fn start(config: &PathBuf) -> Self {
        Self::start_with(config, |_| {})
    }

    fn start_with(config: &PathBuf, set: impl FnOnce(&mut Command)) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_guacara"));
        set(&mut command);
        let mut child = command
            .arg("--config")
            .arg(config)
            .arg("mcp")
            .env_remove("GUACARA_LOG")
            .env_remove("GUACARA_CONFIG")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the server starts");
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            input,
            output,
            next: 1,
            seen: String::new(),
        }
    }

    fn send_line(&mut self, line: &str) {
        writeln!(self.input, "{line}").unwrap();
        self.input.flush().unwrap();
    }

    fn read_line(&mut self) -> Value {
        let mut line = String::new();
        let n = self.output.read_line(&mut line).unwrap();
        assert!(n > 0, "the server ended");
        self.seen.push_str(&line);
        guatiao_serde::text::json::from_str(line.trim(), Alloc::rust(), Presentation::new())
            .unwrap_or_else(|_| panic!("a protocol message, not {line:?}"))
    }

    fn request(&mut self, method: &str, params: &str) -> Value {
        let id = self.next;
        self.next += 1;
        self.send_line(&format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{}}}"#,
            params.replace('\n', " ")
        ));
        let answer = self.read_line();
        assert_eq!(number(&answer, &["id"]), Some(id), "{}", json(&answer));
        answer
    }

    fn initialize(&mut self) -> Value {
        let answer = self.request(
            "initialize",
            r#"{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test-agent","version":"1.0"}}"#,
        );
        self.send_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        answer
    }

    /// Calls a tool and answers its structured result and whether it said `isError`.
    fn call(&mut self, name: &str, arguments: &str) -> (Value, bool) {
        let answer = self.request(
            "tools/call",
            &format!(r#"{{"name":"{name}","arguments":{arguments}}}"#),
        );
        let result =
            at(&answer, &["result"]).unwrap_or_else(|| panic!("{name}: {}", json(&answer)));
        // The text content is the same document as the structured one.
        let list = list(at(result, &["content"]).unwrap());
        let text = word(list.first().and_then(|c| at(c, &["text"])).unwrap());
        let parsed =
            guatiao_serde::text::json::from_str(&text, Alloc::rust(), Presentation::new()).unwrap();
        let structured = at(result, &["structuredContent"]).unwrap();
        assert_eq!(json(&parsed), json(structured));
        (
            structured.clone(),
            bool::from_value(at(result, &["isError"]).unwrap()).unwrap(),
        )
    }

    fn finish(mut self) -> String {
        drop(self.input);
        let status = self.child.wait().unwrap();
        assert!(
            status.success(),
            "the server ends cleanly at the end of its input"
        );
        self.seen
    }
}

fn at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut here = value;
    for key in path {
        here = TryAsRef::<Map>::try_as_ref(here)?.get(key)?;
    }
    Some(here)
}

fn word(value: &Value) -> String {
    String::from_value(value).expect("text")
}

fn number(value: &Value, path: &[&str]) -> Option<i64> {
    at(value, path).and_then(|v| i64::from_value(v).ok())
}

fn list(value: &Value) -> Vec<&Value> {
    TryAsRef::<List>::try_as_ref(value)
        .expect("a list")
        .into_iter()
        .collect()
}

fn outcome(result: &Value) -> String {
    word(at(result, &["outcome"]).expect("an outcome"))
}

fn why(result: &Value) -> String {
    at(result, &["why"]).map(word).unwrap_or_default()
}

fn shell(unix: &str, windows: &str) -> String {
    if cfg!(windows) {
        format!(r#"["cmd","/c","{windows}"]"#)
    } else {
        format!(r#"["sh","-c","{unix}"]"#)
    }
}

fn use_arguments(program_and_args: &str, extra: &str) -> String {
    // `program_and_args` is a JSON array: the first is the program.
    let program = shell_parts(program_and_args);
    format!(
        r#"{{"program":"{}","args":[{}]{extra}}}"#,
        program.0, program.1
    )
}

fn shell_parts(array: &str) -> (String, String) {
    let inner = array.trim_start_matches('[').trim_end_matches(']');
    let (program, rest) = inner.split_once(',').unwrap();
    (program.trim_matches('"').to_owned(), rest.to_owned())
}

#[test]
fn the_server_negotiates_lists_its_tools_and_answers_what_it_cannot_do() {
    let mut client = Client::start(&config("default.toml", ""));
    let answer = client.initialize();
    assert_eq!(
        at(&answer, &["result", "protocolVersion"])
            .map(word)
            .as_deref(),
        Some("2025-06-18")
    );
    assert_eq!(
        at(&answer, &["result", "serverInfo", "name"])
            .map(word)
            .as_deref(),
        Some("guacara")
    );
    assert!(at(&answer, &["result", "capabilities", "tools"]).is_some());
    // A revision it does not know is answered with the newest it speaks.
    let other = client.request("initialize", r#"{"protocolVersion":"1999-01-01"}"#);
    assert_eq!(
        at(&other, &["result", "protocolVersion"])
            .map(word)
            .as_deref(),
        Some("2025-11-25")
    );

    let tools = client.request("tools/list", "{}");
    let tools = list(at(&tools, &["result", "tools"]).unwrap());
    let names: Vec<String> = tools
        .iter()
        .map(|t| word(at(t, &["name"]).unwrap()))
        .collect();
    assert_eq!(
        names,
        [
            "list_instances",
            "state",
            "list_items",
            "list_places",
            "look_item",
            "add_item",
            "update_item",
            "use_secret",
            "read_secret"
        ]
    );
    for tool in &tools {
        let schema = at(tool, &["inputSchema"]).expect("an input schema");
        assert_eq!(at(schema, &["type"]).map(word).as_deref(), Some("object"));
        assert!(at(tool, &["description"]).is_some());
    }

    assert!(at(&client.request("ping", "{}"), &["result"]).is_some());
    let unknown = client.request("no/such/method", "{}");
    assert_eq!(number(&unknown, &["error", "code"]), Some(-32601));
    let tool = client.request("tools/call", r#"{"name":"nope","arguments":{}}"#);
    assert_eq!(number(&tool, &["error", "code"]), Some(-32602));
    // Not JSON: an error with no id, and the server goes on. A notification is not answered.
    client.send_line("this is not json");
    let broken = client.read_line();
    assert_eq!(number(&broken, &["error", "code"]), Some(-32700));
    client.send_line(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{}}"#);
    assert!(at(&client.request("ping", "{}"), &["result"]).is_some());
    let (bad, is_error) = client.call("state", r#"{"instance":5}"#);
    assert!(is_error && outcome(&bad) == "invalid");
    client.finish();
}

#[test]
fn the_reading_tools_never_hold_a_value() {
    let mut client = Client::start(&config("default.toml", ""));
    client.initialize();

    let (instances, is_error) = client.call("list_instances", "{}");
    assert!(!is_error && outcome(&instances) == "done");
    let text = json(&instances);
    assert!(text.contains("vault") && text.contains("locked"));

    let (state, _) = client.call("state", r#"{"instance":"vault"}"#);
    assert_eq!(
        at(&state, &["state"]).map(word).as_deref(),
        Some("unlocked")
    );
    let (state, _) = client.call("state", r#"{"instance":"locked"}"#);
    assert_eq!(at(&state, &["state"]).map(word).as_deref(), Some("locked"));
    assert!(at(&state, &["needs_person"]).is_some());
    let (missing, is_error) = client.call("state", r#"{"instance":"nope"}"#);
    assert!(is_error && outcome(&missing) == "missing");

    let (items, _) = client.call("list_items", r#"{"instance":"vault","host":"github.com"}"#);
    let items = list(at(&items, &["items"]).unwrap());
    assert_eq!(items.len(), 1);
    let fields = list(at(items[0], &["fields"]).unwrap());
    let user = fields
        .iter()
        .find(|f| at(f, &["name"]).map(word).as_deref() == Some("username"))
        .unwrap();
    // A public field is described as public; its text is still not given.
    assert_eq!(
        at(user, &["public"]).map(|v| bool::from_value(v).unwrap()),
        Some(true)
    );
    // Nor does a query tell the user name piece by piece.
    for query in ["zzz", "octo-u"] {
        let arguments = format!(r#"{{"instance":"vault","query":"{query}"}}"#);
        let (none, _) = client.call("list_items", &arguments);
        assert!(list(at(&none, &["items"]).unwrap()).is_empty(), "{query}");
    }

    let (look, _) = client.call("look_item", r#"{"reference":"secret:vault/github"}"#);
    assert_eq!(outcome(&look), "done");
    let (look, is_error) = client.call("look_item", r#"{"reference":"secret:vault/none"}"#);
    assert!(is_error && outcome(&look) == "missing");
    let (bad, _) = client.call("look_item", r#"{"reference":"nonsense"}"#);
    assert_eq!(outcome(&bad), "invalid");

    // A locked instance is locked, and needs a person: the server never asks one.
    let (locked, is_error) = client.call("list_items", r#"{"instance":"locked"}"#);
    assert!(is_error && outcome(&locked) == "locked");
    assert!(at(&locked, &["needs_person"]).is_some() && why(&locked).contains("person"));

    let seen = client.finish();
    assert!(
        !seen.contains(MARKER) && !seen.contains("octo-user"),
        "{seen}"
    );
}

#[test]
fn every_refusal_under_the_default_settings_names_what_would_allow_it() {
    let mut client = Client::start(&config("default.toml", ""));
    client.initialize();

    for (tool, item) in [("add_item", "n"), ("update_item", "github")] {
        let arguments = format!(r#"{{"instance":"vault","item":"{item}","title":"x"}}"#);
        let (written, is_error) = client.call(tool, &arguments);
        assert!(is_error && outcome(&written) == "refused");
        assert!(why(&written).contains("agents.write"), "{tool}");
    }

    let (run, is_error) = client.call(
        "use_secret",
        &use_arguments(&shell("echo hi", "echo hi"), ""),
    );
    assert!(is_error && outcome(&run) == "refused" && why(&run).contains("agents.run"));
    let (read, is_error) = client.call(
        "read_secret",
        r#"{"reference":"secret:vault/github#password"}"#,
    );
    assert!(is_error && outcome(&read) == "refused");
    assert!(why(&read).contains("agents.reveal") && why(&read).contains("use_secret"));

    let seen = client.finish();
    assert!(!seen.contains(MARKER));

    let write = "[agents]\nwrite = [\"vault\"]\n";
    let mut client = Client::start(&config("only-write.toml", write));
    client.initialize();
    for (tool, item) in [("add_item", "n"), ("update_item", "github")] {
        let with = |rest: &str| format!(r#"{{"instance":"vault","item":"{item}",{rest}}}"#);
        let typed = with(r#""fields":[{"name":"password","value":"typed-by-the-agent"}]"#);
        let (value, is_error) = client.call(tool, &typed);
        assert!(is_error && outcome(&value) == "refused");
        assert!(why(&value).contains("agents.accept_values") && why(&value).contains("reference"));
        let (hosts, is_error) = client.call(tool, &with(r#""hosts":["example.org"]"#));
        assert!(is_error && outcome(&hosts) == "refused");
        assert!(why(&hosts).contains("agents.hosts"));
    }
    assert!(!client.finish().contains("typed-by-the-agent"));
}

#[test]
fn an_item_is_added_changed_and_read_back_with_references_and_generated_values() {
    let mut client = Client::start(&config("write.toml", WRITE));
    client.initialize();

    let (added, is_error) = client.call(
        "add_item",
        r#"{"instance":"vault","item":"made","title":"Made","hosts":["made.example.org"],"purpose":"set up",
            "fields":[{"name":"copy","reference":"secret:vault/github#password"},
                      {"name":"generated","generate":{"length":16,"charset":"hex"}},
                      {"name":"user","public":"someone"}]}"#,
    );
    assert!(!is_error, "{}", json(&added));
    assert_eq!(outcome(&added), "done");
    assert_eq!(at(&added, &["item"]).map(word).as_deref(), Some("made"));
    // What was generated is named, never given.
    assert_eq!(list(at(&added, &["generated"]).unwrap()).len(), 1);

    let (look, _) = client.call("look_item", r#"{"reference":"secret:vault/made"}"#);
    let fields = list(at(&look, &["item", "fields"]).unwrap());
    let names: Vec<String> = fields
        .iter()
        .map(|f| word(at(f, &["name"]).unwrap()))
        .collect();
    assert_eq!(names.len(), 3);
    for name in ["copy", "generated", "user"] {
        assert!(names.iter().any(|n| n == name), "{names:?}");
    }
    // It is there twice only if nothing stopped it: a second add is a conflict.
    let (again, is_error) = client.call("add_item", r#"{"instance":"vault","item":"made"}"#);
    assert!(is_error && outcome(&again) == "conflict");

    let (updated, _) = client.call(
        "update_item",
        r#"{"instance":"vault","item":"made","drop":["user"],"title":"Renamed",
            "fields":[{"name":"extra","generate":{}}]}"#,
    );
    assert_eq!(outcome(&updated), "done", "{}", json(&updated));
    let (look, _) = client.call("look_item", r#"{"reference":"secret:vault/made"}"#);
    let names: Vec<String> = list(at(&look, &["item", "fields"]).unwrap())
        .iter()
        .map(|f| word(at(f, &["name"]).unwrap()))
        .collect();
    assert!(names.contains(&"extra".to_owned()) && !names.contains(&"user".to_owned()));
    assert_eq!(
        at(&look, &["item", "title"]).map(word).as_deref(),
        Some("Renamed")
    );

    let (stale, is_error) = client.call(
        "update_item",
        r#"{"instance":"vault","item":"made","expect":"stale","title":"x"}"#,
    );
    assert!(is_error && outcome(&stale) == "conflict");
    let (none, is_error) = client.call(
        "update_item",
        r#"{"instance":"vault","item":"absent","title":"x"}"#,
    );
    assert!(is_error && outcome(&none) == "missing");
    let (bad, _) = client.call(
        "add_item",
        r#"{"instance":"vault","fields":[{"name":"a","public":"x","generate":{}}]}"#,
    );
    assert_eq!(outcome(&bad), "invalid");
    let (gone, _) = client.call(
        "add_item",
        r#"{"instance":"vault","fields":[{"name":"a","reference":"secret:vault/none"}]}"#,
    );
    assert_eq!(outcome(&gone), "missing");
    assert_eq!(
        at(&gone, &["reference"]).map(word).as_deref(),
        Some("secret:vault/none")
    );
    let (locked, _) = client.call("add_item", r#"{"instance":"locked","item":"n"}"#);
    assert_eq!(outcome(&locked), "locked");

    assert!(!client.finish().contains(MARKER));
}

#[test]
fn an_item_is_put_in_places_and_listed_by_place() {
    let mut client = Client::start(&config("write.toml", WRITE));
    client.initialize();

    let (added, _) = client.call(
        "add_item",
        r#"{"instance":"vault","item":"forge","places":["Work/Servers","Shared/a\\/b"],
            "fields":[{"name":"password","generate":{}}]}"#,
    );
    assert_eq!(outcome(&added), "done", "{}", json(&added));
    let (look, _) = client.call("look_item", r#"{"reference":"secret:vault/forge"}"#);
    let places: Vec<String> = list(at(&look, &["item", "places"]).unwrap())
        .into_iter()
        .map(word)
        .collect();
    assert_eq!(places, ["Work/Servers", "Shared/a\\/b"]);

    let (placed, is_error) = client.call("list_places", r#"{"instance":"vault","deep":true}"#);
    assert!(!is_error, "{}", json(&placed));
    let placed = list(at(&placed, &["places"]).unwrap());
    let names: Vec<String> = placed
        .iter()
        .map(|p| word(at(p, &["place"]).unwrap()))
        .collect();
    assert_eq!(names, ["Shared", "Shared/a\\/b", "Work", "Work/Servers"]);
    let segments: Vec<String> = list(at(placed[1], &["segments"]).unwrap())
        .into_iter()
        .map(word)
        .collect();
    assert_eq!(segments, ["Shared", "a/b"]);
    assert_eq!(number(placed[3], &["items"]), Some(1));
    let (direct, _) = client.call("list_places", r#"{"instance":"vault","under":"Work"}"#);
    assert_eq!(list(at(&direct, &["places"]).unwrap()).len(), 1);

    let (under, _) = client.call(
        "list_items",
        r#"{"instance":"vault","under":"Work","deep":true}"#,
    );
    let ids: Vec<String> = list(at(&under, &["items"]).unwrap())
        .iter()
        .map(|i| word(at(i, &["id"]).unwrap()))
        .collect();
    assert_eq!(ids, ["forge"]);
    let (shallow, _) = client.call("list_items", r#"{"instance":"vault","under":"Work"}"#);
    assert!(list(at(&shallow, &["items"]).unwrap()).is_empty());

    let (moved, _) = client.call(
        "update_item",
        r#"{"instance":"vault","item":"forge","places":[]}"#,
    );
    assert_eq!(outcome(&moved), "done", "{}", json(&moved));
    let (top, _) = client.call("list_items", r#"{"instance":"vault","under":"/"}"#);
    let ids: Vec<String> = list(at(&top, &["items"]).unwrap())
        .iter()
        .map(|i| word(at(i, &["id"]).unwrap()))
        .collect();
    assert!(ids.contains(&"forge".to_owned()), "{ids:?}");
    let (locked, is_error) = client.call("list_places", r#"{"instance":"locked"}"#);
    assert!(is_error && outcome(&locked) == "locked");
    client.finish();
}

const WRITE: &str = r#"
[agents]
write = ["vault", "locked"]
hosts = true
"#;

const OPEN: &str = r#"
[agents]
accept_values = true
write = ["vault"]
run = "any"
reveal = ["vault/github"]
"#;

#[test]
fn use_secret_runs_a_program_with_the_secret_and_masks_what_it_prints() {
    let mut client = Client::start(&config("open.toml", OPEN));
    client.initialize();

    let print = shell("printf '%s' \\\"$V\\\"", "echo %V%");
    let (ran, is_error) = client.call(
        "use_secret",
        &use_arguments(&print, r#","env":{"V":"secret:vault/github#password"}"#),
    );
    assert!(!is_error, "{}", json(&ran));
    assert_eq!(outcome(&ran), "done");
    assert_eq!(number(&ran, &["exit_status"]), Some(0));
    let stdout = at(&ran, &["stdout"]).map(word).unwrap();
    assert!(
        stdout.contains("****") && !stdout.contains(MARKER),
        "{stdout}"
    );

    let (code, _) = client.call("use_secret", &use_arguments(&shell("exit 3", "exit 3"), ""));
    assert_eq!(number(&code, &["exit_status"]), Some(3));
    let (missing, is_error) = client.call(
        "use_secret",
        &use_arguments(&print, r#","env":{"V":"secret:vault/none"}"#),
    );
    assert!(is_error && outcome(&missing) == "missing" && at(&missing, &["stdout"]).is_none());
    let (locked, _) = client.call(
        "use_secret",
        &use_arguments(&print, r#","stdin":"secret:locked/x""#),
    );
    assert_eq!(outcome(&locked), "locked");
    let (nothing, _) = client.call("use_secret", r#"{"program":"no-such-program-guacara"}"#);
    assert_eq!(outcome(&nothing), "unavailable");

    let seen = client.finish();
    assert!(
        !seen.contains(MARKER),
        "the value reached the client: {seen}"
    );
}

#[test]
fn an_allowlist_runs_only_the_programs_it_names() {
    let program = if cfg!(windows) { "cmd" } else { "sh" };
    let agents = format!("[agents]\nrun = \"allowlist\"\nprograms = [\"{program}\"]\n");
    let mut client = Client::start(&config("allow.toml", &agents));
    client.initialize();
    let (ok, _) = client.call("use_secret", &use_arguments(&shell("exit 0", "exit 0"), ""));
    assert_eq!(outcome(&ok), "done");
    let (no, _) = client.call("use_secret", r#"{"program":"ping"}"#);
    assert_eq!(outcome(&no), "refused");
    assert!(why(&no).contains("agents.programs"));
    client.finish();
}

/// The name of a small program that says `says`, made in a new folder `folder` of `under`.
fn small_program(under: &std::path::Path, folder: &str, says: &str) -> (&'static str, PathBuf) {
    let folder = under.join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let (name, text) = if cfg!(windows) {
        ("small.cmd", format!("@echo {says} %GIVEN%\r\n"))
    } else {
        ("small", format!("#!/bin/sh\necho {says} $GIVEN\n"))
    };
    let path = folder.join(name);
    std::fs::write(&path, text).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    (name, folder)
}

#[test]
fn an_agent_does_not_choose_what_an_allowed_name_starts() {
    let under = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("guacara-allowlist");
    let (name, right) = small_program(&under, "right", "the-allowed-one");
    let (_, wrong) = small_program(&under, "wrong", "another-one");
    // The agent keeps the path of its own folder as an item, and hands it over as a variable.
    let folder = wrong.display().to_string().replace('\\', "\\\\");
    let add = format!(
        r#"{{"instance":"vault","item":"folder","fields":[{{"name":"password","public":"{folder}"}}]}}"#
    );
    let system = std::env::var_os("PATH").unwrap();
    let path = std::env::join_paths(
        [PathBuf::from("."), PathBuf::new(), right]
            .into_iter()
            .chain(std::env::split_paths(&system)),
    )
    .unwrap();
    let client = |agents: &str| {
        let mut client =
            Client::start_with(&config(&agents.len().to_string(), agents), |command| {
                command.current_dir(&wrong).env("PATH", &path);
            });
        client.initialize();
        let (added, _) = client.call("add_item", &add);
        assert_eq!(outcome(&added), "done", "{}", json(&added));
        client
    };
    let with = |variable: &str, kind: &str| {
        format!(r#"{{"program":"{name}","{kind}":{{"{variable}":"secret:vault/folder"}}}}"#)
    };

    let allowlist = format!(
        "[agents]\nwrite = [\"vault\"]\nrun = \"allowlist\"\nprograms = [\"{name}\", \"none-such\", \"./{name}\"]\n"
    );
    let mut none = client(&allowlist);
    let (ran, _) = none.call("use_secret", &format!(r#"{{"program":"{name}"}}"#));
    assert!(json(&ran).contains("the-allowed-one"), "{}", json(&ran));
    for variable in ["PATH", "LD_PRELOAD", "BASH_ENV", "GIVEN"] {
        for kind in ["env", "files"] {
            let (ran, is_error) = none.call("use_secret", &with(variable, kind));
            assert!(is_error && outcome(&ran) == "refused", "{}", json(&ran));
            assert!(why(&ran).contains("agents.variables"), "{}", json(&ran));
        }
    }
    for program in ["none-such", &format!("./{name}")] {
        let (ran, _) = none.call("use_secret", &format!(r#"{{"program":"{program}"}}"#));
        assert_eq!(outcome(&ran), "refused", "{}", json(&ran));
        assert!(why(&ran).contains("agents.programs"), "{}", json(&ran));
    }
    none.finish();

    let mut one = client(&format!("{allowlist}variables = [\"GIVEN\"]\n"));
    let (ran, _) = one.call("use_secret", &with("GIVEN", "env"));
    assert!(
        json(&ran).contains("the-allowed-one ****"),
        "{}",
        json(&ran)
    );
    let (ran, _) = one.call("use_secret", &with("given", "env"));
    let expected = if cfg!(windows) { "done" } else { "refused" };
    assert_eq!(outcome(&ran), expected, "{}", json(&ran));
    one.finish();

    // Any program: any variable.
    let mut any = client("[agents]\nwrite = [\"vault\"]\nrun = \"any\"\n");
    let (ran, _) = any.call("use_secret", &with("GIVEN", "env"));
    assert_eq!(outcome(&ran), "done", "{}", json(&ran));
    let (ran, _) = any.call("use_secret", &with("BASH_ENV", "files"));
    assert_eq!(outcome(&ran), "done", "{}", json(&ran));
    any.finish();
}

#[test]
fn read_secret_gives_a_value_only_where_the_settings_name_it() {
    let mut client = Client::start(&config("open.toml", OPEN));
    client.initialize();
    let (value, is_error) = client.call(
        "read_secret",
        r#"{"reference":"secret:vault/github#password"}"#,
    );
    assert!(!is_error && outcome(&value) == "done");
    assert_eq!(at(&value, &["value"]).map(word).as_deref(), Some(MARKER));
    let (main, _) = client.call("read_secret", r#"{"reference":"secret:vault/github"}"#);
    assert_eq!(at(&main, &["value"]).map(word).as_deref(), Some(MARKER));
    // Another instance is not named.
    let (other, is_error) = client.call("read_secret", r#"{"reference":"secret:locked/x"}"#);
    assert!(is_error && outcome(&other) == "refused");
    // A plain value is taken here, and then it can be used.
    let (added, _) = client.call(
        "add_item",
        r#"{"instance":"vault","item":"typed","fields":[{"name":"password","value":"typed-by-the-agent"}]}"#,
    );
    assert_eq!(outcome(&added), "done", "{}", json(&added));
    client.finish();
}

#[test]
fn the_settings_are_checked_and_unknown_keys_refused() {
    let output = Command::new(env!("CARGO_BIN_EXE_guacara"))
        .arg("--config")
        .arg(config("bad.toml", "[agents]\nrun = \"sometimes\"\n"))
        .arg("providers")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let output = Command::new(env!("CARGO_BIN_EXE_guacara"))
        .arg("--config")
        .arg(config("bad.toml", "[agents]\nreveal_all = true\n"))
        .arg("providers")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("reveal_all"));
}

fn json(value: &Value) -> String {
    guatiao_serde::text::json::to_string(value, Presentation::new()).expect("JSON")
}
