# guacara-secrets-remote-plugin

[![Version](https://img.shields.io/badge/version-planned-lightgrey.svg)](https://github.com/Boriken-Dev/guacara/blob/main/CHANGELOG.md#unreleased)
[![Rust version](https://img.shields.io/badge/rust-1.89%2B-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/Cargo.toml)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Boriken-Dev/guacara/test.yml)](https://github.com/Boriken-Dev/guacara/actions/workflows/test.yml)

The [remote provider](https://github.com/Boriken-Dev/guacara/tree/main/providers/secrets/remote) as a library a host
loads. **It is a `cdylib` and nothing else**: one `providers!` line that exports the Guatiao entry symbol and offers
`Remote` with the id `remote`.

## Features

- One provider of the kind `guacara_secrets`, built from the settings `guacara-secrets-remote` documents.

## Installation

```bash
cargo build -p guacara-secrets-remote-plugin --release
```

It has no Cargo features. Put the library it makes on the host's search path.

## Quick start

A host maps the library with Guatiao's `Registry::load_file` and finds the offer `remote`.

## API overview

| Item | Purpose |
| --- | --- |
| `guatiao_library_entry`, `guatiao_declares` | the symbols Guatiao's loader reads; written by `providers!` |

## Development

```bash
cargo test -p guacara-secrets-remote
```

### Releasing

Nothing is published yet.

## License

[MPL-2.0](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE).
