# `guacara-secrets-file-plugin` — API header

Header-file-style reference for the `guacara-secrets-file-plugin` crate. It ships inside the package and is
self-contained. Development documentation lives with the source at <https://github.com/Boriken-Dev/guacara>.

No Cargo features. MSRV 1.89. The crate forbids `unsafe`; it has no Rust items of its own.

A `cdylib` and nothing else. Its one line, `guacara_api::guatiao::providers!(guacara_secrets_file::FileStore, guacara_secrets_file::Temporary)`,
exports `guatiao_library_entry` and `guatiao_declares`. The library offers two providers:

| Id | Kind | Built from |
| --- | --- | --- |
| `file` | `guacara_secrets` | `guacara_secrets_file::FileSettings` |
| `temporary` | `guacara_secrets` | `guacara_secrets_file::TemporarySettings` |

The library's id and version are this crate's. A provider that is also linked into a host as a Rust library uses
`guacara-secrets-file` and `local_providers!`, never this crate: a crate that depends on this one and exports the
entry symbol too is a link error.
