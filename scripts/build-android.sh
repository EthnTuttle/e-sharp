#!/usr/bin/env bash
# Cross-compile ehash-mobile-core for Android via cargo-ndk, copy .so to jniLibs
#
# Usage: enter `nix develop .#android` first, then run this script from the repo root.
set -euo pipefail

# Prerequisite checks
command -v cargo-ndk >/dev/null 2>&1 || { echo "Error: cargo-ndk not installed. Enter: nix develop .#android"; exit 1; }
[ -n "${ANDROID_NDK_HOME:-}" ] || { echo "Error: ANDROID_NDK_HOME not set. Enter: nix develop .#android"; exit 1; }

# Default: arm64 only. Pass --all-abis for full set.
if [ "${1:-}" = "--all-abis" ]; then
    TARGETS=("aarch64-linux-android" "armv7-linux-androideabi" "x86_64-linux-android")
    ABI_MAP=("arm64-v8a" "armeabi-v7a" "x86_64")
else
    TARGETS=("aarch64-linux-android")
    ABI_MAP=("arm64-v8a")
fi

JNILIBS="mobile/android/core-lib/src/main/jniLibs"

for i in "${!TARGETS[@]}"; do
    target="${TARGETS[$i]}"
    abi="${ABI_MAP[$i]}"
    echo "Building for $target ($abi)..."
    cargo ndk --target "$target" --platform 26 -- build --release -p ehash-mobile-core
    mkdir -p "$JNILIBS/$abi"
    cp "target/$target/release/libehash_mobile_core.so" "$JNILIBS/$abi/"
done

# Generate UniFFI Kotlin bindings from the compiled .so
echo "Generating UniFFI Kotlin bindings..."
cargo run -p ehash-uniffi-bindgen -- generate \
    --library "target/aarch64-linux-android/release/libehash_mobile_core.so" \
    --language kotlin \
    --out-dir "mobile/android/core-lib/src/main/kotlin/"

echo "Done. Run ./gradlew assembleDebug from mobile/android/"
