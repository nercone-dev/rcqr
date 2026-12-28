#!/bin/sh
# Builds crates/rcqr-ffi for what Xcode builds, as a static library in $RUST_LIBRARY_DIRECTORY.
set -eu

export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
workspace="$SRCROOT/../.."
target_directory="$workspace/target/ios"

# Paths of whoever builds do not belong in the application.
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
sysroot="$(rustc --print sysroot)"
flags="--remap-path-prefix=$(cd "$workspace" && pwd -P)=/rcqr"
flags="$flags$(printf '\037')--remap-path-prefix=$cargo_home=/cargo"
flags="$flags$(printf '\037')--remap-path-prefix=$sysroot=/rust"

set --
for arch in $ARCHS; do
    case "$PLATFORM_NAME-$arch" in
        iphoneos-arm64) target=aarch64-apple-ios ;;
        iphonesimulator-arm64) target=aarch64-apple-ios-sim ;;
        iphonesimulator-x86_64) target=x86_64-apple-ios ;;
        *) echo "error: no Rust target for $PLATFORM_NAME $arch"; exit 1 ;;
    esac
    # Without Xcode's variables, which would make build scripts, too, be built for iOS.
    env -i HOME="$HOME" PATH="$PATH" DEVELOPER_DIR="$DEVELOPER_DIR" ${CARGO_HOME:+CARGO_HOME="$CARGO_HOME"} \
        ${RUSTUP_HOME:+RUSTUP_HOME="$RUSTUP_HOME"} \
        IPHONEOS_DEPLOYMENT_TARGET="$IPHONEOS_DEPLOYMENT_TARGET" CARGO_ENCODED_RUSTFLAGS="$flags" \
        cargo rustc --lib --crate-type staticlib --release --locked -p rcqr-ffi --manifest-path "$workspace/Cargo.toml" \
        --target "$target" --target-dir "$target_directory"
    set -- "$@" "$target_directory/$target/release/librcqr_ffi.a"
done

mkdir -p "$RUST_LIBRARY_DIRECTORY"
xcrun lipo -create "$@" -output "$RUST_LIBRARY_DIRECTORY/librcqr_ffi.a"
