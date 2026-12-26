//! Providers the library links in, registered so the registry finds them as it finds loaded ones.

#[cfg(feature = "memory")]
pub(crate) mod memory {
    guacara_api::guatiao::local_providers!(guacara_secrets_memory::Memory);
}

#[cfg(feature = "system")]
pub(crate) mod system {
    guacara_api::guatiao::local_providers!(
        id = "guacara-secrets-system",
        version = ::core::env!("CARGO_PKG_VERSION"),
        providers = [guacara_secrets_system::System],
    );
}

#[cfg(feature = "bitwarden")]
pub(crate) mod bitwarden {
    guacara_api::guatiao::local_providers!(
        id = "guacara-secrets-bitwarden",
        version = ::core::env!("CARGO_PKG_VERSION"),
        providers = [guacara_secrets_bitwarden::Bitwarden],
    );
}

#[cfg(feature = "file")]
pub(crate) mod file {
    guacara_api::guatiao::local_providers!(
        id = "guacara-secrets-file",
        version = ::core::env!("CARGO_PKG_VERSION"),
        providers = [guacara_secrets_file::FileStore],
    );
}

#[cfg(feature = "remote")]
pub(crate) mod remote {
    guacara_api::guatiao::local_providers!(
        id = "guacara-secrets-remote",
        version = ::core::env!("CARGO_PKG_VERSION"),
        providers = [guacara_secrets_remote::Remote],
    );
}
