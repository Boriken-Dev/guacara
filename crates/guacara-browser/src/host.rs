//! The service on this user's door, on threads of its own, for as long as the link is on.

use alloc::string::ToString;
use alloc::vec::Vec;
use core::fmt;
use core::time::Duration;
use std::thread::{self, JoinHandle};

use coqui_transport_pipe::{Error as PipeError, Listener, PipeName};

use crate::door::{self, DoorError};
use crate::service::Service;

/// How often the listening thread looks whether the link was turned off.
const LOOK: Duration = Duration::from_millis(200);
/// The most connections at once: one per browser profile with the extension's popup open.
const MOST: usize = 16;

/// A running link. Dropping it turns the link off and waits for its threads.
pub struct Host {
    service: Service,
    listening: Option<JoinHandle<()>>,
}

impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

impl Host {
    /// Serves `service` at the first of `doors` that nobody serves at.
    ///
    /// # Errors
    ///
    /// [`DoorError::Taken`] when there is an app at each; otherwise the system's refusal.
    pub fn start(service: Service, doors: &[PipeName]) -> Result<Self, DoorError> {
        let listener = doors
            .iter()
            .map(door::listen)
            .find(|opened| !matches!(opened, Err(DoorError::Taken)))
            .unwrap_or(Err(DoorError::Taken))?;
        let serving = service.clone();
        let listening = thread::Builder::new()
            .name("guacara-browser".into())
            .spawn(move || accept(&listener, &serving))
            .map_err(|error| DoorError::Failed(error.to_string()))?;
        Ok(Self {
            service,
            listening: Some(listening),
        })
    }

    /// The service it runs.
    #[must_use]
    pub const fn service(&self) -> &Service {
        &self.service
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.service.stop();
        if let Some(listening) = self.listening.take() {
            let _ = listening.join();
        }
    }
}

fn accept(listener: &Listener, service: &Service) {
    let mut links: Vec<JoinHandle<()>> = Vec::new();
    while !service.is_stopped() {
        match listener.accept_timeout(Some(LOOK)) {
            Ok(stream) => {
                links.retain(|link| !link.is_finished());
                if links.len() >= MOST {
                    continue;
                }
                let serving = service.clone();
                let link = thread::Builder::new()
                    .name("guacara-browser".into())
                    .spawn(move || match door::channel(stream) {
                        Ok(channel) => {
                            if let Err(error) = serving.serve(&channel) {
                                tracing::debug!("a connection proved no key: {error}");
                            }
                        }
                        Err(error) => tracing::warn!("a connection could not be served: {error}"),
                    });
                if let Ok(link) = link {
                    links.push(link);
                }
            }
            Err(PipeError::TimedOut) => {}
            Err(error) => {
                tracing::warn!("a connection could not be taken: {error}");
                thread::sleep(LOOK);
            }
        }
    }
    for link in links {
        let _ = link.join();
    }
}
