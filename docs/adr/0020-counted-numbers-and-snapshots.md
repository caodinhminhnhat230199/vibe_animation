# ADR-0020: Numbers that count to a user's own value (format 1.10) and image snapshots

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

The year recap story (`fixtures/year-recap.vbie.json`) had its numbers drawn into the file: a rolling counter was
a strip of digits animated to a fixed offset. Showing each user their own year needs one file, one call per value,
and a counter that lands on whatever number the app sets. The app also needs a picture of the result to share.

## Counted bindings (format 1.10)

`PropertyBinding` gains five properties (814-818, since 1.10):

| Property | Meaning |
|---|---|
| `progress` (float, default 1, keyable) | Where a number is between `fromValue` (0) and its ViewModel value (1). Easings that overshoot are kept. |
| `fromValue` (float, default 0) | Where the count starts, e.g. 1 for a scale that grows from its neutral size. |
| `decimals` (uint) | Digits after the separator, at most 6. When the file does not store it, the text keeps as many decimals as the value has. |
| `groupSeparator` (string, default empty) | Put between groups of three digits. The runtime keeps its first 8 bytes. |
| `decimalSeparator` (string, default `.`) | The runtime keeps its first 8 bytes. |

- An animation keys `progress` on the binding itself, so `PropertyBinding` joins the `objectId` targets. The host only
  calls `viewModel().setNumber("transactions", 1284)`; it may do so in the middle of the count.
- `progress` applies to `number` properties bound to text and to float properties. State machine inputs, colours,
  strings and enums ignore it.
- Counted targets are written after the pose of the same frame, so the number on screen never lags the animation. A
  binding that neither stores nor keys `progress` keeps the 1.8 order (written before the pose), so existing files
  play as before.
- A number with a counted `twoWay` or `targetToVm` binding is not read back: the target holds part of the number.
  Other kinds ignore `progress` here too and are read back as before.
- Numbers are `f32`: whole numbers are exact up to 16,777,216. Show larger amounts in thousands or millions, or bind a
  string.

**Compatibility.** Files that store or key one of the five properties report minRuntime 1.10; others are unchanged. The first
unsupported version in tests moved from 1.10 to 1.11.

## Three fixes to 1.8 bindings

- A binding on path geometry (`width`, `height`, `cornerRadius`) or on text layout never rebuilt the shape. In
  `components-vm` the right card's radius override of 24 was drawn as 10. Bound slots now count as animated ones.
  **Golden ruling:** the `components-vm` draw-list and image goldens were regenerated because they recorded that bug.
  Path 4, the right card, is the only command that differs; no other golden changed.
- `seek` reset the pose to the file's values and dropped what the ViewModel had written until the next `advance`. It
  now writes the bindings again.
- A value read back in one `advance` reaches its other targets in the next. That `advance` returned `false`, so a host
  that paints only on change never showed the last value. It now returns `true`.

## Snapshots

`VbiePlayer.toBlob(width, height)` (Web, React handle) and `VbieController.toImage(width, height)` (Flutter) return
the current pose at any size up to 8192 px a side, after the file's images have decoded. They replay into a second
surface with the player's own caches and then draw the screen again, because pointers map through the last view drawn.
The canvas may be detached and the Flutter view off screen, so a share card is its own artboard in the same file with
the same ViewModel: no buttons to hide, and nothing extra to load. `toImage` throws a `StateError` when the view loads
another file before the snapshot is ready.

## Rejected

- One strip per digit bound to the number: the number of digits, the separators and the layout would be fixed.
- Formatting through the platform's locale: the same file must read the same on every runtime.
