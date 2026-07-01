#!/usr/bin/env bash
# Cross-compile ehash-mobile-core for Android via cargo-ndk, copy .so to jniLibs
set -euo pipefail

# Prerequisite checks
command -v cargo-ndk >/dev/null 2>&1 || { echo "Error: cargo-ndk not installed. Run: cargo install cargo-ndk"; exit 1; }
[ -n "${ANDROID_NDK_HOME:-}" ] || { echo "Error: ANDROID_NDK_HOME not set"; exit 1; }

TARGETS=("aarch64-linux-android" "armv7-linux-androideabi" "x86_64-linux-android")
ABI_MAP=("arm64-v8a" "armeabi-v7a" "x86_64")
JNILIBS="mobile/android/core-lib/src/main/jniLibs"

for i in "${!TARGETS[@]}"; do
    target="${TARGETS[$i]}"
    abi="${ABI_MAP[$i]}"
    echo "Building for $target ($abi)..."
    cargo ndk --target "$target" --platform 26 -- build --release -p ehash-mobile-core
    mkdir -p "$JNILIBS/$abi"
    cp "target/$target/release/libehash_mobile_core.so" "$JNILIBS/$abi/"
done

# UniFFI binding generation (requires uniffi feature to be added in a future phase)
echo "NOTE: UniFFI binding generation skipped — feature not yet enabled."
echo "      Once uniffi is added to ehash-mobile-core, uncomment the command below."
# cargo run -p ehash-mobile-core --features uniffi-bindgen -- generate \
#     --library target/aarch64-linux-android/release/libehash_mobile_core.so \
#     --language kotlin \
#     --out-dir mobile/android/core-lib/src/main/kotlin/

echo "Done. Run ./gradlew assembleDebug from mobile/android/"
