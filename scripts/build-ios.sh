#!/usr/bin/env bash
# Builds the vbie-ffi static library for iOS device + simulator and packs it as
# runtimes/flutter/ios/Frameworks/VbieFFI.xcframework.
set -euo pipefail
cd "$(dirname "$0")/../core"
targets=(aarch64-apple-ios aarch64-apple-ios-sim)
# Targets go on the toolchain pinned in rust-toolchain.toml; no-op when present.
rustup target add "${targets[@]}"
for t in "${targets[@]}"; do
  cargo build -p vbie-ffi --release --target "$t"
done
out=../runtimes/flutter/ios/Frameworks/VbieFFI.xcframework
rm -rf "$out"
args=()
for t in "${targets[@]}"; do
  args+=(-library "target/$t/release/libvbie_ffi.a")
done
xcodebuild -create-xcframework "${args[@]}" -output "$out"
