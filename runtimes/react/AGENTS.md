# @vbie/react

React wrapper over `@vbie/web`: `<VbiePlayer src artboard? stateMachine? fit? onEvent? {...canvasProps} ref? />`, `useVbie()`.

- Renders one `<canvas>` and spreads the other canvas props (`style`, `className`, `onClick`, `aria-*`, …) onto it; creates the web player in `useEffect` and `destroy()`s it on unmount or when `src`/`artboard`/`stateMachine`/`fit` change.
- `onEvent` is kept in a ref and read at delivery: changing it never recreates the player and the new handler gets the next event.
- The ref handle (`VbieHandle`: `play`, `pause`, `reset`, `setBool`, `setNumber`, `fireTrigger`, `getBool`, `getNumber`, `inputs`) delegates to the live web player. Before it has loaded, the commands are queued and replayed in order once `create` resolves, as in Flutter: `setBool`/`setNumber` keep only the last value per (kind, name) at the place of the first, `play`/`pause` the last one, and a queued `reset` drops the inputs queued before it; getters return `undefined` and `inputs()` `[]`. A recreated player starts with an empty queue, so calls made in the commit gap (after the old player's cleanup, before the new effect) are dropped; calls are also dropped after unmount and when `create` failed.
- `viewModel()` on a mounted handle returns a stable facade. It shares the command queue with state machine inputs and text. Before load, reads return `undefined` or `[]`, repeated typed writes keep their first position, each trigger is queued in order, and reset or a source change discards stale work.
- `useVbie()` returns a stable object: `ref` (pass it to `<VbiePlayer ref>`) plus the handle methods, which call `ref.current?.…`.
- The canvas rules of `@vbie/web` apply: no CSS padding; set `style={{ touchAction: 'none' }}` for drag or slider interactions.
- Inside this package the web class is imported as `WebPlayer`; the component keeps the name `VbiePlayer`.
- Tests mock `@vbie/web` (no WASM needed; `test/fake-player.ts` is the fake player). Commands: `pnpm --filter @vbie/react test`, `pnpm --filter @vbie/react exec tsc --noEmit`, `pnpm --filter @vbie/react lint`.
