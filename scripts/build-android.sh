#!/usr/bin/env bash
# Cross-compile ehash-mobile-core for Android via cargo-ndk, copy .so to jniLibs
set -euo pipefail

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

echo "Generating UniFFI bindings..."
cargo run -p ehash-mobile-core --features uniffi-bindgen -- generate \
    --library target/aarch64-linux-android/release/libehash_mobile_core.so \
    --language kotlin \
    --out-dir mobile/android/core-lib/src/main/kotlin/

echo "Done. Run ./gradlew assembleDebug from mobile/android/"
