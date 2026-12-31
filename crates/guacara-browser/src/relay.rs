//! The program a browser starts for the extension: JSON the browser frames on one side, the paired link on the other.
//!
//! It decides nothing. It says which apps run, proves the key the extension keeps, holds the app to the id it was paired
//! with, wherever that one answers, and passes one request at a time per id. It keeps nothing on disk, and ends when the browser closes its input.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use core::time::Duration;
use std::io;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use cabuya::auth::{Identity, Method, Proof, Sealed, Trust, prove_out};
use cabuya::mux::{Limits, LinkState, LinkStream, Mux, Side, StreamEnd};
use coqui_peer::PeerId;
use coqui_transport::frame::LengthPrefix;
use coqui_transport::{Channel, Split, StreamChannel, StreamChannelBuilder};
use guatiao::value::wire;
use guatiao::{FromValue, Schema, Secret, ToValue};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;
use zeroize::Zeroizing;

use guacara_api::question::plain;

use crate::desk::MAX_NAME;
use crate::door::DoorError;
use crate::message::{
    Answer, LOGINS, MAX_MESSAGE, Outcome, PAIR, Pairing, Refusal, Request, WHO, Who,
};
use crate::service::{code, send};

/// The longest message taken from the browser. Nothing the extension says comes near it.
pub const MAX_FROM_BROWSER: usize = 64 * 1024;
/// The longest message given to it: what a browser takes from a native host.
pub const MAX_TO_BROWSER: usize = 1024 * 1024;
/// The most requests at once.
const MOST: usize = 8;
/// How often a link looks whether it was ended.
const LOOK: Duration = Duration::from_millis(100);
/// How long a link may take to go after the streams the app took away for it.
const CLOSING: Duration = Duration::from_millis(400);
const PROOF_WAIT: Duration = Duration::from_secs(5);
/// Longer than the app waits for its person, whose verdict is the better answer.
const ANSWER_WAIT: Duration = Duration::from_secs(200);
/// An app says what it is called without asking anybody.
const NAME_WAIT: Duration = Duration::from_secs(2);

/// What the extension sends: an id of its choosing and one of the four.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq)]
pub struct FromBrowser {
    /// Comes back in every [`ToBrowser`] about this message.
    pub id: u32,
    /// Asks which apps run.
    pub find: Option<Find>,
    /// Opens the link of a browser that is paired.
    pub open: Option<Open>,
    /// Asks the person to pair this browser.
    pub pair: Option<Pair>,
    /// A request for the app, over the open link.
    pub ask: Option<Request>,
}

/// Asks which apps of this user run and take browsers.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct Find {}

/// An app that runs.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its id, which it proved.
    pub app: String,
    /// What it calls itself.
    pub name: String,
}

/// Opens the link as the key that was paired, to the app it was paired with.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq)]
pub struct Open {
    /// The browser's key: 32 random bytes in base64, made and kept by the extension.
    pub key: Secret<String>,
    /// The app's id, as the pairing answered it.
    pub app: String,
}

/// Asks to be paired.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq)]
pub struct Pair {
    /// The browser's key: 32 random bytes in base64, made and kept by the extension.
    pub key: Secret<String>,
    /// What the browser calls itself.
    pub name: String,
    /// The app to pair with, as [`Found::app`] names it.
    pub app: String,
}

/// What the extension is sent: a code to show while a pairing waits, and then the answer.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq)]
pub struct ToBrowser {
    /// The message this is about; 0 for one that could not be read.
    pub id: u32,
    /// The code the app shows too. The answer is still to come.
    pub code: Option<String>,
    /// The answer, and the last word about that message.
    pub answer: Option<Answer>,
    /// The apps that run, with the answer to a [`Find`].
    pub found: Option<Vec<Found>>,
}

/// The browser's streams as whole messages: a 32-bit length in the machine's own byte order, then the message.
///
/// # Errors
///
/// When a thread cannot be started.
pub fn browser<S>(stream: S) -> io::Result<StreamChannel>
where
    S: Split,
    S::Reader: Send + 'static,
    S::Writer: Send + 'static,
{
    let prefix = if cfg!(target_endian = "little") {
        LengthPrefix::u32_le()
    } else {
        LengthPrefix::u32_be()
    };
    let channel = StreamChannelBuilder::new()
        .codec(prefix.refuse_empty())
        .stream(stream)
        .max_message(MAX_FROM_BROWSER)
        .build()
        .map_err(|error| io::Error::other(error.to_string()))?;
    channel.set_max_send(MAX_TO_BROWSER);
    Ok(channel)
}

type LinkMux = Mux<'static, Sealed<'static, StreamChannel>>;

/// A proven link to the app.
struct Link {
    mux: LinkMux,
    app: PeerId,
    code: String,
    ended: Arc<AtomicBool>,
}

impl Link {
    /// Ends the link soon, and every stream of it, whoever still holds one.
    fn end(&self) {
        self.ended.store(true, Ordering::SeqCst);
    }

    fn is_up(&self) -> bool {
        matches!(self.mux.link_state(), LinkState::Up)
    }

    /// Whether the link outlives the end of a stream. An app that closes a link takes each of its streams away first.
    fn stays_up(&self) -> bool {
        let until = Instant::now() + CLOSING;
        while Instant::now() < until {
            if !self.is_up() || self.ended.load(Ordering::SeqCst) {
                return false;
            }
            thread::sleep(CLOSING / 20);
        }
        true
    }
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Link").finish_non_exhaustive()
    }
}

struct Relay<'a, B, D> {
    browser: &'a B,
    dial: D,
    link: Mutex<Option<Arc<Link>>>,
    busy: AtomicUsize,
}

/// Relays between `browser` and the apps `dial` reaches, until the browser closes its side. `dial` is given a door's place in
/// their order, and answers with a new connection that has proved nothing yet, or none past the last.
pub fn run<B, D>(browser: &B, dial: D)
where
    B: Channel,
    D: Fn(usize) -> Option<Result<StreamChannel, DoorError>> + Send + Sync,
{
    let relay = Relay {
        browser,
        dial,
        link: Mutex::new(None),
        busy: AtomicUsize::new(0),
    };
    let relay = &relay;
    thread::scope(|scope| {
        // Any failure of the browser's stream ends it as its close does: a length over the limit cannot be skipped.
        while let Ok(Some(bytes)) = browser.receive(None) {
            let bytes = Zeroizing::new(bytes);
            let Some(message) = core::str::from_utf8(&bytes)
                .ok()
                .and_then(|text| json::from_str_as::<FromBrowser>(text, Presentation::new()).ok())
            else {
                relay.answer(
                    0,
                    Answer::not(Outcome::Failed, "not a message the relay knows"),
                );
                continue;
            };
            if relay.busy.fetch_add(1, Ordering::SeqCst) >= MOST {
                relay.busy.fetch_sub(1, Ordering::SeqCst);
                relay.answer(message.id, Answer::not(Outcome::Busy, "too much at once"));
                continue;
            }
            scope.spawn(move || {
                let id = message.id;
                if message.find.is_some() {
                    relay.say(&ToBrowser {
                        id,
                        code: None,
                        answer: Some(Answer::done()),
                        found: Some(relay.find()),
                    });
                } else {
                    let answer = relay.one(message);
                    relay.answer(id, answer);
                }
                relay.busy.fetch_sub(1, Ordering::SeqCst);
            });
        }
        // The link's end is what ends the requests still waiting on it, and the app's question with them.
        if let Some(link) = relay.held().take() {
            link.end();
        }
    });
}

impl<B, D> Relay<'_, B, D>
where
    B: Channel,
    D: Fn(usize) -> Option<Result<StreamChannel, DoorError>> + Send + Sync,
{
    fn held(&self) -> MutexGuard<'_, Option<Arc<Link>>> {
        self.link.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn say(&self, message: &ToBrowser) {
        if let Ok(text) = json::to_string_of(message, Presentation::new()) {
            let text = Zeroizing::new(text);
            let _ = self.browser.send(text.as_bytes());
        }
    }

    fn answer(&self, id: u32, answer: Answer) {
        self.say(&ToBrowser {
            id,
            code: None,
            answer: Some(answer),
            found: None,
        });
    }

    fn one(&self, message: FromBrowser) -> Answer {
        match message {
            FromBrowser {
                open: Some(open),
                pair: None,
                ask: None,
                ..
            } => self.open(&open).unwrap_or_else(Into::into),
            FromBrowser {
                id,
                pair: Some(pair),
                open: None,
                ask: None,
                ..
            } => self.pair(id, &pair).unwrap_or_else(Into::into),
            FromBrowser {
                ask: Some(ask),
                open: None,
                pair: None,
                ..
            } => {
                let Some(link) = self.held().clone() else {
                    return Answer::not(Outcome::NotRunning, "no link is open");
                };
                exchange(&link, LOGINS, &ask, ANSWER_WAIT)
            }
            _ => Answer::not(Outcome::Failed, "a message holds one thing"),
        }
    }

    /// The apps that run, each once.
    fn find(&self) -> Vec<Found> {
        let mut found: Vec<Found> = Vec::new();
        // Nothing is asked of them that a key of the browser's would have to be shown for.
        let Ok(nobody) = Identity::generate(Method::Noise) else {
            return found;
        };
        for dialed in (0..).map_while(|door| (self.dial)(door)) {
            let Ok(link) = connect(dialed, nobody.clone(), Trust::asked(|_, _, _| true)) else {
                continue;
            };
            let answer = exchange(&link, WHO, &Who {}, NAME_WAIT);
            link.end();
            let app = link.app.to_string();
            if answer.outcome == Outcome::Done && !found.iter().any(|each| each.app == app) {
                found.push(Found {
                    app,
                    name: plain(&answer.name.unwrap_or_default(), MAX_NAME),
                });
            }
        }
        found
    }

    /// The link to `app`, at whichever door it is.
    fn reach(&self, key: &Secret<String>, app: &str) -> Result<Arc<Link>, Refusal> {
        let app = app
            .parse::<PeerId>()
            .map_err(|_| Refusal::new(Outcome::Failed, "that is not an app's id"))?;
        let secret = secret(key)
            .ok_or_else(|| Refusal::new(Outcome::Failed, "the browser's key is not 32 bytes"))?;
        let identity = Identity::from_secret(Method::Noise, &secret).map_err(unproved)?;
        let mut why = Refusal::new(Outcome::NotRunning, "Guácara is not running");
        for dialed in (0..).map_while(|door| (self.dial)(door)) {
            match connect(dialed, identity.clone(), Trust::pinned([app])) {
                Ok(link) => return Ok(link),
                // A door with nobody behind it says less than another app does.
                Err(refusal) if why.0 == Outcome::NotRunning => why = refusal,
                Err(_) => {}
            }
        }
        Err(why)
    }

    fn open(&self, open: &Open) -> Result<Answer, Refusal> {
        let link = self.reach(&open.key, &open.app)?;
        let answer = exchange(&link, LOGINS, &Request::Status {}, ANSWER_WAIT);
        self.keep(link);
        Ok(answer)
    }

    fn pair(&self, id: u32, pair: &Pair) -> Result<Answer, Refusal> {
        let link = self.reach(&pair.key, &pair.app)?;
        self.say(&ToBrowser {
            id,
            code: Some(link.code.clone()),
            answer: None,
            found: None,
        });
        // Held already, so that the browser closing its side ends the question in the app.
        self.keep(Arc::clone(&link));
        let pairing = Pairing {
            name: pair.name.clone(),
        };
        Ok(exchange(&link, PAIR, &pairing, ANSWER_WAIT))
    }

    fn keep(&self, link: Arc<Link>) {
        let old = self.held().replace(link);
        if let Some(old) = old {
            old.end();
        }
    }
}

fn unproved<E>(_: E) -> Refusal {
    Refusal::new(Outcome::Failed, "the link could not be proved")
}

/// A link as `identity` over a new connection, to one of the apps `app` takes.
fn connect(
    dialed: Result<StreamChannel, DoorError>,
    identity: Identity,
    app: Trust,
) -> Result<Arc<Link>, Refusal> {
    let proof = Proof::builder(identity)
        .responders(app)
        .build()
        .map_err(unproved)?;
    let channel = dialed.map_err(|error| {
        let outcome = match error {
            DoorError::NotRunning => Outcome::NotRunning,
            DoorError::NotOurs => Outcome::OtherApp,
            _ => Outcome::Failed,
        };
        Refusal::new(outcome, error.to_string())
    })?;
    let record = Method::Noise.record_length(MAX_MESSAGE);
    let proven = prove_out(&proof, &channel, PROOF_WAIT, record).map_err(|error| {
        tracing::debug!("the app did not prove itself: {error}");
        match error {
            cabuya::Error::Proof(_) => Refusal::new(
                Outcome::OtherApp,
                "the Guácara this browser was paired with is not running, and another one is",
            ),
            _ => Refusal::new(Outcome::NotRunning, "Guácara ended the connection"),
        }
    })?;
    let code = code(&proven.session).map_err(unproved)?;
    let mut limits = Limits::default();
    limits.max_message = MAX_MESSAGE;
    limits.max_streams = MOST;
    limits.max_per_protocol = MOST;
    let ended = Arc::new(AtomicBool::new(false));
    let ending = Arc::clone(&ended);
    let sealed = Sealed::owning(channel, proven.session)
        .with_check(move || !ending.load(Ordering::SeqCst))
        .with_check_every(LOOK);
    Ok(Arc::new(Link {
        mux: Mux::start(sealed, Side::Dialed, limits, None),
        app: proven.peer,
        code,
        ended,
    }))
}

/// The key's bytes.
fn secret(key: &Secret<String>) -> Option<Zeroizing<[u8; 32]>> {
    let mut bytes = Zeroizing::new([0_u8; 48]);
    let length = STANDARD.decode_slice(key.expose(), &mut *bytes).ok()?;
    if length != 32 {
        return None;
    }
    let mut secret = Zeroizing::new([0_u8; 32]);
    secret.copy_from_slice(&bytes[..32]);
    Some(secret)
}

/// The answer on `stream`. The end of the link ends the stream, and this wait with it.
fn answer_of(stream: &dyn LinkStream, wait: Duration) -> Option<Answer> {
    let bytes = stream.receive(Some(wait)).ok()??;
    wire::decode_as(&Zeroizing::new(bytes)).ok()
}

/// One request and its answer, on a stream of their own.
fn exchange(link: &Link, protocol: &str, request: &impl guatiao::Walk, wait: Duration) -> Answer {
    let gone = || Answer::not(Outcome::NotRunning, "Guácara has closed the link");
    let Ok(stream) = link.mux.open(protocol) else {
        return if link.is_up() {
            Answer::not(Outcome::Busy, "too much at once")
        } else {
            gone()
        };
    };
    // A stream refused at once may refuse the sending too: the reason is in how it ended.
    let answer = if send(&stream, request) {
        answer_of(&stream, wait)
    } else {
        None
    };
    if let Some(answer) = answer {
        return answer;
    }
    match stream.end() {
        _ if !link.is_up() => gone(),
        Some(StreamEnd::Refused(why)) if why.contains("limit") => {
            Answer::not(Outcome::Busy, "too much at once")
        }
        Some(StreamEnd::Refused(_) | StreamEnd::Revoked(_)) if link.stays_up() => {
            Answer::not(Outcome::Unpaired, "this browser is not paired with Guácara")
        }
        Some(_) => gone(),
        None => Answer::not(Outcome::TimedOut, "Guácara did not answer in time"),
    }
}

/// Whether these are the arguments a browser starts a native host with: Chrome and its kin give the calling
/// extension's origin, Firefox the path of the manifest and then the extension's id.
#[must_use]
pub fn started_by_browser(arguments: &[String]) -> bool {
    match arguments {
        [origin, ..] if origin.starts_with("chrome-extension://") => true,
        [manifest, extension, ..] => {
            manifest.ends_with(&format!("{}.json", crate::NATIVE_HOST))
                && extension == crate::FIREFOX_EXTENSION
        }
        _ => false,
    }
}

/// Runs the relay for the browser that started this process, over its standard streams and this user's doors. Nothing
/// else in the process may write to standard output.
///
/// # Errors
///
/// When the streams cannot be framed, or the system does not say where this user's doors are.
pub fn native_host() -> io::Result<()> {
    let browser = browser(coqui_transport::stdio::current())?;
    let doors = crate::door::doors(None).map_err(|error| io::Error::other(error.to_string()))?;
    run(&browser, |door| doors.get(door).map(crate::door::knock));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_is_known_by_how_it_starts_the_program() {
        let of = |arguments: &[&str]| {
            started_by_browser(
                &arguments
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>(),
            )
        };
        assert!(of(&["chrome-extension://abc/"]));
        assert!(of(&["chrome-extension://abc/", "--parent-window=0"]));
        assert!(of(&[
            "/home/a/.mozilla/native-messaging-hosts/dev.boriken.guacara.json",
            "guacara@boriken.dev"
        ]));
        for other in [
            &[][..],
            &["list"],
            &["native-host"],
            &["dev.boriken.guacara.json"],
            &["dev.boriken.guacara.json", "other@example.com"],
        ] {
            assert!(!of(other), "{other:?}");
        }
    }

    #[test]
    fn a_key_is_thirty_two_bytes() {
        let key = |bytes: &[u8]| Secret::new(STANDARD.encode(bytes));
        assert_eq!(*secret(&key(&[7; 32])).unwrap(), [7; 32]);
        for bad in [
            key(&[7; 31]),
            key(&[7; 33]),
            key(&[]),
            Secret::new("*".into()),
        ] {
            assert!(secret(&bad).is_none());
        }
    }

    #[test]
    fn nothing_the_relay_handles_prints_a_value() {
        let open = FromBrowser {
            id: 1,
            find: None,
            open: Some(Open {
                key: Secret::new("MARKER".into()),
                app: "x".into(),
            }),
            pair: None,
            ask: None,
        };
        assert!(!format!("{open:?}").contains("MARKER"));
        let mut answer = Answer::done();
        answer.filled = Some(crate::Filled {
            username: Some(Secret::new("MARKER".into())),
            password: Some(Secret::new("MARKER".into())),
            code: Some(Secret::new("MARKER".into())),
            code_ends_in: Some(3),
        });
        assert!(!format!("{answer:?}").contains("MARKER"));
    }
}
