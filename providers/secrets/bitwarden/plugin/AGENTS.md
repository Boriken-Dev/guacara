# `guacara-secrets-bitwarden-plugin` — API header

Header-file-style reference for the `guacara-secrets-bitwarden-plugin` crate. It ships inside the package and is
self-contained. Development documentation lives with the source at <https://github.com/Boriken-Dev/guacara>.

No Cargo features. MSRV 1.89. The crate forbids `unsafe`; it has no Rust items of its own.

A `cdylib` and nothing else. Its one line, `guacara_api::guatiao::providers!(guacara_secrets_bitwarden::Bitwarden)`,
exports `guatiao_library_entry` and `guatiao_declares`. The library offers one provider:

| Id | Kind | Built from |
| --- | --- | --- |
| `bitwarden` | `guacara_secrets` | `guacara_secrets_bitwarden::BitwardenSettings` |

The provider reaches the server through the host's `fetch` (the `guacara_host` kind's generation 1); a host that does
not offer it gets `unavailable` from every call. The library's id and version are this crate's. A provider that is
also linked into a host as a Rust library uses `guacara-secrets-bitwarden` and `local_providers!`, never this crate: a
crate that depends on this one and exports the entry symbol too is a link error.
