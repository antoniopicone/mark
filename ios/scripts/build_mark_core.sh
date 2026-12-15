#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CRATE="$ROOT/crates/mark-core"
IOS_DIR="$ROOT/ios"
GEN_DIR="$IOS_DIR/MarkApp/Generated"
HEADERS_DIR="$IOS_DIR/Frameworks/Headers"
XCFRAMEWORK="$IOS_DIR/Frameworks/MarkCoreFFI.xcframework"
CARGO="${CARGO:-/Users/antonio/.cargo/bin/cargo}"
export PATH="/Users/antonio/.cargo/bin:$PATH"

export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
export IPHONEOS_DEPLOYMENT_TARGET="17.0"

echo "==> Building host dylib for UniFFI metadata extraction"
"$CARGO" build --offline --manifest-path "$CRATE/Cargo.toml" --features uniffi --lib

mkdir -p "$GEN_DIR" "$HEADERS_DIR"
rm -rf "$GEN_DIR"/* "$HEADERS_DIR"/* "$XCFRAMEWORK"

echo "==> Generating Swift bindings via uniffi-bindgen"
(
  cd "$CRATE"
  "$CARGO" run --offline --manifest-path "$CRATE/Cargo.toml" --features cli --bin uniffi-bindgen -- \
    generate \
    --library "$CRATE/target/debug/libmark_core.dylib" \
    --language swift \
    --out-dir "$GEN_DIR"
)

cp "$GEN_DIR/mark_coreFFI.h" "$HEADERS_DIR/mark_coreFFI.h"
cp "$GEN_DIR/mark_coreFFI.modulemap" "$HEADERS_DIR/module.modulemap"
rm -f "$GEN_DIR/mark_coreFFI.h" "$GEN_DIR/mark_coreFFI.modulemap"

echo "==> Building mark-core for aarch64-apple-ios (device)"
SDKROOT="$(xcrun --sdk iphoneos --show-sdk-path)" \
CC_aarch64_apple_ios="$(xcrun --sdk iphoneos --find clang)" \
AR_aarch64_apple_ios="$(xcrun --sdk iphoneos --find ar)" \
"$CARGO" build --offline --manifest-path "$CRATE/Cargo.toml" --features uniffi --release --target aarch64-apple-ios --lib

echo "==> Building mark-core for aarch64-apple-ios-sim (simulator)"
SDKROOT="$(xcrun --sdk iphonesimulator --show-sdk-path)" \
CC_aarch64_apple_ios_sim="$(xcrun --sdk iphonesimulator --find clang)" \
AR_aarch64_apple_ios_sim="$(xcrun --sdk iphonesimulator --find ar)" \
"$CARGO" build --offline --manifest-path "$CRATE/Cargo.toml" --features uniffi --release --target aarch64-apple-ios-sim --lib

echo "==> Creating MarkCoreFFI.xcframework"
xcodebuild -create-xcframework \
  -library "$CRATE/target/aarch64-apple-ios/release/libmark_core.a" \
  -headers "$HEADERS_DIR" \
  -library "$CRATE/target/aarch64-apple-ios-sim/release/libmark_core.a" \
  -headers "$HEADERS_DIR" \
  -output "$XCFRAMEWORK"

echo "==> Done: $XCFRAMEWORK"
ls -la "$GEN_DIR" "$XCFRAMEWORK"
