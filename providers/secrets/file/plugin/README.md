# guacara-secrets-file-plugin

[![Version](https://img.shields.io/badge/version-planned-lightgrey.svg)](https://github.com/Boriken-Dev/guacara/blob/main/CHANGELOG.md#unreleased)
[![Rust version](https://img.shields.io/badge/rust-1.89%2B-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/Cargo.toml)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Boriken-Dev/guacara/test.yml)](https://github.com/Boriken-Dev/guacara/actions/workflows/test.yml)

The [sealed-file provider](https://github.com/Boriken-Dev/guacara/tree/main/providers/secrets/file) as a library a host
loads. **It is a `cdylib` and nothing else**: one `providers!` line that exports the Guatiao entry symbol and offers
`FileStore` with the id `file` and `Temporary`, the same store kept in memory, with the id `temporary`.

## Features

- Two providers of the kind `guacara_secrets`, each built from the settings `guacara-secrets-file` documents.

## Installation

Build the crate and put the library it makes on the host's search path:

```bash
cargo build -p guacara-secrets-file-plugin --release
```

It has no Cargo features. Nothing depends on this crate except a host's tests, which name it as a dev-dependency
so cargo builds its library beside them.

## Quick start

A host maps the library with Guatiao's `Registry::load_file`, finds the offer `file` or `temporary` among
`registry.offers::<dyn SecretProvider>()` and calls `offer.instantiate(&settings)`.

## API overview

| Item | Purpose |
| --- | --- |
| `guatiao_library_entry`, `guatiao_declares` | the symbols Guatiao's loader reads; written by `providers!` |

## Development

```bash
cargo test -p guacara-secrets-file
```

The provider's tests load this library and run the contract suite through the kind's table.

### Releasing

Nothing is published yet.

## License

[MPL-2.0](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE).
