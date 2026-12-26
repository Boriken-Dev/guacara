# `guacara-native` — API header

The desktop app's native file. It ships inside the package and is self-contained; development documentation lives with
the source at <https://github.com/Boriken-Dev/guacara>.

MSRV 1.89, edition 2024. A `cdylib` named `guacara_native`, with no Rust API: `src/lib.rs` is

```rust
use guatiao_intake as _;                          // its C surface is linked into the file
guatiao::providers!(guacara_app::AppProvider);    // the entry a registry loads the provider by
```

Depends on `guacara-app`, `guatiao` (features `load`, which brings the registry and the core C surface, and `regex`, so
a form checks a schema's `pattern`) and `guatiao-intake`, all at the revision the workspace pins.

- What it exports: guatiao's C surface (`guatiao_*`), the forms' (`guatiao_intake_*`) and the provider entry of
  `guatiao::providers!`. A registry that loads the file offers one provider, `guacara_app`, of the kind `guacara_app`
  (see `guacara-app`'s header).
- The Dart side finds it by guatiao's asset id (`bundledLibraryPath('guatiao')` in `package:guatiao/ffi.dart`); the
  app's `pubspec.yaml` points guatiao's build hook at this crate through `hooks: user_defines: guatiao: crate:`.
- The guatiao revision here and the guatiao Dart packages the app pins must speak the same C surface: move both
  together.
