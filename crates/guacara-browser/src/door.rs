//! Where the relay finds the apps that run: doors that only this user can open, one for each app.

use alloc::format;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::time::Duration;

use batey::place::{PipeName, Place, Stream};
use coqui_transport::frame::LengthPrefix;
use coqui_transport::{StreamChannel, StreamChannelBuilder};

pub use batey::place::{Error as DoorError, listen, named};

/// Names another first door than this user's own, on both sides.
pub const VARIABLE: &str = "GUACARA_LINK";

/// How many apps of one user can be found at once.
pub const MOST: usize = 8;

/// The doors an app may open and the relay looks at, in order: `first`, or the one [`VARIABLE`] names, or this user's own;
/// then the same with `-2` to `-8` after it. Which app is behind one is what it proves, never which door it is.
///
/// # Errors
///
/// When the system does not say who this user is, has no folder for a socket, or `first` names no pipe or socket.
pub fn doors(first: Option<&str>) -> Result<Vec<PipeName>, DoorError> {
    let first = match first {
        Some(text) => named(text)?,
        None => Place::new("guacara")
            .variable(VARIABLE)
            .find(None, "browser")?,
    };
    let more: Vec<PipeName> = (2..=MOST)
        .map_while(|each| named(&format!("{first}-{each}")).ok())
        .collect();
    Ok(core::iter::once(first).chain(more).collect())
}

/// Knocks: a channel to whatever listens at `name`, when that is this user's. It has proved nothing yet.
///
/// # Errors
///
/// [`DoorError::NotRunning`] when nothing listens, [`DoorError::NotOurs`] when the system does not say it is this user's.
pub fn knock(name: &PipeName) -> Result<StreamChannel, DoorError> {
    channel(batey::place::knock(name)?)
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
