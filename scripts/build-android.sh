#!/usr/bin/env bash
# Builds libvbie_ffi.so for the Flutter plugin. Needs cargo-ndk and ANDROID_NDK_HOME.
set -euo pipefail
cd "$(dirname "$0")/../core"
# Targets go on the toolchain pinned in rust-toolchain.toml; no-op when present.
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 \
  -o ../runtimes/flutter/android/src/main/jniLibs build -p vbie-ffi --release
