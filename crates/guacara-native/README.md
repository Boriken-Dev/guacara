# guacara-native

[![Version](https://img.shields.io/badge/version-planned-lightgrey.svg)](https://github.com/Boriken-Dev/guacara/blob/main/CHANGELOG.md#unreleased)
[![Rust version](https://img.shields.io/badge/rust-1.89%2B-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/Cargo.toml)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guacara/blob/main/LICENSE)

**The one native file Guácara's desktop app ships.** A `cdylib` that offers `guacara_app::AppProvider` as a Guatiao
provider and carries the C surfaces of guatiao (values, registry, kinds) and of its forms (`guatiao-intake`), which the
app's Dart packages call.

## Usage

The app's `pubspec.yaml` names this crate for guatiao's build hook, which builds it and bundles the file with the app:

```yaml
hooks:
  user_defines:
    guatiao:
      crate: ../crates/guacara-native
```

To build it alone: `cargo build -p guacara-native --release` (the file is `guacara_native.dll`,
`libguacara_native.so` or `libguacara_native.dylib`).

## License

MPL-2.0.
