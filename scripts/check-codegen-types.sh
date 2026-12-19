#!/usr/bin/env bash
# Compile generated wrappers and run them against the real Flutter runtime.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
flutter_root="$root/runtimes/flutter"
mkdir -p "$flutter_root/.dart_tool"
scratch=$(mktemp -d "$flutter_root/.dart_tool/codegen-types.XXXXXX")
trap 'rm -r -- "$scratch"' EXIT

for fixture in button components-vm; do
    for lang in ts dart; do
        output="$scratch/$fixture.ts"
        if [[ "$lang" == dart ]]; then
            output="$scratch/$fixture.g.dart"
        fi
        (cd core && cargo run --quiet -p vbie-cli -- \
            codegen-types "$root/fixtures/$fixture.vbie.json" --lang "$lang" --out "$output")
    done
done

pnpm exec tsc --noEmit --strict --target ES2022 "$scratch/button.ts" "$scratch/components-vm.ts"
cp scripts/testdata/codegen_runtime_test.dart "$scratch/"
if [[ -z "${VBIE_FFI_LIB:-}" ]]; then
    (cd core && cargo build --quiet -p vbie-ffi)
    target_dir=$(cd core && cargo metadata --format-version=1 --no-deps |
        python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
    case "$(uname -s)" in
        Darwin) export VBIE_FFI_LIB="$target_dir/debug/libvbie_ffi.dylib" ;;
        Linux) export VBIE_FFI_LIB="$target_dir/debug/libvbie_ffi.so" ;;
        *) echo "Set VBIE_FFI_LIB to the path of the native runtime library." >&2; exit 1 ;;
    esac
fi

cd "$flutter_root"
fvm flutter pub get
fvm dart analyze --fatal-infos "$scratch/codegen_runtime_test.dart"
fvm flutter test --no-pub "$scratch/codegen_runtime_test.dart"
