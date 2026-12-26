//! The program a browser starts for the extension: JSON the browser frames on one side, the paired link on the other.
//!
//! It decides nothing. It proves the key the extension keeps, holds the app to the id it was paired with, and passes
//! one request at a time per id. It keeps nothing on disk, and ends when the browser closes its input.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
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
use coqui_transport::{Channel, Failure, Split, StreamChannel, StreamChannelBuilder};
use guatiao::value::wire;
use guatiao::{FromValue, Schema, Secret, ToValue};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;
use zeroize::Zeroizing;

use crate::door::DoorError;
use crate::message::{Answer, LOGINS, MAX_MESSAGE, Outcome, PAIR, Pairing, Refusal, Request};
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

/// What the extension sends: an id of its choosing and one of the three.
#[derive(ToValue, FromValue, Schema, Debug, Clone, PartialEq)]
pub struct FromBrowser {
    /// Comes back in every [`ToBrowser`] about this message.
    pub id: u32,
    /// Opens the link of a browser that is paired.
    pub open: Option<Open>,
    /// Asks the person to pair this browser.
    pub pair: Option<Pair>,
    /// A request for the app, over the open link.
    pub ask: Option<Request>,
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

/// Relays between `browser` and the app `dial` reaches, until the browser closes its side. Each `dial` is a new
/// connection that has proved nothing yet.
pub fn run<B, D>(browser: &B, dial: D)
where
    B: Channel,
    D: Fn() -> Result<StreamChannel, DoorError> + Send + Sync,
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
                let answer = relay.one(message);
                relay.answer(id, answer);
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
    D: Fn() -> Result<StreamChannel, DoorError> + Send + Sync,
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
                exchange(&link, LOGINS, &ask)
            }
            _ => Answer::not(Outcome::Failed, "a message holds one thing"),
        }
    }

    fn open(&self, open: &Open) -> Result<Answer, Refusal> {
        let app = open
            .app
            .parse::<PeerId>()
            .map_err(|_| Refusal::new(Outcome::Failed, "that is not an app's id"))?;
        let link = self.connect(&open.key, Trust::pinned([app]))?;
        let answer = exchange(&link, LOGINS, &Request::Status {});
        self.keep(link);
        Ok(answer)
    }

    fn pair(&self, id: u32, pair: &Pair) -> Result<Answer, Refusal> {
        // Whoever holds this user's door is the app to pair with; the code is what the person compares.
        let link = self.connect(&pair.key, Trust::asked(|_, _, _| true))?;
        self.say(&ToBrowser {
            id,
            code: Some(link.code.clone()),
            answer: None,
        });
        // Held already, so that the browser closing its side ends the question in the app.
        self.keep(Arc::clone(&link));
        let pairing = Pairing {
            name: pair.name.clone(),
        };
        Ok(exchange(&link, PAIR, &pairing))
    }

    fn keep(&self, link: Arc<Link>) {
        let old = self.held().replace(link);
        if let Some(old) = old {
            old.end();
        }
    }

    fn connect(&self, key: &Secret<String>, app: Trust) -> Result<Arc<Link>, Refusal> {
        let secret = secret(key)
            .ok_or_else(|| Refusal::new(Outcome::Failed, "the browser's key is not 32 bytes"))?;
        let failed = |_| Refusal::new(Outcome::Failed, "the link could not be proved");
        let identity = Identity::from_secret(Method::Noise, &secret).map_err(failed)?;
        let proof = Proof::builder(identity)
            .responders(app)
            .build()
            .map_err(failed)?;
        let channel = (self.dial)().map_err(|error| {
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
                    "what answered is not the Guácara this browser was paired with",
                ),
                _ => Refusal::new(Outcome::NotRunning, "Guácara ended the connection"),
            }
        })?;
        let code = code(&proven.session).map_err(failed)?;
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
            code,
            ended,
        }))
    }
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

/// The answer on `stream`, while the link is up. A stream opened as the app closes the link in order is told nothing of
/// that end, so the link is looked at here as well.
fn answer_of(link: &Link, stream: &dyn LinkStream) -> Option<Answer> {
    let until = Instant::now() + ANSWER_WAIT;
    loop {
        match stream.receive(Some(LOOK)) {
            Err(Failure::Timeout) if link.is_up() && Instant::now() < until => {}
            Ok(Some(bytes)) => return wire::decode_as(&Zeroizing::new(bytes)).ok(),
            _ => return None,
        }
    }
}

/// One request and its answer, on a stream of their own.
fn exchange(link: &Link, protocol: &str, request: &impl guatiao::Walk) -> Answer {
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
        answer_of(link, &stream)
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

/// Runs the relay for the browser that started this process, over its standard streams and this user's door. Nothing
/// else in the process may write to standard output.
///
/// # Errors
///
/// When the streams cannot be framed.
pub fn native_host() -> io::Result<()> {
    let browser = browser(coqui_transport::stdio::current())?;
    run(&browser, || crate::door::knock(&crate::door::name()?));
    Ok(())
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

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
