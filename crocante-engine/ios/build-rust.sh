#!/bin/bash
set -euo pipefail

ios_directory="$(cd "$(dirname "$0")" && pwd)"
engine_directory="$(dirname "$ios_directory")"
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"

if ! command -v cargo >/dev/null 2>&1; then
    echo "error: Cargo is unavailable. Install Rust with rustup before building." >&2
    exit 1
fi

case "${PLATFORM_NAME:?Xcode must supply PLATFORM_NAME}" in
    iphoneos) rust_targets=(aarch64-apple-ios) ;;
    iphonesimulator)
        rust_targets=()
        for architecture in ${ARCHS:?Xcode must supply ARCHS}; do
            case "$architecture" in
                arm64) rust_targets+=(aarch64-apple-ios-sim) ;;
                x86_64) rust_targets+=(x86_64-apple-ios) ;;
                *) echo "error: Unsupported iOS simulator architecture $architecture" >&2; exit 1 ;;
            esac
        done
        ;;
    *) echo "error: This app target supports iOS and iOS Simulator." >&2; exit 1 ;;
esac

profile=debug
cargo_profile=dev
if [[ "${CONFIGURATION:-Debug}" == Release ]]; then
    profile=release
    cargo_profile=release
fi

rust_libraries=()
for rust_target in "${rust_targets[@]}"; do
    if ! rustup target list --installed | /usr/bin/grep -qx "$rust_target"; then
        echo "error: Missing Rust target. Run rustup target add $rust_target" >&2
        exit 1
    fi
    cargo build --locked --manifest-path "$engine_directory/Cargo.toml" \
        --lib --target "$rust_target" --target-dir "$engine_directory/target" \
        --profile "$cargo_profile"
    rust_libraries+=("$engine_directory/target/$rust_target/$profile/libcrocante_engine.a")
done

mkdir -p "${BUILT_PRODUCTS_DIR:?Xcode must supply BUILT_PRODUCTS_DIR}"
if [[ ${#rust_libraries[@]} -eq 1 ]]; then
    cp "${rust_libraries[0]}" "$BUILT_PRODUCTS_DIR/libcrocante_engine.a"
else
    xcrun lipo -create "${rust_libraries[@]}" -output "$BUILT_PRODUCTS_DIR/libcrocante_engine.a"
fi
