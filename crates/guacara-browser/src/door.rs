//! Where the relay finds the app: a door of its own that only this user can open.

use alloc::string::ToString;
use core::time::Duration;

use coqui_transport::frame::LengthPrefix;
use coqui_transport::{StreamChannel, StreamChannelBuilder};
use coqui_transport_pipe::{PipeName, Stream};

pub use guacara_link::door::{DoorError, listen, named};

/// Names another pipe or socket than this user's own, on both sides: for tests, and for two apps side by side.
pub const VARIABLE: &str = "GUACARA_LINK";

/// This user's door, or the one [`VARIABLE`] names.
///
/// # Errors
///
/// When the system does not say who this user is, or has no folder for a socket.
pub fn name() -> Result<PipeName, DoorError> {
    match std::env::var(VARIABLE) {
        Ok(text) if !text.is_empty() => named(&text),
        _ => guacara_link::door::name("browser"),
    }
}

/// Knocks: a channel to whatever listens at `name`, when that is this user's. It has proved nothing yet.
///
/// # Errors
///
/// [`DoorError::NotRunning`] when nothing listens, [`DoorError::NotOurs`] when the system does not say it is this user's.
pub fn knock(name: &PipeName) -> Result<StreamChannel, DoorError> {
    channel(guacara_link::door::knock(name)?)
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
