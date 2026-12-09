#!/usr/bin/env bash
# Builds the vbie-ffi static library for iOS device + simulator (arm64 and
# x86_64, one fat simulator library) and packs it as
# runtimes/flutter/ios/vbie_flutter/Frameworks/VbieFFI.xcframework.
# Flutter builds the simulator app for "arm64 x86_64", and SwiftPM links the
# xcframework for both, so the simulator slice needs both architectures.
set -euo pipefail
cd "$(dirname "$0")/../core"
targets=(aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios)
# Targets go on the toolchain pinned in rust-toolchain.toml; no-op when present.
rustup target add "${targets[@]}"
for t in "${targets[@]}"; do
  cargo build -p vbie-ffi --release --target "$t"
done
sim=target/ios-simulator-universal
mkdir -p "$sim"
lipo -create target/aarch64-apple-ios-sim/release/libvbie_ffi.a \
  target/x86_64-apple-ios/release/libvbie_ffi.a -output "$sim/libvbie_ffi.a"
out=../runtimes/flutter/ios/vbie_flutter/Frameworks/VbieFFI.xcframework
rm -rf "$out"
xcodebuild -create-xcframework \
  -library target/aarch64-apple-ios/release/libvbie_ffi.a \
  -library "$sim/libvbie_ffi.a" \
  -output "$out"
