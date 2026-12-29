//! Where a machine is, and where this one listens, as text: every carrier this build has says the same things over it.

use alloc::sync::{Arc, Weak};
use core::fmt;
use core::net::SocketAddr;
use core::time::Duration;
use std::io;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use cabuya::address::{self, Address, Arrival, Carrier, Carriers, ListenEvent, Opening, Told};
use coqui_transport_pipe::PipeName;

use crate::wire::{Wire, unreachable};
use crate::{Error, MAX_LINKS, MAX_LINKS_OF_A_PEER};

/// How long a connection may take to open.
const CONNECT_WITHIN: Duration = Duration::from_secs(10);

/// `text` as an address: `HOST:PORT` is one over TCP, as `tcp://HOST:PORT` is.
fn read(text: &str) -> Result<Address, Error> {
    let text = text.trim();
    let whole = if text.contains("://") {
        text.to_owned()
    } else if let Some(name) = text.strip_prefix("pipe:") {
        format!("pipe://{name}")
    } else if let Some(path) = text.strip_prefix("unix:") {
        format!("unix://{path}")
    } else {
        format!("tcp://{text}")
    };
    Address::parse(&whole).map_err(|error| Error::Address {
        why: error.to_string(),
    })
}

/// An address as a person writes it: one over TCP is `HOST:PORT`.
fn shown(address: &Address) -> String {
    let text = address.to_string();
    text.strip_prefix("tcp://")
        .map_or_else(|| text.clone(), str::to_owned)
}

/// The folder this user's sockets are in, for a pipe by name. Windows has none.
fn sockets() -> Option<PathBuf> {
    let any = PipeName::named("guacara").ok()?;
    cfg!(unix).then(|| any.path().parent().map(PathBuf::from))?
}

/// Where a machine is and what its certificate has to be, for the carriers that have one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    address: String,
    certificate: Option<String>,
}

impl Route {
    /// To `address`: `HOST:PORT`, or `CARRIER://...` as the README lists them. It is read when it is used.
    pub fn new(address: impl Into<String>) -> Self {
        Self {
            address: address.into(),
            certificate: None,
        }
    }

    /// The hash of the certificate that `wss` or `webtransport` has to find there, as the listener shows it. Without one, the
    /// system's authorities say. The machine proves its own key besides, whatever carries the link.
    #[must_use]
    pub fn certificate(mut self, hash: Option<String>) -> Self {
        self.certificate = hash.filter(|hash| !hash.trim().is_empty());
        self
    }

    /// The address as it was given.
    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }

    /// Whether it can be used by this build, without opening anything.
    ///
    /// # Errors
    ///
    /// [`Error::Address`].
    pub fn check(&self) -> Result<(), Error> {
        self.opening().map(drop)
    }

    pub(crate) fn opening(&self) -> Result<(Address, Opening), Error> {
        let address = read(&self.address)?;
        let mut opening = Opening::default();
        // The address is the person's own, from their settings or the command line.
        opening.carriers = Carriers::of(Carrier::ALL);
        opening.within = CONNECT_WITHIN;
        opening.sockets = sockets();
        opening.same_user = true;
        #[cfg(feature = "web")]
        if let Some(hash) = &self.certificate {
            opening
                .trust
                .pin(hash.trim())
                .map_err(|error| Error::Address {
                    why: format!("the certificate: {error}"),
                })?;
        }
        Ok((address, opening))
    }

    pub(crate) fn open(&self) -> Result<Wire, Error> {
        let (address, opening) = self.opening()?;
        address::open(&address, &opening).map_err(|error| unreachable(error.to_string()))
    }
}

impl<T: Into<String>> From<T> for Route {
    fn from(address: T) -> Self {
        Self::new(address)
    }
}

/// Whether another program has the port of `address`, which the refusal says only in the system's words.
fn is_taken(address: &Address) -> bool {
    let text = address.to_string();
    let Some(("tcp", at)) = text.split_once("://") else {
        return false;
    };
    TcpListener::bind(at).is_err_and(|error| error.kind() == io::ErrorKind::AddrInUse)
}

/// What a listener needs beside its address.
#[derive(Debug, Clone)]
pub struct Listening {
    /// PEM files with the certificate chain and its key: needed for `wss`, and used by `webtransport` where they are given, which makes
    /// one for itself at every start without them.
    pub certificate: Option<(PathBuf, PathBuf)>,
    /// The most links of proven peers at once: [`MAX_LINKS`].
    pub links: usize,
    /// The most of those of one peer: [`MAX_LINKS_OF_A_PEER`].
    pub links_of_a_peer: usize,
}

impl Default for Listening {
    fn default() -> Self {
        Self {
            certificate: None,
            links: MAX_LINKS,
            links_of_a_peer: MAX_LINKS_OF_A_PEER,
        }
    }
}

/// An address this machine listens on until this is dropped.
#[derive(Debug)]
pub struct Listener {
    on: On,
    links: (usize, usize),
}

#[derive(Debug)]
enum On {
    Many(Box<address::Listener>),
    One(Box<Line>),
}

/// A carrier with one other end, such as a serial line: nobody arrives, so it is opened, answered on until that ends, and opened
/// again.
struct Line {
    at: Address,
    open: Box<dyn Fn() -> Result<Wire, Error> + Send + Sync>,
    state: Mutex<LineState>,
}

#[derive(Default)]
struct LineState {
    /// Opened and not answered on yet.
    ready: Option<Wire>,
    /// The one that is answered on, while it is.
    used: Weak<Wire>,
    /// Whether it could not be opened the last time, which is told once.
    gone: bool,
}

impl fmt::Debug for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Line({})", self.at)
    }
}

impl Line {
    fn new(
        at: Address,
        open: impl Fn() -> Result<Wire, Error> + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        let state = LineState {
            ready: Some(open()?),
            ..LineState::default()
        };
        Ok(Self {
            at,
            open: Box::new(open),
            state: Mutex::new(state),
        })
    }

    fn next(&self) -> Option<Arc<Wire>> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.used.strong_count() > 0 {
            return None;
        }
        let wire = match state.ready.take().map_or_else(|| (self.open)(), Ok) {
            Ok(wire) => Arc::new(wire),
            Err(error) => {
                if !state.gone {
                    tracing::warn!("{} is not there now: {error}", self.at);
                }
                state.gone = true;
                return None;
            }
        };
        state.gone = false;
        state.used = Arc::downgrade(&wire);
        Some(wire)
    }
}

/// One other end that may be answered. It has proven nothing.
pub(crate) enum Arrived {
    Came(Box<Arrival>),
    OnLine(Arc<Wire>),
}

impl Arrived {
    pub(crate) fn source(&self) -> Option<SocketAddr> {
        match self {
            Self::Came(arrival) => arrival.source(),
            Self::OnLine(_) => None,
        }
    }

    /// The process of this computer it is, where the system says.
    pub(crate) fn process(&self) -> Option<u32> {
        match self {
            Self::Came(arrival) => arrival.program()?.process,
            Self::OnLine(_) => None,
        }
    }

    /// Whether it is a line, where silence is no failure: it only means that nobody asks.
    pub(crate) const fn is_line(&self) -> bool {
        matches!(self, Self::OnLine(_))
    }

    /// Ends it from another thread, without waiting.
    pub(crate) fn ender(&self) -> Box<dyn FnOnce() + Send> {
        match self {
            Self::Came(arrival) => {
                let ender = arrival.ender();
                Box::new(move || ender.end())
            }
            Self::OnLine(wire) => {
                let wire = Arc::downgrade(wire);
                // Closing waits for what was sent to go.
                Box::new(move || {
                    std::thread::spawn(move || wire.upgrade().map(|wire| wire.close()));
                })
            }
        }
    }

    /// Its channel. A line is free for the next one once this is dropped.
    pub(crate) fn open(self) -> Result<Arc<Wire>, Error> {
        match self {
            Self::Came(arrival) => arrival
                .open()
                .map(Arc::new)
                .map_err(|error| unreachable(error.to_string())),
            Self::OnLine(wire) => Ok(wire),
        }
    }
}

impl Listener {
    /// Listens on `address`, read as a [`Route`]'s. A port of 0 is one the system picks. No page of a browser is let in. A serial
    /// line has one other end, which is answered for as long as this stands.
    ///
    /// # Errors
    ///
    /// [`Error::Address`] for what is no address, or none this build listens on; [`Error::Listen`] when it cannot be taken.
    pub fn bind(address: &str, listening: &Listening) -> Result<Self, Error> {
        let at = read(address)?;
        let mut how = address::Listening::default();
        how.sockets = sockets();
        how.certificate.clone_from(&listening.certificate);
        how.told = Told::new(|event| match event {
            ListenEvent::CertificateRenewed(hash) => {
                tracing::warn!(
                    "the certificate was renewed, and who pins it needs the new hash: {hash}"
                );
            }
            ListenEvent::NotTaken(why) => tracing::debug!("a connection was let go: {why}"),
            event => tracing::warn!(?event, "the listener"),
        });
        let bound = match address::Listener::bind(&at, &how) {
            Err(address::ListenError::OneEnd(_)) => {
                let route = Route::new(address);
                On::One(Box::new(Line::new(at, move || route.open())?))
            }
            bound => On::Many(Box::new(bound.map_err(|error| match error {
                address::ListenError::Bind(why) => Error::Listen {
                    why: match is_taken(&at) {
                        true => {
                            format!("{}: another program already listens there", address.trim())
                        }
                        false => format!("{}: {why}", address.trim()),
                    },
                },
                error => Error::Address {
                    why: error.to_string(),
                },
            })?)),
        };
        Ok(Self {
            on: bound,
            links: (listening.links, listening.links_of_a_peer),
        })
    }

    /// Where it listens, with the port it got, as a person gives it to the other machine.
    #[must_use]
    pub fn at(&self) -> String {
        match &self.on {
            On::Many(listener) => shown(listener.address()),
            On::One(line) => shown(&line.at),
        }
    }

    /// The address and port, when it listens on TCP: what the local network can be told.
    #[must_use]
    pub fn socket(&self) -> Option<SocketAddr> {
        self.at().parse().ok()
    }

    /// The hash of the certificate a `webtransport` listener presents, for the other machine to be given.
    #[must_use]
    pub fn certificate(&self) -> Option<String> {
        match &self.on {
            On::Many(listener) => listener.certificate_hash(),
            On::One(_) => None,
        }
    }

    /// The most links at once, and of one peer.
    pub(crate) const fn links(&self) -> (usize, usize) {
        self.links
    }

    pub(crate) fn accept(&self, wait: Duration) -> io::Result<Option<Arrived>> {
        match &self.on {
            On::Many(listener) => Ok(listener
                .accept(wait)?
                .map(|arrival| Arrived::Came(Box::new(arrival)))),
            On::One(line) => {
                let wire = line.next();
                if wire.is_none() {
                    std::thread::sleep(wait);
                }
                Ok(wire.map(Arrived::OnLine))
            }
        }
    }
}

impl fmt::Display for Listener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.at())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipe;

    #[test]
    fn a_line_is_answered_by_one_at_a_time_and_opened_again() {
        let ends = Arc::new(Mutex::new(Vec::new()));
        let far = Arc::clone(&ends);
        let at = Address::parse("tcp://line:1").unwrap();
        let line = Line::new(at, move || {
            let mut far = far.lock().unwrap();
            if far.len() == 2 {
                return Err(unreachable("it was pulled out"));
            }
            let (near, other) = pipe()?;
            far.push(other);
            Ok(near)
        });
        let listener = Listener {
            on: On::One(Box::new(line.unwrap())),
            links: (1, 1),
        };
        let wait = Duration::from_millis(1);
        let first = listener.accept(wait).unwrap().expect("the line");
        assert!(first.is_line() && first.source().is_none());
        assert!(listener.accept(wait).unwrap().is_none(), "it is in use");
        first.ender()();
        drop(first.open().unwrap());
        // The one that ended it may hold it a moment longer.
        let until = std::time::Instant::now() + Duration::from_secs(10);
        let second = loop {
            match listener.accept(wait).unwrap() {
                Some(line) => break line,
                None => assert!(std::time::Instant::now() < until, "it is free again"),
            }
        };
        assert_eq!(ends.lock().unwrap().len(), 2);
        drop(second);
        assert!(listener.accept(wait).unwrap().is_none(), "it is not there");
    }

    #[test]
    fn an_address_without_a_carrier_is_over_tcp_and_shown_as_it_is_written() {
        for (text, wanted) in [
            ("127.0.0.1:7722", Some("127.0.0.1:7722")),
            (" tcp://box:7722 ", Some("box:7722")),
            ("[::1]:7722", Some("[::1]:7722")),
            ("pipe:guacara-x", Some("pipe://guacara-x")),
            ("box", None),
            ("", None),
            ("ftp://box:1", None),
        ] {
            let read = read(text);
            assert_eq!(
                read.as_ref().ok().map(shown).as_deref(),
                wanted,
                "{text}: {read:?}"
            );
        }
        assert!(matches!(
            Route::new("box").check(),
            Err(Error::Address { .. })
        ));
    }

    #[test]
    fn a_port_the_system_picks_is_told() {
        let listener = Listener::bind("127.0.0.1:0", &Listening::default()).unwrap();
        assert_ne!(listener.socket().unwrap().port(), 0);
        let taken = Listener::bind(&listener.at(), &Listening::default());
        assert!(matches!(taken, Err(Error::Listen { why }) if why.contains(&listener.at())));
    }
}
