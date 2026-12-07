import init from '../wasm/vbie_wasm.js';

export { WasmFile, WasmInstance } from '../wasm/vbie_wasm.js';

let ready: Promise<void> | undefined;

/** Initializes the shared WASM module once. */
export function ensureWasm(): Promise<void> {
  ready ??= init().then(() => undefined);
  return ready;
}
