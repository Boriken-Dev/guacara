#!/bin/sh
# Builds the `guacara` command with cargo, for each processor type the app is built for, and puts it in the bundle as
# Contents/MacOS/bin/guacara, whose folder's own program has the same name. The app tells browsers and agents to start this
# one. A build phase of Runner: it runs before Xcode signs the bundle.
set -eu

# A build started from the Dock has no ~/.cargo/bin on its PATH.
PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
if ! command -v cargo >/dev/null; then
  echo "error: cargo was not found: install Rust with rustup (https://rustup.rs)" >&2
  exit 1
fi

workspace="$PROJECT_DIR/../.."
case "$CONFIGURATION" in
  Debug) profile=dev folder=debug ;;
  *) profile=release folder=release ;;
esac

# From here on "$@" is the command as built for each processor type.
set --
for arch in $ARCHS; do
  case "$arch" in
    arm64) triple=aarch64-apple-darwin ;;
    *) triple="$arch-apple-darwin" ;;
  esac
  # Always asked: cargo knows whether anything changed.
  cargo build --locked --package guacara-cli --bin guacara --profile "$profile" --target "$triple" \
    --manifest-path "$workspace/Cargo.toml" --target-dir "$workspace/target"
  set -- "$@" "$workspace/target/$triple/$folder/guacara"
done

bin="$TARGET_BUILD_DIR/$EXECUTABLE_FOLDER_PATH/bin"
mkdir -p "$bin"
lipo -create "$@" -output "$bin/guacara"

# Xcode signs the bundle, and wants every program in it signed already.
if [ "${CODE_SIGNING_ALLOWED:-YES}" = YES ]; then
  runtime=
  [ "${ENABLE_HARDENED_RUNTIME:-NO}" = YES ] && runtime="--options=runtime"
  codesign --force --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" $runtime "$bin/guacara"
fi
