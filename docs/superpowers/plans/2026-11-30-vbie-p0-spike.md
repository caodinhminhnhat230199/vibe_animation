# vbie P0 — Spike kỹ thuật: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Một file animation (`bounce.vbie.json`: một hình chữ nhật di chuyển và xoay theo keyframe) chạy giống nhau trên React (WASM) và Flutter iOS/Android (FFI). Đo fps thật, và dựng sẵn khung repo, CI, `AGENTS.md`, ADR cho các giai đoạn sau.

**Architecture:** Core Rust tính toàn bộ animation và xuất **draw list** (buffer byte little-endian). Web và Flutter chỉ giải mã buffer rồi vẽ lại lên canvas của mình. Mỗi frame chỉ gọi core một lần cho draw list. Layer trong core, từ dưới lên: `vbie-draw` và `vbie-format` (không phụ thuộc nhau) → `vbie-runtime` → adapter `vbie-ffi`, `vbie-wasm`.

**Tech Stack:** Rust (edition 2024, `serde`, `serde_json`, `thiserror`, `wasm-bindgen`, `cbindgen`), TypeScript + Vite + Vitest + pnpm, React 18, Flutter 3.47.2 (FVM) với `dart:ffi`, GitHub Actions, `cargo-llvm-cov`, `cargo-ndk`, `wasm-pack`.

**Spec:** `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html` (bản nháp 3, đã duyệt). Các mục được nhắc tới: 4 (Core), 5 (vòng đời frame), 6 (draw list), 9 (API chung), 10 (tích hợp), 14 (test), 16 (kiến trúc code + quy trình PR), 17 (cấu trúc repo), 19 (roadmap P0).

## Global Constraints

- Tên: file `.vbie` / `.vbie.json`; crate `vbie-*`; npm `@vbie/web`, `@vbie/react`; Dart package `vbie_flutter`.
- Format P0 là bản spike, ghi `"version": {"major": 0, "minor": 1}`; **chưa đóng băng**, P1 được phép đổi.
- `#![forbid(unsafe_code)]` ở mọi crate trừ `vbie-ffi`; mỗi khối `unsafe` trong `vbie-ffi` có comment `// SAFETY:`.
- Không để panic vượt qua ranh giới FFI: mọi hàm `extern "C"` bọc `std::panic::catch_unwind`.
- Lỗi trong core dùng enum `thiserror`; không `unwrap()`/`expect()` ngoài test.
- Phụ thuộc chỉ đi xuống: `vbie-runtime` → `vbie-draw`, `vbie-format`; `vbie-ffi`/`vbie-wasm` → `vbie-runtime`. `vbie-draw` và `vbie-format` không phụ thuộc nhau.
- Lint không cảnh báo: `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `eslint`, `tsc --noEmit`, `dart analyze --fatal-infos`.
- Coverage dòng của core (`vbie-draw`, `vbie-format`, `vbie-runtime`) tối thiểu 90%.
- Một khái niệm một module; file vượt khoảng 400 dòng thì tách.
- Draw list: little-endian, không padding; mỗi frame một lần gọi FFI/WASM để lấy draw list.
- Mỗi PR tối đa khoảng 400 dòng thay đổi, không tính code sinh tự động và file golden.
- Toolchain: Rust stable ghim trong `rust-toolchain.toml` (bản stable hiện hành lúc làm, tối thiểu 1.85), Node 24, pnpm 10, Flutter 3.47.2 qua `.fvmrc`.

## Draw list P0 (hợp đồng chung cho mọi task)

Buffer là chuỗi lệnh liên tiếp, mỗi lệnh bắt đầu bằng 1 byte opcode; đọc cho tới hết buffer.

| Opcode | Giá trị | Payload (theo thứ tự) |
|---|---|---|
| `DEFINE_PATH` | `0x01` | `pathId u32`, `verbCount u32`, `verbs u8[verbCount]`, `pointCount u32`, `points f32[pointCount*2]` (x, y xen kẽ) |
| `SAVE` | `0x02` | — |
| `RESTORE` | `0x03` | — |
| `TRANSFORM` | `0x04` | `a b c d tx ty` (6 × `f32`); ma trận `[a c tx; b d ty]`, nhân vào ma trận hiện tại |
| `FILL_SOLID` | `0x05` | `pathId u32`, `color u32` (ARGB), `fillRule u8` (0 = nonZero, 1 = evenOdd) |

Verb: `0 = MOVE` (1 điểm), `1 = LINE` (1 điểm), `2 = CUBIC` (3 điểm), `3 = CLOSE` (0 điểm).

`DEFINE_PATH` của một path chỉ xuất ở draw list đầu tiên của instance, hoặc ở lần đầu sau `invalidate_paths()`.

**Định dạng debug** (dùng chung cho golden test ở Rust, TS, Dart): mỗi lệnh một dòng, kết thúc bằng `\n`; số thực in 3 chữ số thập phân; giá trị có trị tuyệt đối nhỏ hơn 0.0005 in là `0.000`; màu in `0x` + 8 chữ số hex thường.

```
DEFINE_PATH 1 M -50.000 -25.000 L 50.000 -25.000 L 50.000 25.000 L -50.000 25.000 Z
SAVE
TRANSFORM 1.000 0.000 0.000 1.000 100.000 40.000
FILL_SOLID 1 0xff3b5bdb nonzero
RESTORE
```

Verb in là `M x y`, `L x y`, `C x1 y1 x2 y2 x y`, `Z`. Fill rule in là `nonzero` / `evenodd`.

## JSON P0 (`.vbie.json`)

Danh sách object phẳng, theo mục 3 của spec. P0 chỉ hỗ trợ các type dưới đây; type khác trả về lỗi `UnsupportedType`.

| type | Trường | Ghi chú |
|---|---|---|
| `Artboard` | `id`, `name`, `width`, `height` | |
| `Shape` | `id`, `parentId` (Artboard), `name`, `x`, `y`, `rotation` (radian), `scaleX`, `scaleY` | Mặc định `rotation = 0`, `scaleX = scaleY = 1` |
| `Rect` | `id`, `parentId` (Shape), `width`, `height` | Tâm ở gốc toạ độ của Shape |
| `Fill` | `id`, `parentId` (Shape), `fillRule?` (`"nonzero"`, `"evenodd"`) | |
| `SolidColor` | `id`, `parentId` (Fill), `color` (`"#RRGGBB"` hoặc `"#AARRGGBB"`) | |
| `Animation` | `id`, `name`, `duration` (giây), `loop` (`"oneShot"`, `"loop"`, `"pingPong"`) | |
| `KeyedProperty` | `id`, `parentId` (Animation), `objectId` (Shape), `property` (`"x"`, `"y"`, `"rotation"`, `"scaleX"`, `"scaleY"`) | |
| `Keyframe` | `id`, `parentId` (KeyedProperty), `time`, `value`, `interp?` (id của `CubicInterpolator`; không có = linear) | `interp` áp cho đoạn bắt đầu từ keyframe này |
| `CubicInterpolator` | `id`, `x1`, `y1`, `x2`, `y2` | |

Header: `"format": "vbie"`, `"version": {"major": 0, "minor": 1}`.

## Review Focus

1. **`dt` bất thường:** app quay lại từ background với `dt = 5s`, hoặc `dt` âm/NaN. Mong đợi: `loop`/`pingPong` quay vòng đúng vị trí, `oneShot` dừng ở cuối, `dt` âm/NaN/vô cùng coi như 0. (Test ở Task 3.)
2. **View kích thước 0** (canvas chưa layout, 0×0) hoặc artboard 0×0. Mong đợi: draw list rỗng, không NaN trong `TRANSFORM`. (Test ở Task 4.)
3. **JSON hỏng hoặc độc hại:** `parentId` trỏ tới object không tồn tại, vòng lặp cha–con, trùng `id`, số vô cùng, file 50MB. Mong đợi: lỗi có kiểu, không panic. (Test ở Task 2.)
4. **Keyframe lạ:** chỉ một keyframe, keyframe không sắp xếp theo thời gian, `duration = 0`, thời điểm vượt keyframe cuối. Mong đợi: giữ giá trị keyframe gần nhất, không chia cho 0. (Test ở Task 3.)
5. **Platform mất cache path** (Flutter hot reload, canvas web bị tạo lại). Mong đợi: sau `invalidate_paths()`, draw list kế tiếp gửi lại đủ `DEFINE_PATH`. (Test ở Task 4 và Task 8.)

---

## File Structure

```
vbie/
├── AGENTS.md                         # bản đồ repo, quy ước, lệnh build/test (Task 1)
├── CLAUDE.md                         # symlink → AGENTS.md
├── rust-toolchain.toml  .fvmrc  .gitignore  package.json  pnpm-workspace.yaml
├── docs/adr/0001-shared-rust-core-and-draw-list.md       (Task 1)
├── docs/adr/0002-p0-spike-results.md                     (Task 10)
├── core/
│   ├── Cargo.toml                    # workspace
│   ├── AGENTS.md
│   └── crates/
│       ├── vbie-draw/src/{lib.rs, mat2d.rs, path.rs, encoder.rs, decoder.rs, debug.rs}
│       ├── vbie-format/src/{lib.rs, document.rs, object.rs, color.rs, validate.rs, error.rs}
│       ├── vbie-runtime/src/{lib.rs, error.rs, fit.rs, file.rs, instance.rs,
│       │                     model/{mod.rs, artboard.rs, shape.rs},
│       │                     animation/{mod.rs, interpolator.rs, keyed.rs, player.rs}}
│       │                tests/golden.rs
│       ├── vbie-ffi/{src/lib.rs, cbindgen.toml, include/vbie.h}
│       └── vbie-wasm/src/lib.rs
├── fixtures/bounce.vbie.json
├── fixtures/golden/bounce/t{0000,0250,0500,1000}.{bin,txt}
├── runtimes/
│   ├── web/      (@vbie/web)    src/{index.ts, api/player.ts, player/loop.ts, render/decode.ts, render/replay.ts, bridge/wasm.ts}
│   ├── react/    (@vbie/react)  src/{index.ts, VbiePlayer.tsx}
│   └── flutter/  (vbie_flutter) lib/{vbie_flutter.dart, src/api/…, src/render/…, src/bridge/…}, android/, ios/
├── examples/web-gallery/  examples/flutter-gallery/
├── scripts/{build-wasm.sh, build-android.sh, build-ios.sh}
└── .github/workflows/ci.yml
```

---

### Task 0: Cài toolchain (một lần, trên máy dev và CI)

Máy hiện chưa có Rust. Task này không có code, chỉ để các task sau chạy được.

- [ ] **Step 1:** Cài rustup bằng `brew install rustup`, chạy `rustup-init -y`, rồi `rustup target add wasm32-unknown-unknown aarch64-linux-android armv7-linux-androideabi x86_64-linux-android aarch64-apple-ios aarch64-apple-ios-sim`.
- [ ] **Step 2:** Chạy `cargo install wasm-pack cargo-ndk cbindgen cargo-llvm-cov` và `rustup component add llvm-tools-preview`.
- [ ] **Step 3:** Kiểm tra: `cargo --version && wasm-pack --version && cargo ndk --version && cbindgen --version` phải in ra version, không lỗi. Android NDK phải có qua Android Studio (`$ANDROID_NDK_HOME` đã set).

---

### Task 1: Khung repo + `vbie-draw` (ma trận, path, encoder, decoder, debug)

**Files:**
- Create: `AGENTS.md`, `CLAUDE.md` (symlink), `rust-toolchain.toml`, `.gitignore`, `docs/adr/0001-shared-rust-core-and-draw-list.md`
- Create: `core/Cargo.toml`, `core/AGENTS.md`, `core/crates/vbie-draw/{Cargo.toml, src/*.rs}`
- Create: `.github/workflows/ci.yml` (job `rust`)
- Test: `core/crates/vbie-draw/src/*.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Produces:
  - `pub struct Mat2D(pub [f32; 6])` (thứ tự `a b c d tx ty`); `Mat2D::IDENTITY`; `Mat2D::from_trs(x: f32, y: f32, rotation: f32, scale_x: f32, scale_y: f32) -> Mat2D` (translate · rotate · scale); `impl Mul for Mat2D`.
  - `#[repr(u8)] pub enum Verb { Move = 0, Line = 1, Cubic = 2, Close = 3 }`; `pub struct Path { pub verbs: Vec<Verb>, pub points: Vec<[f32; 2]> }`; `Path::rect(width: f32, height: f32) -> Path` (tâm ở gốc, thứ tự MOVE trên-trái, LINE trên-phải, LINE dưới-phải, LINE dưới-trái, CLOSE).
  - `#[repr(u8)] pub enum FillRule { NonZero = 0, EvenOdd = 1 }`.
  - `pub struct Encoder`: `new()`, `clear(&mut self)`, `as_bytes(&self) -> &[u8]`, `define_path(&mut self, id: u32, path: &Path)`, `save(&mut self)`, `restore(&mut self)`, `transform(&mut self, m: Mat2D)`, `fill_solid(&mut self, path_id: u32, argb: u32, rule: FillRule)`.
  - `pub enum Command { DefinePath { id: u32, path: Path }, Save, Restore, Transform(Mat2D), FillSolid { path_id: u32, argb: u32, rule: FillRule } }`; `pub fn decode(bytes: &[u8]) -> Result<Vec<Command>, DecodeError>`; `DecodeError::{UnknownOpcode { offset: usize, opcode: u8 }, Truncated { offset: usize }, UnknownVerb { offset: usize, verb: u8 }}`.
  - `pub fn debug_dump(commands: &[Command]) -> String` theo "Định dạng debug" ở trên.

- [ ] **Step 1: Khung repo.** Tạo workspace `core/Cargo.toml` (`resolver = "3"`, `[workspace.lints.rust] unsafe_code = "forbid"`, `[workspace.lints.clippy] unwrap_used = "deny"`, `expect_used = "deny"`), cùng `core/clippy.toml` với `allow-unwrap-in-tests = true` và `allow-expect-in-tests = true`. Mọi crate dùng `[lints] workspace = true`, trừ `vbie-ffi` (Task 5): Cargo không cho override một phần lint kế thừa, nên crate này tự khai báo `[lints]` riêng với `unsafe_code = "deny"`, các lint clippy giống workspace, và `#[allow(unsafe_code)]` cục bộ. `rust-toolchain.toml` ghim stable + `rustfmt`, `clippy`. `.gitignore` gồm `target/`, `node_modules/`, `dist/`, `runtimes/web/src/wasm/`, `.dart_tool/`, `build/`, `*.so`, `*.xcframework`.
- [ ] **Step 2: `AGENTS.md` gốc và ADR-0001.**
  - `AGENTS.md` gốc: mục tiêu repo; bản đồ thư mục; luật layer (copy từ Global Constraints); lệnh build/test của từng phần; checklist review PR (theo mục 16 spec); dòng "Đọc ADR trong `docs/adr/` trước khi đổi thiết kế".
  - ADR-0001 ghi quyết định: core Rust dùng chung, draw list là hợp đồng, format P0 chưa đóng băng.
  - `core/AGENTS.md`: thứ tự layer và trách nhiệm của từng crate.
- [ ] **Step 3: Viết test thất bại** trong `mat2d.rs`, `path.rs`, `encoder.rs`, `decoder.rs`, `debug.rs`:
  - `from_trs_translate_only`: `Mat2D::from_trs(10.0, 20.0, 0.0, 1.0, 1.0).0 == [1.0, 0.0, 0.0, 1.0, 10.0, 20.0]`.
  - `from_trs_rotate_quarter`: `from_trs(0, 0, FRAC_PI_2, 1, 1)` cho `a ≈ 0`, `b ≈ 1`, `c ≈ -1`, `d ≈ 0` (sai số 1e-6).
  - `mul_identity`: `m * Mat2D::IDENTITY == m`.
  - `rect_path_points`: `Path::rect(100.0, 50.0).points == [[-50.,-25.],[50.,-25.],[50.,25.],[-50.,25.]]`, verbs `[Move, Line, Line, Line, Close]`.
  - `encode_decode_roundtrip`: encode đủ 5 loại lệnh, `decode` ra đúng thứ tự và giá trị.
  - `encode_bytes_exact`: `save(); fill_solid(7, 0xff3b5bdb, NonZero)` cho đúng byte `[0x02, 0x05, 7,0,0,0, 0xdb,0x5b,0x3b,0xff, 0x00]`.
  - `decode_truncated`: cắt bớt byte cuối của một `TRANSFORM` thì trả về `DecodeError::Truncated`.
  - `decode_unknown_opcode`: `[0x7f]` thì trả về `UnknownOpcode { offset: 0, opcode: 0x7f }`.
  - `debug_dump_sample`: các lệnh ví dụ ở mục "Định dạng debug" cho đúng chuỗi mẫu; `-0.0` in là `0.000`.
- [ ] **Step 4:** Chạy `cargo test -p vbie-draw` (trong `core/`). Kỳ vọng: FAIL vì chưa có hiện thực.
- [ ] **Step 5:** Hiện thực các interface ở trên. `decode` đọc bằng `u32::from_le_bytes` / `f32::from_le_bytes` qua một cursor, kiểm tra độ dài trước mỗi lần đọc.
- [ ] **Step 6:** Chạy `cargo test -p vbie-draw && cargo clippy --all-targets -- -D warnings && cargo fmt --check`. Kỳ vọng: PASS, không cảnh báo.
- [ ] **Step 7: CI job `rust`** (ubuntu-latest) gồm fmt, clippy, test, và `cargo llvm-cov --package vbie-draw --fail-under-lines 90`. Task 2–4 sẽ thêm package của mình vào lệnh coverage này.
- [ ] **Step 8: Commit** `feat(core): add vbie-draw encoder/decoder and repo skeleton`.

---

### Task 2: `vbie-format` — đọc và kiểm tra JSON P0

**Files:**
- Create: `core/crates/vbie-format/{Cargo.toml, src/lib.rs, src/document.rs, src/object.rs, src/color.rs, src/validate.rs, src/error.rs}`
- Create: `fixtures/bounce.vbie.json`
- Test: unit test trong từng module + `core/crates/vbie-format/tests/parse_fixture.rs`

**Interfaces:**
- Produces:
  - `pub struct Version { pub major: u16, pub minor: u16 }`; `pub const SUPPORTED: Version = Version { major: 0, minor: 1 }`.
  - `pub struct Document { pub version: Version, pub objects: Vec<Object> }`.
  - `pub enum Object { Artboard(ArtboardObj), Shape(ShapeObj), Rect(RectObj), Fill(FillObj), SolidColor(SolidColorObj), Animation(AnimationObj), KeyedProperty(KeyedPropertyObj), Keyframe(KeyframeObj), CubicInterpolator(CubicObj) }`. Mỗi struct `*Obj` mang đúng các trường ở bảng "JSON P0", kèm `id: u32` và `parent_id: Option<u32>` khi có. Enum `LoopMode { OneShot, Loop, PingPong }`, `PropertyKey { X, Y, Rotation, ScaleX, ScaleY }`, `FillRuleObj { NonZero, EvenOdd }`.
  - `pub fn parse_json(bytes: &[u8]) -> Result<Document, FormatError>`. Hàm này parse xong thì gọi luôn `validate`, nên `Document` trả về luôn hợp lệ.
  - `pub fn parse_color(s: &str) -> Result<u32, FormatError>` trả về ARGB; `#RRGGBB` mặc định alpha `0xff`.
  - `FormatError::{Json(String), WrongFormat, UnsupportedVersion(Version), UnsupportedType { id: u32, type_name: String }, DuplicateId(u32), MissingParent { id: u32, parent_id: u32 }, WrongParentType { id: u32, expected: &'static str }, ParentCycle(u32), InvalidNumber { id: u32, field: &'static str }, InvalidColor(String), TooLarge { bytes: usize }, TooManyObjects(usize)}`.
- Giới hạn: tối đa 16 MiB đầu vào và 100 000 object.

- [ ] **Step 1: Viết `fixtures/bounce.vbie.json`.**
  - Artboard `"Main"` 200×200; Shape `"Box"` ở `x = 100`, `y = 40`; Rect 100×50; Fill; SolidColor `#3B5BDB`.
  - Animation `"Bounce"`: `duration = 1.0`, `loop = "pingPong"`.
  - `KeyedProperty y`: keyframe `t = 0` giá trị `40` dùng cubic `(0.42, 0, 0.58, 1)`; keyframe `t = 1` giá trị `160`.
  - `KeyedProperty rotation`: keyframe `t = 0` giá trị `0` (linear); keyframe `t = 1` giá trị `3.14159265`.
- [ ] **Step 2: Viết test thất bại:**
  - `parses_bounce_fixture`: 1 Artboard, 2 KeyedProperty, 4 Keyframe.
  - `color_rrggbb` (`"#3B5BDB"` cho `0xff3b5bdb`), `color_aarrggbb`, `color_invalid` (`"blue"` trả về `InvalidColor`).
  - `rejects_wrong_format` (`"format": "lottie"`), `rejects_major_1` (trả về `UnsupportedVersion`).
  - `rejects_unknown_type` (`"type": "Bone"` trả về `UnsupportedType`).
  - `rejects_duplicate_id`, `rejects_missing_parent`.
  - `rejects_parent_cycle`: Shape A có cha là B, B có cha là A, trả về `ParentCycle`.
  - `rejects_wrong_parent_type`: Rect có cha là Artboard.
  - `rejects_non_finite`: `"x": 1e999` bị serde đọc thành vô cùng, trả về `InvalidNumber`.
  - `rejects_too_large`: 16 MiB + 1 byte trả về `TooLarge`, không parse.
  - `garbage_never_panics`: 1 000 chuỗi byte ngẫu nhiên từ một seed cố định (LCG tự viết, không thêm dependency) đều trả về `Err`, không panic.
- [ ] **Step 3:** Chạy `cargo test -p vbie-format`. Kỳ vọng: FAIL.
- [ ] **Step 4:** Hiện thực.
  - Dùng `serde` với `#[serde(tag = "type")]` cho `Object` và `rename_all = "camelCase"`.
  - Type lạ: deserialize trước sang `serde_json::Value` để lấy `id` và `type`, rồi mới chuyển sang enum, để trả được lỗi `UnsupportedType` có `id`.
  - `validate.rs` kiểm tra id trùng, cha tồn tại, kiểu cha đúng, vòng lặp (đi ngược chuỗi cha với giới hạn bằng số object), số hữu hạn.
- [ ] **Step 5:** Chạy `cargo test -p vbie-format` và clippy. Kỳ vọng: PASS. Thêm `vbie-format` vào lệnh coverage trong CI.
- [ ] **Step 6: Commit** `feat(core): add vbie-format JSON parser and validation`.

---

### Task 3: `vbie-runtime` — interpolator, sample keyframe, chế độ lặp

**Files:**
- Create: `core/crates/vbie-runtime/{Cargo.toml, src/lib.rs, src/error.rs, src/animation/{mod.rs, interpolator.rs, keyed.rs, player.rs}}`
- Test: unit test trong từng module

**Interfaces:**
- Consumes: `vbie_format::{LoopMode, PropertyKey}`.
- Produces:
  - `pub trait Interpolator { fn transform(&self, t: f32) -> f32; }` (t thuộc [0, 1]); `pub struct Linear`; `pub struct Hold` (luôn trả về 0); `pub struct CubicBezier { x1: f32, y1: f32, x2: f32, y2: f32 }` với `CubicBezier::new(x1, y1, x2, y2) -> CubicBezier` (kẹp `x1`, `x2` vào [0, 1]).
  - `pub struct Keyframe { pub time: f32, pub value: f32, pub interp: Option<Arc<dyn Interpolator + Send + Sync>> }`. Phải là `Arc` + `Send + Sync`, vì `File` được dùng chung qua `Arc<File>`; dùng `Rc` thì clippy `arc_with_non_send_sync` sẽ chặn. `pub struct KeyedProperty { pub object_index: usize, pub property: PropertyKey, pub keyframes: Vec<Keyframe> }` (sắp xếp theo `time` khi dựng); `KeyedProperty::sample(&self, time: f32) -> f32`.
  - `pub struct AnimationPlayer { duration: f32, loop_mode: LoopMode, time: f32, direction: f32 }`; `AnimationPlayer::new(duration: f32, loop_mode: LoopMode)`; `advance(&mut self, dt: f32) -> bool` (trả về `true` nếu `time` thay đổi); `time(&self) -> f32`.

- [ ] **Step 1: Viết test thất bại:**
  - `linear_identity`: `Linear.transform(0.3) == 0.3`.
  - `cubic_linear_equivalent`: `CubicBezier::new(0., 0., 1., 1.)` lệch không quá 1e-4 so với linear tại 0.1, 0.5, 0.9.
  - `cubic_ease_in_out_symmetric`: với `(0.42, 0, 0.58, 1)`, `f(0.5) ≈ 0.5`, `f(0.25) + f(0.75) ≈ 1`, `f(0.25) < 0.25` (sai số 1e-4).
  - `cubic_endpoints`: `f(0) == 0`, `f(1) == 1` với mọi tham số hợp lệ.
  - `sample_between`: keyframe (0 → 40, linear), (1 → 160) thì `sample(0.5) == 100`.
  - `sample_before_first` / `sample_after_last` trả về giá trị keyframe đầu / cuối.
  - `sample_single_keyframe`: luôn trả về giá trị của keyframe đó.
  - `sample_unsorted_input`: keyframe đưa vào theo thứ tự ngược vẫn cho kết quả như đã sắp xếp.
  - `sample_same_time`: hai keyframe cùng `time` thì không NaN, trả về giá trị keyframe sau.
  - `oneshot_clamps`: `duration = 1`, `advance(5.0)` cho `time == 1`; `advance` lần nữa trả về `false`.
  - `loop_wraps_large_dt`: `duration = 1`, `advance(5.25)` cho `time ≈ 0.25`.
  - `pingpong_reflects`: `advance(1.25)` cho `time ≈ 0.75`; tiếp `advance(1.0)` cho `time ≈ 0.25`.
  - `bad_dt_ignored`: `advance(-1.0)`, `advance(f32::NAN)`, `advance(f32::INFINITY)` đều trả về `false` và `time` không đổi.
  - `zero_duration`: `duration = 0` với mọi loop mode thì `time == 0`, không NaN, `advance` trả về `false`.
- [ ] **Step 2:** Chạy `cargo test -p vbie-runtime`. Kỳ vọng: FAIL.
- [ ] **Step 3:** Hiện thực. `CubicBezier::transform`: giải `x(s) = t` bằng Newton–Raphson 8 vòng; nếu đạo hàm nhỏ hơn 1e-6 thì chuyển sang bisection tối đa 20 vòng với sai số 1e-6; rồi trả về `y(s)`. Hàm sample tìm cặp keyframe bao quanh bằng `partition_point`.
- [ ] **Step 4:** Chạy `cargo test -p vbie-runtime` và clippy. Kỳ vọng: PASS.
- [ ] **Step 5: Commit** `feat(core): add keyframe interpolation and animation player`.

---

### Task 4: `vbie-runtime` — File, Instance, fit, xuất draw list + golden

**Files:**
- Create: `core/crates/vbie-runtime/src/{file.rs, instance.rs, fit.rs, model/mod.rs, model/artboard.rs, model/shape.rs}`
- Create: `core/crates/vbie-runtime/tests/golden.rs`, `fixtures/golden/bounce/t{0000,0250,0500,1000}.{bin,txt}` (sinh ra từ test)
- Test: unit test + `tests/golden.rs`

**Interfaces:**
- Consumes: `vbie_format::{parse_json, Document}`; `vbie_draw::{Encoder, Path, Mat2D, FillRule}`; các kiểu animation ở Task 3.
- Produces:
  - `pub struct File` (bất biến, dùng chung qua `Arc<File>`); `File::from_json(bytes: &[u8]) -> Result<File, RuntimeError>`; `File::artboard_names(&self) -> Vec<&str>`.
  - `#[repr(u32)] pub enum Fit { Contain = 0, Cover = 1, Fill = 2 }`; `pub struct Viewport { pub width: f32, pub height: f32, pub fit: Fit }`; `pub fn fit_matrix(artboard_w: f32, artboard_h: f32, view: Viewport) -> Option<Mat2D>` (căn giữa; trả về `None` khi một trong hai kích thước ≤ 0 hoặc không hữu hạn).
  - `pub struct Instance`; `Instance::new(file: Arc<File>, artboard: Option<&str>, state_machine: Option<&str>) -> Result<Instance, RuntimeError>`. `None` nghĩa là artboard đầu tiên và animation đầu tiên của nó; `state_machine` là `Some` thì trả về `RuntimeError::NotSupported("state machine")` ở P0.
  - `Instance::advance(&mut self, dt: f32) -> bool`; `Instance::draw(&mut self, view: Viewport, out: &mut Encoder)` (gọi `out.clear()` trước); `Instance::invalidate_paths(&mut self)`.
  - `RuntimeError::{Format(FormatError), ArtboardNotFound(String), NoArtboard, NotSupported(&'static str)}`.
- Thứ tự lệnh mỗi frame: các `DEFINE_PATH` chưa gửi → `SAVE` → `TRANSFORM(fit)` → với mỗi Shape theo thứ tự trong file: `SAVE`, `TRANSFORM(from_trs của shape)`, một `FILL_SOLID` cho mỗi Fill, `RESTORE` → `RESTORE`. Path id bắt đầu từ 1 theo thứ tự Rect trong file.

- [ ] **Step 1: Viết test thất bại:**
  - `fit_contain_square_in_wide`: artboard 200×200, view 400×200, Contain cho ma trận scale 1, tx 100, ty 0.
  - `fit_cover`, `fit_fill` (Fill cho scale x 2, y 1).
  - `fit_zero_view_none`: view 0×0 trả về `None`; artboard 0×0 trả về `None`.
  - `first_draw_defines_paths_then_not`: lần `draw` đầu có 1 `DEFINE_PATH`, lần thứ hai không có.
  - `invalidate_resends_paths`: sau `invalidate_paths()`, lần `draw` kế tiếp có lại `DEFINE_PATH`.
  - `zero_view_draws_nothing`: view 0×0 cho buffer rỗng, nhưng path vẫn tính là chưa gửi.
  - `state_machine_not_supported`; `artboard_not_found("Nope")`.
  - `advance_moves_box`: sau `advance(0.5)`, `TRANSFORM` của shape có `ty ≈ 100`.
- [ ] **Step 2: Golden test** (`tests/golden.rs`): với mỗi thời điểm 0, 0.25, 0.5, 1.0, tạo instance mới, `advance(t)`, `draw` với view 200×200 Contain. So sánh `debug_dump(decode(bytes))` với `t{ms:04}.txt` và bytes với `t{ms:04}.bin`. Khi `VBIE_UPDATE_GOLDEN=1` thì ghi file thay vì so sánh.
- [ ] **Step 3:** Chạy `cargo test -p vbie-runtime`. Kỳ vọng: FAIL.
- [ ] **Step 4:** Hiện thực. `File::from_json` dựng model trong arena (`Vec<ShapeDef>`, truy cập bằng chỉ số), map `objectId` sang chỉ số. `Instance` giữ bản sao giá trị thuộc tính của từng shape, một `AnimationPlayer`, `paths_sent: bool`.
- [ ] **Step 5:** Chạy `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden` một lần. Mở `t0500.txt` kiểm tra bằng mắt: `TRANSFORM` của shape có `ty = 100.000` và rotation khoảng π/2 (a ≈ 0, b ≈ 1). Sau đó chạy lại không có biến môi trường. Kỳ vọng: PASS.
- [ ] **Step 6:** Coverage: `cargo llvm-cov --package vbie-draw --package vbie-format --package vbie-runtime --fail-under-lines 90`. Kỳ vọng: PASS. Cập nhật CI dùng đúng lệnh này.
- [ ] **Step 7: Commit** `feat(core): build scene instances and emit draw lists with golden tests`.

---

### Task 5: `vbie-ffi` — C ABI + header

**Files:**
- Create: `core/crates/vbie-ffi/{Cargo.toml, cbindgen.toml, src/lib.rs, include/vbie.h}`
- Test: `core/crates/vbie-ffi/tests/abi.rs`

**Interfaces:**
- Consumes: `vbie_runtime::{File, Instance, Viewport, Fit}`, `vbie_draw::Encoder`.
- Produces (tên symbol là hợp đồng với Dart ở Task 8). `crate-type = ["cdylib", "staticlib", "rlib"]`.

```c
typedef struct VbieFile VbieFile;
typedef struct VbieInstance VbieInstance;
typedef struct { const uint8_t* ptr; size_t len; } VbieBuffer;
// error codes: 0 OK, 1 PARSE, 2 UNSUPPORTED_VERSION, 3 NOT_FOUND, 4 NOT_SUPPORTED, 5 PANIC, 6 NULL_ARG
VbieFile*     vbie_file_load(const uint8_t* bytes, size_t len, int32_t* out_error);
void          vbie_file_free(VbieFile* file);
VbieInstance* vbie_instance_new(const VbieFile* file, const char* artboard /*nullable*/, const char* state_machine /*nullable*/, int32_t* out_error);
void          vbie_instance_free(VbieInstance* inst);
bool          vbie_advance(VbieInstance* inst, float dt);
VbieBuffer    vbie_draw_list(VbieInstance* inst, float width, float height, uint32_t fit);
void          vbie_invalidate_paths(VbieInstance* inst);
const char*   vbie_error_message(int32_t code); // static string, never freed
```

- Quy tắc: `VbieInstance` giữ `Arc<File>`, nên được phép free file trước instance. Buffer trả về thuộc instance và hợp lệ tới lần gọi `vbie_draw_list`/`vbie_instance_free` kế tiếp. Con trỏ null trả về `NULL_ARG`, hoặc no-op với các hàm `free`. `fit` ngoài khoảng 0–2 thì coi như Contain.

- [ ] **Step 1: Viết test thất bại** (gọi trực tiếp hàm `extern "C"` từ Rust):
  - `load_and_draw_fixture`: load `bounce.vbie.json`, tạo instance, `advance(0.5)`, `vbie_draw_list(200, 200, 0)`; bytes bằng đúng `fixtures/golden/bounce/t0500.bin`.
  - `load_invalid_sets_error`: bytes `b"{"` cho kết quả null và `out_error == 1`.
  - `free_file_before_instance_is_safe`: free file, vẫn `advance` và `draw` được.
  - `null_args`: `vbie_advance(null, 0.1) == false`; `vbie_draw_list(null, …)` cho `len == 0`; `vbie_instance_free(null)` không crash.
  - `error_messages_cover_all_codes`: code 0–6 đều cho chuỗi khác rỗng; code 99 cho `"unknown error"`.
- [ ] **Step 2:** Chạy `cargo test -p vbie-ffi`. Kỳ vọng: FAIL.
- [ ] **Step 3:** Hiện thực. Mỗi hàm bọc `catch_unwind`; khi panic thì trả về giá trị rỗng/null và đặt `PANIC` nếu có `out_error`. `Box::into_raw` / `Box::from_raw` cho handle. Mỗi khối `unsafe` có `// SAFETY:`.
- [ ] **Step 4:** Chạy `cbindgen --config cbindgen.toml --output include/vbie.h`. Thêm test CI: sinh lại header rồi `git diff --exit-code core/crates/vbie-ffi/include/vbie.h`.
- [ ] **Step 5:** Chạy `cargo test -p vbie-ffi` và clippy. Kỳ vọng: PASS.
- [ ] **Step 6: Commit** `feat(core): expose C ABI via vbie-ffi`.

---

### Task 6: `vbie-wasm` + `@vbie/web`

**Files:**
- Create: `core/crates/vbie-wasm/{Cargo.toml, src/lib.rs}`, `scripts/build-wasm.sh`
- Create: `package.json` (workspace gốc), `pnpm-workspace.yaml`
- Create: `runtimes/web/{package.json, tsconfig.json, vite.config.ts, AGENTS.md, src/index.ts, src/api/player.ts, src/player/loop.ts, src/render/decode.ts, src/render/replay.ts, src/bridge/wasm.ts}`
- Test: `runtimes/web/test/{decode.test.ts, replay.test.ts, loop.test.ts}`
- Modify: `.github/workflows/ci.yml` (job `web`)

**Interfaces:**
- Produces (Rust, `wasm-bindgen`): `#[wasm_bindgen] pub struct WasmFile` với `WasmFile::load(bytes: &[u8]) -> Result<WasmFile, JsError>`; `#[wasm_bindgen] pub struct WasmInstance` với `new(file: &WasmFile, artboard: Option<String>, state_machine: Option<String>) -> Result<WasmInstance, JsError>`, `advance(&mut self, dt: f32) -> bool`, `draw_list(&mut self, width: f32, height: f32, fit: u32) -> Vec<u8>`, `invalidate_paths(&mut self)`, `free()` (do wasm-bindgen sinh).
- Produces (TS):
  - `decode(bytes: Uint8Array): Command[]` với `type Command = {op:'definePath', id, verbs: Uint8Array, points: Float32Array} | {op:'save'} | {op:'restore'} | {op:'transform', m: [number,number,number,number,number,number]} | {op:'fillSolid', pathId, argb, rule: 0|1}`; `debugDump(cmds: Command[]): string` theo đúng "Định dạng debug".
  - `class PathCache { define(id: number, verbs: Uint8Array, points: Float32Array): void; get(id: number): Path2D | undefined; clear(): void }`; `replay(ctx: CanvasRenderingContext2D, cmds: Command[], cache: PathCache): void`.
  - `class FrameLoop { constructor(tick: (dtSeconds: number) => void, raf = requestAnimationFrame, caf = cancelAnimationFrame); start(): void; stop(): void }`. `dt` được kẹp vào [0, 0.1]; frame đầu tiên có `dt = 0`.
  - `type VbieFit = 'contain' | 'cover' | 'fill'`; `VbiePlayer.create(opts: { canvas: HTMLCanvasElement; src?: string; bytes?: Uint8Array; artboard?: string; stateMachine?: string; fit?: VbieFit }): Promise<VbiePlayer>`; `play()`, `pause()`, `destroy()`.

- [ ] **Step 1: Viết test thất bại:**
  - `decode.test.ts` → `golden_matches_rust`: đọc `fixtures/golden/bounce/t{0000,0250,0500,1000}.bin`; `debugDump(decode(bin))` phải bằng đúng file `.txt` tương ứng.
  - `decode.test.ts` → `unknown_opcode_throws`: `decode(new Uint8Array([0x7f]))` ném lỗi chứa `"opcode 0x7f at 0"`.
  - `replay.test.ts` → `replays_into_fake_context`: context giả ghi lại lời gọi; `t0500` cho thứ tự `save, transform, save, transform, fill, restore, restore`, và `fillStyle` là `"rgba(59,91,219,1)"`.
  - `replay.test.ts` → `cache_cleared_triggers_missing_path_skip`: `fillSolid` với path id chưa có trong cache thì bỏ qua và không ném lỗi.
  - `loop.test.ts`: dùng raf giả; dt lần lượt là 0, 0.016, rồi giá trị bị kẹp 0.1 khi khoảng cách là 2s; `stop()` thì không gọi tick nữa.
- [ ] **Step 2:** Chạy `pnpm --filter @vbie/web test`. Kỳ vọng: FAIL.
- [ ] **Step 3:** Hiện thực.
  - `scripts/build-wasm.sh` chạy `wasm-pack build core/crates/vbie-wasm --target web --out-dir ../../../runtimes/web/src/wasm --release`.
  - `bridge/wasm.ts` khởi tạo WASM một lần dùng chung (`let ready: Promise<void>`).
  - `VbiePlayer`:
    - Mỗi tick gọi `advance(dt)`, và chỉ khi kết quả là `true` (hoặc kích thước thay đổi) thì mới `draw_list` → `decode` → `replay`.
    - Canvas nhân theo `devicePixelRatio`; `ResizeObserver` gọi vẽ lại; `IntersectionObserver` gọi `pause`/`play`.
    - `destroy()` gọi `free()` cho instance và file.
  - Ghi chú `// ponytail: draw_list trả Vec<u8> nên copy mỗi frame; chuyển sang view vào bộ nhớ WASM ở P1 (cần ADR cho unsafe)` trong `vbie-wasm`.
- [ ] **Step 4:** Chạy `scripts/build-wasm.sh && pnpm --filter @vbie/web test && pnpm --filter @vbie/web exec tsc --noEmit && pnpm --filter @vbie/web lint`. Kỳ vọng: PASS.
- [ ] **Step 5:** CI job `web`: cài Rust + wasm-pack + pnpm, chạy build-wasm, test, tsc, lint.
- [ ] **Step 6: Commit** `feat(web): add wasm bindings and @vbie/web runtime`.

---

### Task 7: `@vbie/react` + `examples/web-gallery`

**Files:**
- Create: `runtimes/react/{package.json, tsconfig.json, AGENTS.md, src/index.ts, src/VbiePlayer.tsx}`, `runtimes/react/test/VbiePlayer.test.tsx`
- Create: `examples/web-gallery/{package.json, index.html, vite.config.ts, src/main.tsx, src/App.tsx, src/FpsMeter.tsx}`

**Interfaces:**
- Consumes: `VbiePlayer.create`, `VbieFit` từ `@vbie/web`.
- Produces: `<VbiePlayer src={string} artboard? stateMachine? fit?: VbieFit style? className? />`. Component render một `<canvas>`, tạo player trong `useEffect`, và `destroy()` khi unmount hoặc khi `src` đổi.

- [ ] **Step 1: Viết test thất bại** (Vitest + jsdom + `@testing-library/react`, mock `@vbie/web`):
  - `creates_once_and_destroys_on_unmount`.
  - `recreates_when_src_changes`: `create` được gọi 2 lần, `destroy` 1 lần.
  - `destroy_if_unmounted_before_create_resolves`: unmount trước khi promise của `create` xong thì vẫn gọi `destroy` trên player trả về.
- [ ] **Step 2:** Chạy `pnpm --filter @vbie/react test`. Kỳ vọng: FAIL.
- [ ] **Step 3:** Hiện thực component.
- [ ] **Step 4:** Hiện thực web-gallery.
  - Lưới 1 / 10 / 50 player cùng chạy `bounce.vbie.json` (copy vào `public/` lúc build).
  - `FpsMeter` đếm `requestAnimationFrame` mỗi giây, hiển thị fps trung bình, thấp nhất và độ dài frame trung bình (ms).
- [ ] **Step 5:** Chạy `pnpm --filter @vbie/react test && pnpm --filter web-gallery build`. Kỳ vọng: PASS. Mở `pnpm --filter web-gallery dev` trong trình duyệt: box nảy lên xuống và xoay, fps hiện trên màn hình.
- [ ] **Step 6: Commit** `feat(react): add @vbie/react and web gallery`.

---

### Task 8: `vbie_flutter` — decoder Dart, painter, FFI bridge, build native

**Files:**
- Create: `.fvmrc` (`{"flutter": "3.47.2"}`), `runtimes/flutter/{pubspec.yaml, analysis_options.yaml, AGENTS.md}`
- Create: `runtimes/flutter/lib/vbie_flutter.dart` (barrel, export `VbieView`, `VbieController`, `VbieSource`, `VbieFit`)
- Create: `runtimes/flutter/lib/src/api/{vbie_view.dart, vbie_controller.dart, vbie_source.dart}`, `lib/src/render/{decoder.dart, debug_dump.dart, path_cache.dart, replay_painter.dart}`, `lib/src/bridge/{bindings.dart, native_instance.dart}`
- Create: `scripts/build-android.sh`, `scripts/build-ios.sh`, `runtimes/flutter/android/` + `runtimes/flutter/ios/` (FFI plugin: `ffiPlugin: true` cho android và ios)
- Test: `runtimes/flutter/test/{decoder_test.dart, replay_painter_test.dart, native_instance_test.dart}`

**Interfaces:**
- Consumes: C ABI ở Task 5 (đúng tên symbol), định dạng debug.
- Produces:
  - `sealed class Command`, `final class DefinePath(int id, Uint8List verbs, Float32List points)`, `Save`, `Restore`, `Transform(Float64List m6)`, `FillSolid(int pathId, int argb, int rule)`; `List<Command> decode(Uint8List bytes)`; `String debugDump(List<Command> cmds)`.
  - `class PathCache { void define(DefinePath c); Path? operator [](int id); void clear(); }`; `void replay(Canvas canvas, List<Command> cmds, PathCache cache)`.
  - `class NativeInstance { static NativeInstance load(Uint8List bytes, {String? artboard, String? stateMachine}); bool advance(double dt); Uint8List drawList(double w, double h, VbieFit fit); void invalidatePaths(); void dispose(); }`. Ném `VbieException(int code, String message)` khi lỗi.
  - `enum VbieFit { contain, cover, fill }` (`index` khớp `Fit` ở Rust).
  - `sealed class VbieSource` với `VbieSource.asset(String path)`, `VbieSource.bytes(Uint8List bytes)`.
  - `class VbieController extends ChangeNotifier { void play(); void pause(); bool get isPlaying; }`.
  - `class VbieView extends StatefulWidget { const VbieView({required VbieSource source, VbieController? controller, String? artboard, String? stateMachine, VbieFit fit = VbieFit.contain}) }`.
- Nạp thư viện: Android `DynamicLibrary.open('libvbie_ffi.so')`; iOS `DynamicLibrary.process()`; test trên host lấy đường dẫn từ biến môi trường `VBIE_FFI_LIB`.

- [ ] **Step 1: Viết test thất bại:**
  - `decoder_test.dart` → `golden matches rust`: đọc 4 file `.bin` trong `../../fixtures/golden/bounce/`; `debugDump(decode(bin))` phải bằng file `.txt`.
  - `decoder_test.dart` → `unknown opcode throws FormatException`.
  - `replay_painter_test.dart`: dùng `PictureRecorder` + `Canvas` thật; replay `t0500` không ném lỗi; `FillSolid` với path id chưa có thì bỏ qua.
  - `replay_painter_test.dart`: cache bị `clear()` rồi replay một draw list có `DefinePath` thì vẽ lại được.
  - `native_instance_test.dart` (bỏ qua nếu thiếu `VBIE_FFI_LIB`): load `bounce.vbie.json`, `advance(0.5)`, `drawList(200, 200, contain)` bằng đúng `t0500.bin`; JSON hỏng thì ném `VbieException` với `code == 1`; `invalidatePaths()` làm lần `drawList` kế tiếp có lại `DefinePath`.
- [ ] **Step 2:** Chạy `cd runtimes/flutter && fvm flutter test`. Kỳ vọng: FAIL.
- [ ] **Step 3: Hiện thực.**
  - `bindings.dart` viết tay `lookupFunction` cho 8 symbol (không dùng ffigen ở P0).
  - `NativeInstance` dùng `Finalizer` để gọi free nếu quên `dispose`. Buffer trả về được copy sang `Uint8List` trước lần gọi FFI kế tiếp.
  - `VbieView`:
    - Dùng `Ticker`; `CustomPainter` với `repaint: _frameNotifier`, bọc trong `RepaintBoundary`.
    - `dt` lấy từ hiệu `elapsed` của ticker, kẹp vào [0, 0.1].
    - Gọi `invalidatePaths()` trong `reassemble()` (hot reload) và mỗi khi `PathCache` được tạo mới.
    - Dừng ticker bằng `TickerMode`.
  - Ghi chú `// ponytail: decode tạo object mỗi frame; chuyển sang đọc thẳng ByteData trong painter nếu profile cho thấy GC đáng kể`.
- [ ] **Step 4: Build native.**
  - `scripts/build-android.sh`: `cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o runtimes/flutter/android/src/main/jniLibs build -p vbie-ffi --release`.
  - `scripts/build-ios.sh`: build `staticlib` cho `aarch64-apple-ios` và `aarch64-apple-ios-sim`, rồi `xcodebuild -create-xcframework` ra `runtimes/flutter/ios/Frameworks/VbieFFI.xcframework`. Podspec khai báo `vendored_frameworks` và cấu hình linker để symbol không bị dead-strip. Cách cấu hình cụ thể do người làm chọn; kết quả phải đạt Step 6.
- [ ] **Step 5:** Chạy `cargo build -p vbie-ffi --release` (trong `core/`), rồi `VBIE_FFI_LIB=$PWD/core/target/release/libvbie_ffi.dylib fvm flutter test` (trong `runtimes/flutter`), và `fvm dart analyze --fatal-infos`. Kỳ vọng: PASS, test native không bị bỏ qua.
- [ ] **Step 6:** Kiểm tra trên thiết bị ảo (Task 9 dùng lại): app trong `example/` của plugin chạy được trên iOS Simulator và Android emulator. `DynamicLibrary` tìm thấy `vbie_advance` (không có lỗi `symbol not found`).
- [ ] **Step 7: Commit** `feat(flutter): add vbie_flutter runtime with FFI bridge`.

---

### Task 9: `examples/flutter-gallery` + đo fps + CI Flutter

**Files:**
- Create: `examples/flutter-gallery/` (app Flutter; `lib/main.dart`, `lib/fps_overlay.dart`, asset `assets/bounce.vbie.json`)
- Modify: `examples/flutter-gallery/ios/Runner/Info.plist` (`CADisableMinimumFrameDurationOnPhone = true`)
- Modify: `.github/workflows/ci.yml` (job `flutter`, chạy trên macos-latest)

**Interfaces:**
- Consumes: `VbieView`, `VbieSource.asset`, `VbieFit` từ `vbie_flutter`.
- Produces: `FpsOverlay` hiển thị fps trung bình, frame build p90 (ms) và frame raster p90 (ms) trong 2 giây gần nhất, lấy từ `SchedulerBinding.instance.addTimingsCallback`.

- [ ] **Step 1: Viết test thất bại** `examples/flutter-gallery/test/fps_overlay_test.dart`. Đưa vào danh sách `FrameTiming` giả 120 frame, mỗi frame build 3ms và raster 4ms, trong 1s. Kỳ vọng hiển thị `120 fps`, `build p90 3.0ms`, `raster p90 4.0ms`. Tách phần tính toán thành hàm thuần `FpsStats.from(List<FrameTiming>)` để test.
- [ ] **Step 2:** Chạy `fvm flutter test` trong `examples/flutter-gallery`. Kỳ vọng: FAIL.
- [ ] **Step 3: Hiện thực.**
  - Màn hình chọn 1 / 10 / 50 `VbieView` trong lưới, có `FpsOverlay`.
  - Android: xin tần số quét cao nhất bằng `Display.getSupportedModes` qua `MethodChannel` (khoảng 20 dòng Kotlin trong `MainActivity`), không thêm package.
- [ ] **Step 4:** Chạy `fvm flutter test && fvm flutter build ios --simulator --debug && fvm flutter build apk --debug`. Kỳ vọng: PASS và build xong.
- [ ] **Step 5:** CI job `flutter`: build vbie-ffi cho host, `flutter test` của plugin (có `VBIE_FFI_LIB`) và của gallery, `dart analyze`, `build-android.sh`, `flutter build apk --debug`.
- [ ] **Step 6: Commit** `feat(examples): add flutter gallery with fps overlay`.

---

### Task 10: Đo trên thiết bị thật + ADR-0002 (cần người có thiết bị)

**Files:**
- Create: `docs/adr/0002-p0-spike-results.md`

- [ ] **Step 1:** Trên iPhone ProMotion, chạy `fvm flutter run --profile` cho flutter-gallery. Ghi fps trung bình, build p90 và raster p90 với 1, 10 và 50 view.
- [ ] **Step 2:** Làm tương tự trên một máy Android tầm trung có màn hình 90/120Hz.
- [ ] **Step 3:** Trên web-gallery (`pnpm --filter web-gallery build && pnpm --filter web-gallery preview`), ghi số đo ở Chrome desktop và Safari iOS.
- [ ] **Step 4:** So sánh bằng mắt: cùng thời điểm, box trên web và Flutter ở cùng vị trí và góc xoay. Golden ở Task 6 và Task 8 đã chứng minh draw list giống nhau; bước này kiểm tra phần vẽ.
- [ ] **Step 5:** Viết ADR-0002 gồm: bảng số đo; đạt hay không đạt tiêu chí "120fps trên iPhone"; vấn đề gặp phải (đóng gói iOS, copy buffer WASM, GC Dart); khuyến nghị cho P1.
- [ ] **Step 6: Commit** `docs(adr): record P0 spike results`.

**Tiêu chí xong P0** (mục 19 của spec):
- Cùng một file chạy giống nhau trên React và Flutter.
- Đạt 120fps trên iPhone với 1 view.
- Có khung repo, CI, `AGENTS.md` và ADR-0001/0002.
