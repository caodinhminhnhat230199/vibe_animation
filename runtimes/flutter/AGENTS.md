# vbie_flutter

Flutter runtime: calls the Rust core over `dart:ffi`, decodes its draw list and replays it on a `Canvas`.

## Layers

Dependencies point down only: `api` -> `render`, `bridge`. `render` and `bridge` do not import each other.

- `lib/src/api/` - public widget surface: `VbieView` (ticker + `CustomPaint` in a `RepaintBoundary`), `VbieController`, `VbieSource`.
- `lib/src/render/` - pure Dart: `decoder.dart` (draw list -> `Command`s), `debug_dump.dart` (golden text format), `path_cache.dart`, `replay_painter.dart`.
- `lib/src/bridge/` - `bindings.dart` (hand-written `lookupFunction`s for `core/crates/vbie-ffi/include/vbie.h`) and `NativeInstance` (owns one native instance, copies each draw list out of native memory).
- `lib/vbie_flutter.dart` - barrel; exports `VbieView`, `VbieController`, `VbieSource`, `VbieFit` only.

The draw-list format and the debug text format are shared with Rust and TS; the golden files in `fixtures/golden/` are the contract.

## Native libraries

FFI plugin (`ffiPlugin: true`); the binaries are git-ignored and built from repo root:

- `scripts/build-android.sh` -> `android/src/main/jniLibs/<abi>/libvbie_ffi.so` (needs `cargo-ndk`, `ANDROID_NDK_HOME`). Loaded with `DynamicLibrary.open('libvbie_ffi.so')`.
- `scripts/build-ios.sh` -> `ios/Frameworks/VbieFFI.xcframework` (static lib, device + arm64 simulator). The podspec `-force_load`s it into the plugin framework, so `DynamicLibrary.process()` finds the `vbie_*` symbols.

## Commands

```bash
# repo root: host library for the native tests
(cd core && cargo build -p vbie-ffi --release)

# runtimes/flutter (Flutter pinned by the repo-root .fvmrc)
VBIE_FFI_LIB=$PWD/../../core/target/release/libvbie_ffi.dylib fvm flutter test   # .so on Linux
fvm flutter test            # without VBIE_FFI_LIB the native tests are skipped
fvm dart analyze --fatal-infos
fvm dart format --set-exit-if-changed lib test
```
