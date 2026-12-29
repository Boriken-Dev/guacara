//! The vaults over HTTP: only for a key the settings know, within what it was granted, and for the pages and names they list.
#![allow(clippy::field_reassign_with_default)]

extern crate alloc;

mod common;

use alloc::sync::Arc;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Instant;

use common::{instance, registry};
use guacara::serve::{Keeper, Question, Questions, Shares, Verdict, Wants};
use guacara::{Access, Guacara, ProgramSettings, Rule, RunPolicy, ServeSettings, Settings, rest};
use guacara_api::guatiao::ToValue;
use guacara_secrets_memory::{MemorySettings, SeedField, SeedItem};

const SECRET: &str = "marker-7e19";

struct Host {
    guacara: Guacara,
    settings: Mutex<Settings>,
    questions: Questions,
}

impl Keeper for Host {
    fn now(&self) -> (Guacara, Settings) {
        (self.guacara.clone(), self.settings.lock().unwrap().clone())
    }

    fn change(&self, _: &mut dyn FnMut(&mut Settings) -> Result<(), String>) -> Result<(), String> {
        panic!("a request over HTTP changes no settings")
    }

    fn ask(&self, question: Question, stands: &dyn Fn() -> bool) -> Verdict {
        self.questions.ask(question, stands)
    }
}

struct Web {
    host: Arc<Host>,
    at: SocketAddr,
    key: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Web {
    /// Shares the vault `home` with one key that has `access`, asked about at each use when `confirm` says so.
    fn new(access: Access, confirm: bool) -> Self {
        Self::with(access, confirm, |_| {})
    }

    fn with(access: Access, confirm: bool, reach: impl FnOnce(&mut ServeSettings)) -> Self {
        let mut held = MemorySettings::default();
        held.items = ["mail", "bank"]
            .map(|id| SeedItem {
                id: id.to_owned(),
                title: Some(format!("title of {id}")),
                kind: "login".to_owned(),
                fields: vec![SeedField {
                    name: "password".to_owned(),
                    value: format!("{SECRET}-{id}").into(),
                    ..SeedField::default()
                }],
                ..SeedItem::default()
            })
            .into();
        let (key, id) = rest::new_key().expect("a key");
        let mut settings = Settings::default();
        reach(&mut settings.serve);
        settings.instances.insert(
            "home".to_owned(),
            instance("guacara_secrets_memory", held.to_value().expect("a value")),
        );
        let mut program = ProgramSettings::default();
        (program.id, program.by_key) = (id.to_string(), true);
        (program.access, program.confirm) = (access, confirm);
        settings.programs.insert("script".to_owned(), program);
        let guacara = Guacara::builder()
            .registry(registry())
            .settings(settings.clone())
            .build()
            .expect("the library");
        let host = Arc::new(Host {
            guacara,
            settings: Mutex::new(settings),
            questions: Questions::default(),
        });
        let listener = TcpListener::bind("127.0.0.1:0").expect("it listens");
        let at = listener.local_addr().expect("an address");
        let shares = Shares::new("tests", Arc::clone(&host) as Arc<dyn Keeper>);
        let stop = Arc::<AtomicBool>::default();
        let raised = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            shares.serve_http(listener, &raised).expect("it serves");
        });
        Self {
            host,
            at,
            key: key.into_inner(),
            stop,
            thread: Some(thread),
        }
    }

    fn program(&self, change: impl FnOnce(&mut ProgramSettings)) {
        let mut settings = self.host.settings.lock().unwrap();
        change(settings.programs.get_mut("script").expect("it is there"));
    }

    /// Asks for `line` with the key.
    fn ask(&self, line: &str, body: &str) -> (u16, String) {
        let key = format!(
            "Host: {}\r\nAuthorization: Bearer {}\r\n",
            self.at, self.key
        );
        send(self.at, line, &key, body)
    }

    fn question(&self) -> Question {
        let started = Instant::now();
        loop {
            if let Some(shown) = self.host.questions.shown() {
                return shown.question;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "nobody asked");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// One request and the whole of its answer: the status, and the headers and the body as text.
fn send(at: SocketAddr, line: &str, headers: &str, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(at).expect("it answers");
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .expect("a limit");
    let length = body.len();
    let request = format!(
        "{line} HTTP/1.1\r\n{headers}Connection: close\r\nContent-Length: {length}\r\n\r\n{body}"
    );
    stream.write_all(request.as_bytes()).expect("it is sent");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("an answer");
    let status = answer.split(' ').nth(1).and_then(|code| code.parse().ok());
    (status.expect("a status"), answer)
}

#[test]
fn a_key_lists_looks_and_reads_within_its_grant_and_the_rules() {
    let web = Web::new(Access::Read, false);
    let (status, listed) = web.ask("GET /v1/items?query=mail", "");
    assert_eq!(status, 200, "{listed}");
    assert!(listed.contains("home/mail") && !listed.contains("home/bank"));
    assert!(!listed.contains(SECRET));
    assert!(listed.to_lowercase().contains("cache-control: no-store"));
    let (status, looked) = web.ask("GET /v1/items/home%2Fmail", "");
    assert!(status == 200 && looked.contains("title of mail") && !looked.contains(SECRET));
    let (status, read) = web.ask("GET /v1/items/home%2Fmail/fields?name=password", "");
    assert!(
        status == 200 && read.contains(&format!("{SECRET}-mail")),
        "{read}"
    );
    let (status, vaults) = web.ask("GET /v1/vaults", "");
    assert!(status == 200 && vaults.contains("home"), "{vaults}");

    // It may read and no more.
    let change = r#"{"title":"other"}"#;
    assert_eq!(web.ask("PATCH /v1/items/home%2Fmail", change).0, 403);
    assert_eq!(web.ask("DELETE /v1/items/home%2Fmail", "").0, 403);
    let mut rule = Rule::default();
    rule.on = "home/bank".to_owned();
    rule.deny = vec!["full".to_owned()];
    web.program(|program| program.rules = vec![rule]);
    let (status, bank) = web.ask("GET /v1/items/home%2Fbank/fields", "");
    assert!(status == 403 && !bank.contains(SECRET));
}

#[test]
fn a_key_that_may_change_adds_changes_and_removes() {
    let web = Web::new(Access::Full, false);
    let item = r#"{"item":"home/new","title":"New","kind":"login","fields":[{"name":"password","value":"first"}],"create_only":true}"#;
    let (status, written) = web.ask("POST /v1/items", item);
    assert_eq!(status, 200, "{written}");
    assert_eq!(web.ask("POST /v1/items", item).0, 409);
    let changed = r#"{"fields":[{"name":"password","value":"second"}]}"#;
    assert_eq!(web.ask("PATCH /v1/items/home%2Fnew", changed).0, 200);
    let read = web.ask("GET /v1/items/home%2Fnew/fields", "").1;
    assert!(read.contains("second") && !read.contains("first"));
    let other = r#"{"item":"home/mail","title":"x"}"#;
    assert_eq!(web.ask("PATCH /v1/items/home%2Fnew", other).0, 400);
    assert_eq!(web.ask("DELETE /v1/items/home%2Fnew", "").0, 200);
    assert_eq!(web.ask("GET /v1/items/home%2Fnew/fields", "").0, 404);
    for body in ["", "[]", "{\"nothing\"", "{\"fields\":7}"] {
        assert_eq!(web.ask("POST /v1/items", body).0, 400, "{body}");
    }
    assert_eq!(web.ask("GET /v1/items?surprise=1", "").0, 400);
    assert_eq!(web.ask("GET /v1/nothing", "").0, 404);
    assert_eq!(web.ask("PUT /v1/items", "").0, 405);
}

#[test]
fn nothing_is_answered_without_a_known_key_to_a_page_or_under_another_name() {
    let web = Web::new(Access::Read, false);
    let line = "GET /v1/items/home%2Fmail/fields";
    let (host, key) = (format!("Host: {}\r\n", web.at), &web.key);
    let bearer = |key: &str| format!("Authorization: Bearer {key}\r\n");
    let refuses = |headers: String, status: u16| {
        let (got, answer) = send(web.at, line, &headers, "");
        assert_eq!(got, status, "{answer}");
        assert!(!answer.contains(SECRET) && !answer.contains(key));
    };
    let stranger = rest::new_key().expect("a key").0.into_inner();
    refuses(host.clone(), 401);
    refuses(host.clone() + &bearer(&stranger), 401);
    refuses(host.clone() + &bearer(key) + &bearer(key), 401);
    refuses(
        host.clone() + &bearer(key) + "Origin: http://127.0.0.1\r\n",
        403,
    );
    refuses(
        host.clone() + &bearer(key) + "Sec-Fetch-Site: none\r\n",
        403,
    );
    refuses("Host: example.org\r\n".to_owned() + &bearer(key), 403);
    refuses(bearer(key), 403);
    // An id on the link, or a key that was taken out, is not a key here.
    web.program(|program| program.by_key = false);
    refuses(host.clone() + &bearer(key), 401);
    web.host.settings.lock().unwrap().programs.clear();
    refuses(host + &bearer(key), 401);
    assert!(web.host.questions.shown().is_none(), "nobody is asked");
}

#[test]
fn a_person_is_asked_at_each_use_when_the_key_says_so() {
    let web = Web::new(Access::Read, true);
    let line = "GET /v1/items/home%2Fmail/fields";
    for (yes, status) in [(true, 200), (false, 403)] {
        let (got, answer) = std::thread::scope(|scope| {
            let asked = scope.spawn(|| web.ask(line, ""));
            let question = web.question();
            assert_eq!(question.wants, Wants::Read);
            assert_eq!(question.program.as_deref(), Some("script"));
            assert_eq!(question.title.as_deref(), Some("title of mail"));
            web.host.questions.answer(question.id, yes);
            asked.join().expect("it ends")
        });
        assert_eq!(got, status, "{answer}");
        assert_eq!(answer.contains(SECRET), yes);
    }
}

#[test]
fn a_key_runs_programs_only_when_its_settings_and_the_agents_say_so() {
    let web = Web::new(Access::Read, false);
    let (program, args) = if cfg!(windows) {
        ("cmd", r#"["/c","echo got %GIVEN%"]"#)
    } else {
        ("sh", r#"["-c","echo got $GIVEN"]"#)
    };
    let run = |item: &str| {
        let body = format!(
            r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{{"name":"use_secret","arguments":{{"program":"{program}","args":{args},"env":{{"GIVEN":"secret:home/{item}#password"}}}}}}}}"#
        );
        web.ask("POST /mcp", &body).1
    };
    let list = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;
    let agents = |policy| web.host.settings.lock().unwrap().agents.run = policy;

    agents(RunPolicy::Any);
    assert!(!web.ask("POST /mcp", list).1.contains("use_secret"));
    assert!(!run("mail").contains("got"));
    web.program(|program| program.runs_programs = true);
    assert!(web.ask("POST /mcp", list).1.contains("use_secret"));
    let ran = run("mail");
    assert!(ran.contains("got ****") && !ran.contains(SECRET), "{ran}");

    let mut rule = Rule::default();
    rule.on = "home/bank".to_owned();
    rule.deny = vec!["full".to_owned()];
    web.program(|program| program.rules = vec![rule]);
    let kept = run("bank");
    assert!(kept.contains("refused") && !kept.contains("got"), "{kept}");
    agents(RunPolicy::Never);
    let never = run("mail");
    assert!(
        never.contains("agents.run") && !never.contains("got"),
        "{never}"
    );
}

#[test]
fn an_agent_has_the_tools_and_no_more_than_its_key_may_do() {
    let web = Web::new(Access::Read, false);
    let call = |name: &str, arguments: &str| {
        let body = format!(
            r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{{"name":"{name}","arguments":{arguments}}}}}"#
        );
        let (status, answer) = web.ask("POST /mcp", &body);
        assert_eq!(status, 200, "{answer}");
        answer
    };
    let (status, begun) = web.ask(
        "POST /mcp",
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
    );
    assert!(status == 200 && begun.contains(r#""protocolVersion":"2025-06-18""#));
    let told = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert_eq!(web.ask("POST /mcp", told).0, 202);
    let listed = web
        .ask(
            "POST /mcp",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        )
        .1;
    assert!(listed.contains("read_secret") && !listed.contains("use_secret"));

    let items = call("list_items", r#"{"query":"mail"}"#);
    assert!(items.contains("home/mail") && !items.contains(SECRET));
    let read = call("read_secret", r#"{"item":"home/mail"}"#);
    assert!(read.contains(&format!("{SECRET}-mail")), "{read}");
    let new = r#"{"item":"home/new","fields":[{"name":"password","generate":{"length":20}}]}"#;
    let refused = call("add_item", new);
    assert!(refused.contains(r#""isError":true"#) && refused.contains("refused"));
    web.program(|program| program.access = Access::Modify);
    let added = call("add_item", new);
    assert!(added.contains(r#""isError":false"#), "{added}");
    let two = r#"{"item":"home/new","fields":[{"name":"password","value":"a","public":"b"}]}"#;
    assert!(call("update_item", two).contains("exactly one of"));
    assert!(call("remove_item", r#"{"item":"home/new"}"#).contains(r#""isError":true"#));

    assert_eq!(web.ask("GET /mcp", "").0, 405);
    let host = format!("Host: {}\r\n", web.at);
    assert_eq!(send(web.at, "POST /mcp", &host, told).0, 401);
    let old = format!(
        "{host}Authorization: Bearer {}\r\nMCP-Protocol-Version: 1999-01-01\r\n",
        web.key
    );
    assert_eq!(send(web.at, "POST /mcp", &old, told).0, 400);
}

#[test]
fn a_web_page_and_another_name_are_answered_once_the_settings_name_them() {
    let page = "https://tools.example.org";
    let web = Web::with(Access::Read, false, |serve| {
        serve.http_hosts = vec!["desk.example.org".to_owned()];
        serve.http_origins = vec![page.to_owned()];
    });
    let line = "/v1/items/home%2Fmail/fields";
    let from = |origin: &str| format!("Host: desk.example.org\r\nOrigin: {origin}\r\n");
    let first = from(page) + "Access-Control-Request-Method: GET\r\n";
    let (status, answer) = send(web.at, &format!("OPTIONS {line}"), &first, "");
    let answer = answer.to_lowercase();
    assert!(status == 204 && answer.contains(&format!("access-control-allow-origin: {page}")));
    assert!(answer.contains("access-control-allow-headers: authorization"));
    let key = format!("Authorization: Bearer {}\r\n", web.key);
    let read = |origin| send(web.at, &format!("GET {line}"), &(from(origin) + &key), "");
    let (status, answer) = read(page);
    assert!(status == 200 && answer.contains(SECRET), "{answer}");
    // Being named is no key, and another page is still a stranger.
    assert_eq!(send(web.at, &format!("GET {line}"), &from(page), "").0, 401);
    let (status, answer) = read("https://example.org");
    assert!(
        status == 403
            && !answer
                .to_lowercase()
                .contains("access-control-allow-origin")
    );
}
