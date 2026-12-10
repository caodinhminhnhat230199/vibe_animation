import init, { WasmEditor, type InitInput, type InitOutput } from '../wasm/vbie_editor_wasm.js';
import {
  EditorError,
  type ArtboardInfo, type Bounds, type Clip, type Command, type EditorBlock, type ImportReport, type PathInfo, type PropInfo,
  type Pt2, type Rect, type ShapeInfo, type TreeNode,
} from './types';

let ready: Promise<InitOutput> | undefined;

/** Turns the `{"code","message"}` JsError of the WASM side into an EditorError. */
function rethrow(e: unknown): never {
  let j: unknown;
  try {
    j = e instanceof Error ? JSON.parse(e.message) : undefined;
  } catch {
    throw e;
  }
  if (typeof j === 'object' && j !== null && 'code' in j && 'message' in j) {
    throw new EditorError(String(j.code), String(j.message));
  }
  throw e;
}

/** Bridge to vbie-editor-wasm. The only way the editor touches the document. */
export class EditorCore {
  private wasm: WasmEditor;
  private lastWasmRevision: number;
  private listeners = new Set<() => void>();
  #revision = 0;
  #generation = 0;

  private constructor(private readonly memory: WebAssembly.Memory) {
    this.wasm = new WasmEditor();
    this.lastWasmRevision = this.wasm.revision();
  }

  static async create(wasm?: InitInput): Promise<EditorCore> {
    ready ??= init(wasm === undefined ? undefined : { module_or_path: wasm }).catch((e: unknown) => {
      ready = undefined; // a failed init is retried by the next create
      throw e;
    });
    return new EditorCore((await ready).memory);
  }

  get revision(): number { return this.#revision; }
  get generation(): number { return this.#generation; }
  get canUndo(): boolean { return this.wasm.can_undo(); }
  get canRedo(): boolean { return this.wasm.can_redo(); }

  /** Runs a WASM call, then notifies subscribers when the document revision moved. */
  private run<T>(f: () => T): T {
    let out: T;
    try {
      out = f();
    } catch (e) {
      this.sync();
      rethrow(e);
    }
    this.sync();
    return out;
  }

  private sync(): void {
    const r = this.wasm.revision();
    if (r === this.lastWasmRevision) return;
    this.lastWasmRevision = r;
    this.bump();
  }

  /** A throwing listener is logged: it must not escape after the document changed or mask an EditorError. */
  private bump(): void {
    this.#revision++;
    for (const l of [...this.listeners]) {
      try {
        l();
      } catch (e) {
        console.error(e);
      }
    }
  }

  private replace(next: () => WasmEditor): void {
    const fresh = this.run(next);
    this.wasm.free();
    this.wasm = fresh;
    this.lastWasmRevision = fresh.revision();
    this.#generation++;
    this.bump();
  }

  open(bytes: Uint8Array): void { this.replace(() => WasmEditor.open(bytes)); }

  apply(cmds: Command[]): number[] {
    const r: { created: number[] } = JSON.parse(this.run(() => this.wasm.apply(JSON.stringify(cmds))));
    return r.created;
  }
  /** Imports SVG text as one Group on top of the first artboard (one undo step). */
  importSvg(svg: string, name: string, at: Pt2 = [0, 0]): { id: number; report: ImportReport } {
    return JSON.parse(this.run(() => this.wasm.import_svg(svg, name, at[0], at[1])));
  }
  begin(): void { this.run(() => this.wasm.begin()); }
  commit(): void { this.run(() => this.wasm.commit()); }
  rollback(): void { this.run(() => this.wasm.rollback()); }
  undo(): boolean { return this.run(() => this.wasm.undo()); }
  redo(): boolean { return this.run(() => this.wasm.redo()); }

  private query<T>(q: object): T {
    return JSON.parse(this.run(() => this.wasm.query(JSON.stringify(q)))) as T;
  }

  tree(): TreeNode | null { return this.query({ query: 'tree' }); }
  artboard(): ArtboardInfo | null { return this.query({ query: 'artboard' }); }
  props(ids: number[]): Record<string, PropInfo> { return this.query({ query: 'props', ids }); }
  bounds(ids: number[], time = 0): Bounds | null { return this.query({ query: 'bounds', ids, time }); }
  hitTest(x: number, y: number, tolerance: number, time = 0): number[] | null {
    return this.query({ query: 'hitTest', x, y, tolerance, time });
  }
  inRect(rect: Rect, time = 0): number[] { return this.query({ query: 'inRect', rect, time }); }
  shape(id: number): ShapeInfo { return this.query({ query: 'shape', id }); }
  path(id: number): PathInfo { return this.query({ query: 'path', id }); }
  snapTargets(exclude: number[], time = 0): Rect[] { return this.query({ query: 'snapTargets', exclude, time }); }
  copy(ids: number[]): Clip { return this.query({ query: 'copy', ids }); }

  /** Tags this document's clips: a paste binds outside references only to a clip with this source. */
  setClipSource(source: string): void { this.wasm.set_clip_source(source); }

  /** Zero-copy view (ADR-0005): valid until the next WASM call, decode it at once. */
  drawList(time: number): Uint8Array {
    const len = this.run(() => this.wasm.draw(time));
    const ptr = this.wasm.draw_list_ptr();
    return new Uint8Array(this.memory.buffer, ptr, len); // buffer read after draw: growth detaches the old one
  }

  saveJson(block: EditorBlock): string {
    this.run(() => this.wasm.set_editor_block(JSON.stringify(block)));
    return this.wasm.save_json();
  }
  exportBinary(): Uint8Array { return this.wasm.export_binary(); }
  editorBlock(): unknown { return JSON.parse(this.wasm.editor_block()); }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  }

  free(): void { this.wasm.free(); }
}
