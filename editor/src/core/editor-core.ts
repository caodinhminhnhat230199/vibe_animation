import init, { command_schema, tool_definitions, WasmEditor, type InitInput, type InitOutput } from '../wasm/vbie_editor_wasm.js';
import {
  EditorError, type ErrorCode,
  type AgentNode, type AgentToolDefinition, type AgentToolResult, type AnimationInfo, type ArtboardInfo, type AssetsInfo, type Bounds, type Clip, type Command, type ComponentsInfo, type EditorBlock, type EventInfo,
  type FontInfo, type FigmaImportReport, type PsdImportReport, type ImportReport, type KeyframeClip, type LayoutInfo, type LiveInput, type LiveVmProperty, type MotionPathInfo, type NodeEffectInfo, type PathInfo, type PlayEvent, type PointerKind, type Pose, type PropInfo,
  type PerfReport, type Pt2, type Rect, type RigInfo, type ShapeInfo, type StateMachineInfo, type TextInfo, type TreeNode, type ValidationReport, type ViewModelsInfo,
} from './types';

let ready: Promise<InitOutput> | undefined;
const DIRTY_TREE = 1 << 0; // vbie_editor_core::DIRTY_TREE

/** Turns the `{"code","message"}` JsError of the WASM side into an EditorError. */
function rethrow(e: unknown): never {
  let j: unknown;
  try {
    j = e instanceof Error ? JSON.parse(e.message) : undefined;
  } catch {
    throw e;
  }
  if (typeof j === 'object' && j !== null && 'code' in j && 'message' in j) {
    throw new EditorError(String(j.code) as ErrorCode, String(j.message));
  }
  throw e;
}

/** Bridge to vbie-editor-wasm. The only way the editor touches the document. */
export class EditorCore {
  private wasm: WasmEditor;
  private lastWasmRevision: number;
  private listeners = new Set<() => void>();
  #revision = 0;
  #docRevision = 0;
  #generation = 0;
  #pose: Pose | null = null;
  #playing = false;
  /** Results of queries that only a structural change (DIRTY_TREE) can alter, by query name. */
  #structure = new Map<string, unknown>();

  private constructor(private readonly memory: WebAssembly.Memory) {
    this.wasm = new WasmEditor();
    this.lastWasmRevision = this.wasm.revision();
    this.wasm.clear_dirty_mask();
  }

  static async create(wasm?: InitInput): Promise<EditorCore> {
    ready ??= init(wasm === undefined ? undefined : { module_or_path: wasm }).catch((e: unknown) => {
      ready = undefined; // a failed init is retried by the next create
      throw e;
    });
    return new EditorCore((await ready).memory);
  }

  get revision(): number { return this.#revision; }
  get docRevision(): number { return this.#docRevision; }
  get generation(): number { return this.#generation; }
  get canUndo(): boolean { return this.wasm.can_undo(); }
  get canRedo(): boolean { return this.wasm.can_redo(); }
  /** Draws and queries read this pose; with one, `apply` keys at it. Null = base values (Design mode). */
  get pose(): Pose | null { return this.#pose; }
  get playing(): boolean { return this.#playing; }

  /**
   * A change notifies subscribers (redraw, panels re-query); an equal pose does nothing. A non-finite time throws.
   * The core drops the pose (null) when its animation leaves the document (undo, delete, rollback, open).
   */
  setPose(p: Pose | null): void {
    if (p && !Number.isFinite(p.time)) throw new RangeError(`pose time ${p.time} is not finite`);
    const q = this.#pose;
    if (p === q || (p && q && p.animation === q.animation && p.time === q.time)) return;
    this.#pose = p && { animation: p.animation, time: p.time };
    this.bump();
  }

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
    if ((this.wasm.dirty_mask() & DIRTY_TREE) !== 0) this.#structure.clear();
    this.wasm.clear_dirty_mask();
    this.#docRevision++;
    this.#playing = false;
    const p = this.#pose;
    if (p && !this.animations().some((a) => a.id === p.animation)) {
      this.#pose = null; // before the bump: one notification
    }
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
    fresh.clear_dirty_mask();
    this.#structure.clear();
    this.#docRevision++;
    this.#generation++;
    this.#pose = null;
    this.#playing = false;
    this.bump();
  }

  open(bytes: Uint8Array): void { this.replace(() => WasmEditor.open(bytes)); }

  /**
   * With a pose, a non-empty batch goes as one `keyed` command (Animate mode keys at the playhead).
   * Callers never send `keyed` themselves while a pose is set: it would nest, and keyed commands cannot nest.
   */
  apply(cmds: Command[]): number[] {
    const p = this.#pose;
    return p && cmds.length > 0 ? this.applyAt(p, cmds) : this.applyRaw(cmds);
  }
  /** `apply` in Animate mode, but keying at `pose` instead of the playhead. */
  applyAt(pose: Pose, cmds: Command[]): number[] {
    return this.applyRaw([{ op: 'keyed', animationId: pose.animation, time: pose.time, commands: cmds }]);
  }
  private applyRaw(cmds: Command[]): number[] {
    const r: { created: number[] } = JSON.parse(this.run(() => this.wasm.apply(JSON.stringify(cmds))));
    return r.created;
  }
  /** Imports SVG text as one Group on top of the active artboard (one undo step). */
  importSvg(svg: string, name: string, at: Pt2 = [0, 0]): { id: number; report: ImportReport } {
    return JSON.parse(this.run(() => this.wasm.import_svg(svg, name, at[0], at[1])));
  }
  /** Imports Figma REST/Plugin JSON as one Group on top of the active artboard (one undo step). */
  importFigma(json: string, name: string, at: Pt2 = [0, 0]): { id: number; report: FigmaImportReport } {
    return JSON.parse(this.run(() => this.wasm.import_figma(json, name, at[0], at[1])));
  }
  /** Imports the visible layers of a PSD as images on bones, in one Group on the active artboard (one undo step). */
  importPsd(bytes: Uint8Array, name: string): { id: number; report: PsdImportReport } {
    return JSON.parse(this.run(() => this.wasm.import_psd(bytes, name)));
  }
  /** Places a PNG or JPEG as an Image layer, centered on `at` or on the artboard (one undo step). */
  importImage(bytes: Uint8Array, name: string, at?: Pt2): number {
    return this.run(() => this.wasm.import_image(bytes, name, at?.[0], at?.[1]));
  }
  referenceTool(name: string, args: Record<string, unknown>, source: Uint8Array): AgentToolResult {
    const value: unknown = JSON.parse(this.run(() => this.wasm.reference_tool(name, JSON.stringify(args), source)));
    return { kind: 'json', value };
  }
  begin(): void { this.run(() => this.wasm.begin()); }
  commit(): void { this.run(() => this.wasm.commit()); }
  rollback(): void { this.run(() => this.wasm.rollback()); }
  undo(): boolean { return this.run(() => this.wasm.undo()); }
  redo(): boolean { return this.run(() => this.wasm.redo()); }

  private query<T>(q: object): T {
    return JSON.parse(this.run(() => this.wasm.query(JSON.stringify(q)))) as T;
  }

  /**
   * A cached query. Transform, paint and effect edits patch values without DIRTY_TREE, so a drag reuses these
   * results: callers must not mutate them, and a query that reports such values must not be cached here.
   */
  private structural<T>(name: string): T {
    if (!this.#structure.has(name)) this.#structure.set(name, this.query<T>({ query: name }));
    return this.#structure.get(name) as T;
  }

  tree(): TreeNode | null { return this.structural('tree'); }
  /** Ids of the Shapes that have geometry (the possible Follow path targets). */
  geometryShapes(): number[] { return this.structural('geometryShapes'); }
  artboard(): ArtboardInfo | null { return this.query({ query: 'artboard' }); }
  /** A query at the pose, when one is set. */
  private posed<T>(q: object): T { return this.query({ ...q, ...this.#pose }); }

  props(ids: number[]): Record<string, PropInfo> { return this.posed({ query: 'props', ids }); }
  /** The values without the animation. */
  baseProps(ids: number[]): Record<string, PropInfo> { return this.query({ query: 'props', ids }); }
  bounds(ids: number[]): Bounds | null { return this.posed({ query: 'bounds', ids }); }
  hitTest(x: number, y: number, tolerance: number): number[] | null { return this.posed({ query: 'hitTest', x, y, tolerance }); }
  inRect(rect: Rect): number[] { return this.posed({ query: 'inRect', rect }); }
  shape(id: number): ShapeInfo { return this.posed({ query: 'shape', id }); }
  path(id: number): PathInfo { return this.posed({ query: 'path', id }); }
  /** A Shape's outline on the artboard at evenly spaced Follow path offsets, 0 to 1. */
  pathSamples(id: number): Pt2[] { return this.posed({ query: 'pathSamples', id }); }
  /** Where a skin's vertices are drawn, in the order of `rig().skins[].vertices`. */
  skinPoints(skinId: number): Pt2[] { return this.posed({ query: 'skinPoints', id: skinId }); }
  snapTargets(exclude: number[]): Rect[] { return this.posed({ query: 'snapTargets', exclude }); }
  /** At the base pose, like the structural commands. */
  copy(ids: number[], preserveKeyframes = false): Clip {
    return this.query({ query: 'copy', ids, ...(preserveKeyframes && { preserveKeyframes: true }) });
  }
  copyKeyframes(ids: number[]): KeyframeClip {
    return this.query({ query: 'copyKeyframes', ids });
  }
  animations(): AnimationInfo[] { return this.structural('animations'); }
  stateMachines(): StateMachineInfo[] { return this.structural('stateMachines'); }
  components(): ComponentsInfo { return this.query({ query: 'components' }); }
  viewModels(): ViewModelsInfo { return this.query({ query: 'viewModels' }); }
  layout(id: number): LayoutInfo { return this.query({ query: 'layout', id }); }
  events(): EventInfo[] { return this.structural('events'); }
  fonts(): FontInfo[] { return this.query({ query: 'fonts' }); }
  text(id: number, pose?: Pose): TextInfo { return this.query({ query: 'text', id, ...(pose ?? this.#pose) }); }
  rig(pose?: Pose): RigInfo { return this.query({ query: 'rig', ...(pose ?? this.#pose) }); }
  /** Compact document JSON for an LLM. */
  summary(): Record<string, unknown> { return this.query({ query: 'summary' }); }

  toolDefinitions(): AgentToolDefinition[] { return JSON.parse(tool_definitions()) as AgentToolDefinition[]; }

  /** Executes the shared Rust tool; selection is host UI context, not document state. */
  callTool(name: string, args: Record<string, unknown>, selection: number[] = []): AgentToolResult {
    if (selection.length > 1024) throw new RangeError('selection exceeds 1024 IDs');
    if (selection.some((id) => !Number.isInteger(id) || id < 0 || id > 0xffffffff)) {
      throw new RangeError('selection contains an invalid ID');
    }
    const json = JSON.stringify(args);
    // A cheap browser-side cap; Rust checks the exact UTF-8 byte length before JSON parsing.
    if (typeof json !== 'string' || json.length > 1024 * 1024) throw new RangeError('tool arguments are too large');
    const result = JSON.parse(this.run(() => this.wasm.call_tool(name, json, Uint32Array.from(selection)))) as
      { kind: 'json'; value: unknown } | { kind: 'png'; base64: string };
    if (result.kind === 'json') return result;
    const raw = atob(result.base64);
    return { kind: 'png', bytes: Uint8Array.from(raw, (char) => char.charCodeAt(0)) };
  }

  queryNodes(filter: { typeName?: string; nameContains?: string; animation?: number; time?: number } = {}): AgentNode[] {
    return this.query({ query: 'queryNodes', ...this.#pose, ...filter });
  }
  validate(): ValidationReport { return this.query({ query: 'validate' }); }
  perfReport(pose: Pose | null = this.#pose): PerfReport {
    return this.query({ query: 'perfReport', ...pose });
  }
  artboards(): ArtboardInfo[] { return this.structural('artboards'); }
  assets(): AssetsInfo { return this.query({ query: 'assets' }); }
  effects(id: number): NodeEffectInfo[] { return this.query({ query: 'effects', id, ...this.#pose }); }
  motionPath(animationId: number, nodeId: number, samples = 32): MotionPathInfo {
    return this.query({ query: 'motionPath', animationId, nodeId, samples });
  }
  setActiveArtboard(id: number | null): void {
    this.run(() => this.wasm.set_active_artboard(id ?? undefined));
  }

  private runPlay<T>(f: () => T): T {
    try {
      return this.run(f);
    } catch (e) {
      if (e instanceof EditorError && e.code === 'notPlaying') this.#playing = false;
      throw e;
    }
  }

  playStart(machine: number): void {
    this.run(() => this.wasm.play_start(machine));
    this.#playing = true;
    this.bump();
  }

  playStop(): void {
    if (!this.#playing) return;
    this.wasm.play_stop();
    this.#playing = false;
    this.bump();
  }

  playAdvance(dt: number): boolean {
    const changed = this.runPlay(() => this.wasm.play_advance(dt));
    if (changed) this.bump();
    return changed;
  }

  playPointer(kind: PointerKind, x: number, y: number): boolean {
    return this.runPlay(() => this.wasm.play_pointer(kind, x, y));
  }

  playSetBool(name: string, v: boolean): boolean {
    const ok = this.runPlay(() => this.wasm.play_set_bool(name, v));
    this.bump();
    return ok;
  }

  playSetNumber(name: string, v: number): boolean {
    const ok = this.runPlay(() => this.wasm.play_set_number(name, v));
    this.bump();
    return ok;
  }

  playFireTrigger(name: string): boolean {
    const ok = this.runPlay(() => this.wasm.play_fire_trigger(name));
    this.bump();
    return ok;
  }

  playInputs(): LiveInput[] { return JSON.parse(this.runPlay(() => this.wasm.play_inputs())) as LiveInput[]; }
  playEvents(): PlayEvent[] { return JSON.parse(this.runPlay(() => this.wasm.play_events())) as PlayEvent[]; }
  playCurrentStates(): (number | null)[] {
    return JSON.parse(this.runPlay(() => this.wasm.play_current_states())) as (number | null)[];
  }

  playKey(keyCode: string, down: boolean): boolean {
    const ok = this.runPlay(() => this.wasm.play_key(keyCode, down));
    this.bump();
    return ok;
  }

  playLayerDebugStates(): {
    layerIndex: number;
    activeStateId: number | null;
    activeStateName: string;
    mixFromStateId: number | null;
    mixProgress: number | null;
  }[] {
    return JSON.parse(this.runPlay(() => this.wasm.play_layer_debug_states())) as {
      layerIndex: number;
      activeStateId: number | null;
      activeStateName: string;
      mixFromStateId: number | null;
      mixProgress: number | null;
    }[];
  }

  playForceState(layerIndex: number, stateId: number): boolean {
    const ok = this.runPlay(() => this.wasm.play_force_state(layerIndex, stateId));
    if (ok) this.bump();
    return ok;
  }

  playVmProperties(): LiveVmProperty[] {
    return JSON.parse(this.runPlay(() => this.wasm.play_vm_properties())) as LiveVmProperty[];
  }

  playVmSetNumber(name: string, value: number): boolean {
    const ok = this.runPlay(() => this.wasm.play_vm_set_number(name, value));
    if (ok) this.bump();
    return ok;
  }

  playVmSetBool(name: string, value: boolean): boolean {
    const ok = this.runPlay(() => this.wasm.play_vm_set_bool(name, value));
    if (ok) this.bump();
    return ok;
  }

  playVmSetString(name: string, value: string): boolean {
    const ok = this.runPlay(() => this.wasm.play_vm_set_string(name, value));
    if (ok) this.bump();
    return ok;
  }

  playVmSetColor(name: string, argb: number): boolean {
    const ok = this.runPlay(() => this.wasm.play_vm_set_color(name, argb >>> 0));
    if (ok) this.bump();
    return ok;
  }

  playVmFireTrigger(name: string): boolean {
    const ok = this.runPlay(() => this.wasm.play_vm_fire_trigger(name));
    if (ok) this.bump();
    return ok;
  }

  /** Tags this document's clips: a paste binds outside references only to a clip with this source. */
  setClipSource(source: string): void { this.wasm.set_clip_source(source); }

  /** Zero-copy view (ADR-0005) at the pose: valid until the next WASM call, decode it at once. */
  drawList(): Uint8Array {
    const len = this.#playing
      ? this.runPlay(() => this.wasm.play_draw())
      : this.run(() => this.wasm.draw(this.#pose?.animation, this.#pose?.time ?? 0));
    const ptr = this.wasm.draw_list_ptr();
    return new Uint8Array(this.memory.buffer, ptr, len); // buffer read after draw: growth detaches the old one
  }

  /** Draws an explicit pose (used for cached Onion Skinning ghost frames). */
  drawListAt(pose: Pose | null): Uint8Array {
    const len = this.run(() => this.wasm.draw(pose?.animation, pose?.time ?? 0));
    const ptr = this.wasm.draw_list_ptr();
    return new Uint8Array(this.memory.buffer, ptr, len);
  }

  /** The next `drawList` defines every path and image again (for a fresh Replayer). */
  invalidateDraw(): void { this.wasm.invalidate_draw(); }

  /** A PNG of the active artboard at `pose` (default: the current one), fitted into width × height. */
  renderFrame(width: number, height: number, pose: Pose | null = this.#pose): Uint8Array {
    return this.run(() => this.wasm.render_frame(pose?.animation, pose?.time ?? 0, width, height));
  }

  renderStrip(options: { from: number; to: number; count: number; width: number; height: number; animation?: number }): Uint8Array {
    const { from, to, count, width, height, animation } = options;
    return this.run(() => this.wasm.render_strip(animation, from, to, count, width, height));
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

/** The JSON Schema of one `apply` command; needs the WASM module initialized (`EditorCore.create`). */
export function commandSchema(): Record<string, unknown> {
  return JSON.parse(command_schema());
}
