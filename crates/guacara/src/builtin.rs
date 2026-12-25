//! Providers the library links in, registered so the registry finds them as it finds loaded ones.

#[cfg(feature = "memory")]
pub(crate) mod memory {
    guacara_api::guatiao::local_providers!(guacara_secrets_memory::Memory);
}
