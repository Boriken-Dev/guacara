//! `guacara-secrets-file` as a library a host loads: the Guatiao entry point for its providers, and nothing else.

guacara_api::guatiao::providers!(
    guacara_secrets_file::FileStore,
    guacara_secrets_file::Temporary
);
