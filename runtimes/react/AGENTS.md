# @vbie/react

React wrapper over `@vbie/web`: `<VbiePlayer src artboard? stateMachine? fit? style? className? />`.

- Renders one `<canvas>`; creates the web player in `useEffect` and `destroy()`s it on unmount or when `src`/`artboard`/`stateMachine`/`fit` change.
- Inside this package the web class is imported as `WebPlayer`; the component keeps the name `VbiePlayer`.
- Tests mock `@vbie/web` (no WASM needed). Commands: `pnpm --filter @vbie/react test`, `pnpm --filter @vbie/react exec tsc --noEmit`, `pnpm --filter @vbie/react lint`.
