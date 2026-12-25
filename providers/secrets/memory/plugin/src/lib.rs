//! `guacara-secrets-memory` as a library a host loads: the Guatiao entry point for its provider, and nothing else.

guacara_api::guatiao::providers!(guacara_secrets_memory::Memory);
