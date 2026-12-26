//! Where the relay finds the app: a named pipe on Windows, a socket elsewhere, that only this user can open.

use alloc::format;
use alloc::string::{String, ToString};
use core::fmt;
use core::time::Duration;

use coqui_transport::frame::LengthPrefix;
use coqui_transport::{StreamChannel, StreamChannelBuilder};
use coqui_transport_pipe::{Error as PipeError, Listener, PipeName, Stream, current_user};

/// Names another pipe or socket than this user's own, on both sides: for tests, and for two apps side by side.
pub const VARIABLE: &str = "GUACARA_LINK";

/// Why the app's door could not be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DoorError {
    /// Nothing listens: the app does not run, or its browser link is off.
    NotRunning,
    /// Something listens that is not this user's.
    NotOurs,
    /// Another app of this user listens already.
    Taken,
    /// The system refused, in its words.
    Failed(String),
}

impl fmt::Display for DoorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRunning => f.write_str("Guácara is not running, or its browser link is off"),
            Self::NotOurs => f.write_str("what listens there does not belong to this user"),
            Self::Taken => f.write_str("another Guácara of this user already serves browsers"),
            Self::Failed(why) => write!(f, "the link could not be opened: {why}"),
        }
    }
}

impl core::error::Error for DoorError {}

impl From<PipeError> for DoorError {
    fn from(error: PipeError) -> Self {
        match error {
            PipeError::NotListening => Self::NotRunning,
            PipeError::NameTaken => Self::Taken,
            PipeError::AccessDenied => Self::NotOurs,
            error => Self::Failed(error.to_string()),
        }
    }
}

/// This user's door, or the one [`VARIABLE`] names.
///
/// # Errors
///
/// When the system does not say who this user is, or has no folder for a socket.
pub fn name() -> Result<PipeName, DoorError> {
    match std::env::var(VARIABLE) {
        Ok(text) if !text.is_empty() => named(&text),
        _ => {
            let user = current_user().map_err(|error| DoorError::Failed(error.to_string()))?;
            Ok(PipeName::named(&format!("guacara-browser-{user}"))?)
        }
    }
}

/// The door a text names: `pipe:NAME`, or `unix:PATH` where there are sockets.
///
/// # Errors
///
/// When the text names none.
pub fn named(text: &str) -> Result<PipeName, DoorError> {
    Ok(text.parse::<PipeName>()?)
}

/// Listens at a door. The system lets only this user in.
///
/// # Errors
///
/// [`DoorError::Taken`] when another app does already.
pub fn listen(name: &PipeName) -> Result<Listener, DoorError> {
    Ok(Listener::bind(name)?)
}

/// Knocks: a channel to whatever listens at `name`, when that is this user's. It has proved nothing yet.
///
/// # Errors
///
/// [`DoorError::NotRunning`] when nothing listens, [`DoorError::NotOurs`] when the system does not say it is this user's.
pub fn knock(name: &PipeName) -> Result<StreamChannel, DoorError> {
    let stream = Stream::connect(name)?;
    let ours = stream.peer().and_then(|owner| owner.is_current_user());
    if !matches!(ours, Ok(Some(true))) {
        return Err(DoorError::NotOurs);
    }
    channel(stream)
}

/// A connected pipe or socket as whole messages, a proof's size until the link says otherwise.
pub(crate) fn channel(stream: Stream) -> Result<StreamChannel, DoorError> {
    StreamChannelBuilder::new()
        .codec(LengthPrefix::u32_le().refuse_empty())
        .stream(stream)
        .max_message(cabuya::auth::MAX_PROOF_MESSAGE)
        .linger(Duration::from_millis(100))
        .build()
        .map_err(|error| DoorError::Failed(error.to_string()))
}
