//! The page around the engine: its network, its files, its person, and the four functions its worker calls.
//!
//! `exchange`, `carry`, `file` and `person` answer with a promise in the page. The worker hands them over as
//! `WebAssembly.Suspending` and calls `run` through `WebAssembly.promising`, so that here they are calls that wait. One call runs at a time: a second one
//! would share this one's stack.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use std::sync::{Mutex, MutexGuard, PoisonError};

use guacara_api::error::{bad_value, internal, timed_out, too_large, unreachable, unsupported};
use guacara_api::{Answer as _, Carried, Carry, Fetch, Fetched, Filed, Filing, Header, Host, Run};
use guacara_browser::{Outcome, Person, Refusal, Subject, Verdict};
use guatiao::library::ProviderError;
use guatiao::{FromValue, Schema, Secret, ToValue, Value};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;
use wasm_bindgen::prelude::wasm_bindgen;
use zeroize::{Zeroize as _, Zeroizing};

use crate::engine::Engine;

#[wasm_bindgen]
extern "C" {
    /// Makes the HTTP exchange `head` describes with `body`, and answers how many bytes `taken` gives for it.
    #[wasm_bindgen(js_namespace = guacaraPage)]
    fn exchange(head: &[u8], body: Option<Vec<u8>>) -> u32;
    /// Takes `message` to the machine `head` names, and answers how many bytes `taken` gives for it.
    #[wasm_bindgen(js_namespace = guacaraPage)]
    fn carry(head: &[u8], message: Vec<u8>) -> u32;
    /// Reads the file `name`, or puts `content` in its place, where nothing in it removes the file, and answers how many bytes `taken` gives for it.
    #[wasm_bindgen(js_namespace = guacaraPage)]
    fn file(name: &str, content: Option<Vec<u8>>) -> u32;
    /// Asks the person, and answers a choice, or a number below zero as [`verdict`] reads it.
    #[wasm_bindgen(js_namespace = guacaraPage)]
    fn person(subject: &[u8]) -> i32;
    /// Gives what the last `exchange`, `carry` or `file` brought.
    #[wasm_bindgen(js_namespace = guacaraPage)]
    fn taken(into: &mut [u8]);
}

/// The most bytes an answer's body holds when the request names no limit.
const MAX_RESPONSE: u64 = 64 * 1024 * 1024;
/// The longest an exchange takes when the request names no limit.
const TIMEOUT_MS: u64 = 60_000;

/// What the page is told of an exchange. The body goes beside it.
#[derive(ToValue, FromValue, Schema, Debug)]
struct Head {
    method: String,
    url: String,
    headers: Vec<Named>,
    timeout_ms: u64,
    max_response_bytes: u64,
}

/// Which machine the page takes a message to. The message goes beside it.
#[derive(ToValue, FromValue, Schema, Debug)]
struct Far {
    address: String,
    peer: String,
    certificate: Option<String>,
    protocol: String,
    timeout_ms: u64,
}

/// What the page answers, before the body's bytes: its length in four bytes, the lowest first, then this.
#[derive(ToValue, FromValue, Schema, Debug)]
struct Back {
    fault: Option<String>,
    why: Option<String>,
    #[map(default)]
    status: u16,
    #[map(default)]
    headers: Vec<Named>,
}

#[derive(ToValue, FromValue, Schema, Debug)]
struct Named {
    name: String,
    value: Secret<String>,
}

/// What the page brought for a call that answered `length`, its body in memory that is wiped. A fault of the network is
/// the error.
fn brought(length: u32) -> Result<(Back, Zeroizing<Vec<u8>>), ProviderError> {
    let mut all = Zeroizing::new(vec![0; length as usize]);
    taken(&mut all);
    let broken = || internal("the page's answer could not be read");
    let (length, rest) = all.split_first_chunk::<4>().ok_or_else(broken)?;
    let (head, body) = rest
        .split_at_checked(u32::from_le_bytes(*length) as usize)
        .ok_or_else(broken)?;
    let back = core::str::from_utf8(head)
        .ok()
        .and_then(|text| json::from_str_as::<Back>(text, Presentation::new()).ok())
        .ok_or_else(broken)?;
    match back.fault.as_deref() {
        None | Some("refused") => Ok((back, Zeroizing::new(body.to_vec()))),
        Some("timed_out") => Err(timed_out("no answer came in time")),
        Some("too_large") => Err(too_large("the server's answer is too long")),
        Some("not_allowed") => Err(unreachable("this browser may not reach the server yet")),
        Some("not_kept") => Err(internal(
            "this browser could not read or keep the vault's file",
        )),
        Some("wrong") => Err(bad_value(back.why.unwrap_or_default())),
        Some(_) => Err(unreachable("it could not be reached")),
    }
}

/// `head` as the page reads it, in memory that is wiped.
fn said(head: &impl guatiao::value::visit::Walk) -> Result<Zeroizing<String>, ProviderError> {
    json::to_string_of(head, Presentation::new())
        .map(Zeroizing::new)
        .map_err(|_| internal("the request could not be written"))
}

struct Page;

impl Host for Page {
    fn run(&self, _: Run) -> Result<Value, ProviderError> {
        Err(unsupported("a browser runs no programs"))
    }

    fn fetch(&self, fetch: Fetch) -> Result<Value, ProviderError> {
        if !(fetch.url.starts_with("https://")
            || fetch.allow_http && fetch.url.starts_with("http://"))
        {
            return Err(bad_value("the address is not one that may be asked"));
        }
        let head = said(&Head {
            method: fetch.method,
            url: fetch.url,
            headers: fetch
                .headers
                .into_iter()
                .map(|Header { name, value, .. }| Named { name, value })
                .collect(),
            timeout_ms: fetch.timeout_ms.unwrap_or(TIMEOUT_MS),
            max_response_bytes: fetch.max_response_bytes.unwrap_or(MAX_RESPONSE),
        })?;
        let body = fetch.body.map(|body| body.expose().as_ref().to_vec());
        let (back, body) = brought(exchange(head.as_bytes(), body))?;
        let mut fetched = Fetched::new(back.status, &body);
        fetched.headers = back
            .headers
            .into_iter()
            .map(|Named { name, value }| Header::new(name, value.expose().as_str()))
            .collect();
        fetched.to_answer()
    }

    fn carry(&self, asked: Carry) -> Result<Value, ProviderError> {
        let head = said(&Far {
            address: asked.address,
            peer: asked.peer,
            certificate: asked.certificate,
            protocol: asked.protocol,
            timeout_ms: asked.timeout_ms.unwrap_or(TIMEOUT_MS),
        })?;
        let message = asked.message.expose().as_ref().to_vec();
        let (back, answer) = brought(carry(head.as_bytes(), message))?;
        match back.fault {
            None => Carried::back(&answer),
            Some(_) => Carried::not(guacara_api::Outcome::Refused, back.why.unwrap_or_default()),
        }
        .to_answer()
    }

    fn file(&self, filing: Filing) -> Result<Value, ProviderError> {
        let content = filing.content.map(|bytes| bytes.expose().as_ref().to_vec());
        let (back, content) = brought(file(&filing.name, content))?;
        // The status is 200 with what was read, and another for none.
        Filed::holding((back.status == 200).then_some(&content[..])).to_answer()
    }

    fn keep(&self, piece: Filing) -> Result<Value, ProviderError> {
        self.file(piece)
    }
}

struct AtThePage;

impl Person for AtThePage {
    fn ask(&self, subject: Subject) -> Result<Verdict, Refusal> {
        let saves = matches!(subject, Subject::Save { .. });
        let asked = json::to_string_of(&subject, Presentation::new())
            .map_err(|_| Refusal::new(Outcome::Failed, "the question could not be written"))?;
        match person(asked.as_bytes()) {
            choice @ 0.. if saves => Ok(Verdict::Save(choice.unsigned_abs())),
            0.. => Ok(Verdict::Yes),
            -1 => Err(Refusal::new(Outcome::Refused, "you said no")),
            _ => Err(Refusal::new(Outcome::TimedOut, "nobody answered in time")),
        }
    }
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
/// The question before `run`, and its answer after.
static HELD: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn held() -> MutexGuard<'static, Vec<u8>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hands the next question over, as JSON.
#[wasm_bindgen]
pub fn question(text: Vec<u8>) {
    *held() = text;
}

/// Answers it. Called through `WebAssembly.promising`.
#[wasm_bindgen]
pub fn run() {
    let mut asked = core::mem::take(&mut *held());
    let mut engine = ENGINE.lock().unwrap_or_else(PoisonError::into_inner);
    let answer = engine
        .get_or_insert_with(|| Engine::new(Page, AtThePage))
        .ask(&asked);
    asked.zeroize();
    *held() = answer.as_bytes().to_vec();
}

/// Gives the answer, once.
#[wasm_bindgen]
pub fn answer() -> Vec<u8> {
    core::mem::take(&mut *held())
}
