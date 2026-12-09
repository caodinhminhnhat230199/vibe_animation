import init, { type InitInput, type InitOutput, type WasmInstance } from '../wasm/vbie_wasm.js';

export { WasmFile, WasmInstance } from '../wasm/vbie_wasm.js';

let ready: Promise<void> | undefined;
let memory: WebAssembly.Memory | undefined;

/** Initializes the shared WASM module once. */
export function ensureWasm(input?: InitInput): Promise<void> {
  ready ??= init(input === undefined ? undefined : { module_or_path: input }).then((out: InitOutput) => {
    memory = out.memory;
  });
  return ready;
}

/**
 * Zero-copy view of the frame (ADR-0005). Valid only until the next call into WASM, which may
 * overwrite the buffer or grow memory: read it at once, never keep it. `memory.buffer` is read
 * after `draw` because growth detaches the old one.
 */
export function drawListView(inst: WasmInstance, width: number, height: number, fit: number): Uint8Array {
  const len = inst.draw(width, height, fit);
  const ptr = inst.draw_list_ptr();
  return new Uint8Array(wasmMemory().buffer, ptr, len);
}

function wasmMemory(): WebAssembly.Memory {
  if (!memory) throw new Error('ensureWasm() must resolve first');
  return memory;
}
