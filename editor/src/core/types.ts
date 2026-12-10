export type Matrix = [number, number, number, number, number, number];
export type Rect = [number, number, number, number]; // x, y, w, h
export type Pt2 = [number, number];
export type JsonValue = number | string | boolean;
export type ShapeKind = 'rect' | 'ellipse' | 'polygon' | 'star';
export interface NewObject { type: string | number; id?: number; parentId?: number; props?: Record<string, JsonValue>; children?: NewObject[] }
/** In the parent's space; handles are relative to the anchor (default 0). */
export interface VertexIn { x: number; y: number; inX?: number; inY?: number; outX?: number; outY?: number }
export type Command =
  | { op: 'create'; object: NewObject; index?: number }
  | { op: 'delete'; id: number }
  | { op: 'set'; id: number; key: string | number; value: JsonValue }
  | { op: 'unset'; id: number; key: string | number }
  | { op: 'move'; id: number; parentId?: number; index?: number }
  | { op: 'transform'; ids: number[]; matrix: Matrix }
  | { op: 'addShape'; parentId: number; kind: ShapeKind; rect: Rect; index?: number }
  | { op: 'addPath'; parentId: number; vertices: VertexIn[]; closed?: boolean; index?: number }
  | { op: 'place'; ids: number[]; parentId: number; index?: number }
  | { op: 'group'; ids: number[] }
  | { op: 'ungroup'; ids: number[] }
  | { op: 'duplicate'; ids: number[] }
  /** `source`: the clip's; outside references bind only when it is the core's clip source. */
  | { op: 'paste'; parentId: number; objects: NewObject[]; index?: number; source?: string }
  | { op: 'setSize'; ids: number[]; width?: number; height?: number };
export interface Clip { vbie: 'nodes'; version: 1; source: string; objects: NewObject[] }
export interface StopInfo { id: number; position: number; color: string }
export type PaintInfo =
  | { id: number; type: 'SolidColor'; color: string }
  | { id: number; type: 'LinearGradient'; startX: number; startY: number; endX: number; endY: number; stops: StopInfo[] }
  | { id: number; type: 'RadialGradient'; centerX: number; centerY: number; radius: number; stops: StopInfo[] };
export interface TrimInfo { id: number; start: number; end: number; offset: number; mode: 'sequential' | 'synchronized' }
export interface DashInfo { id: number; offset: number; segments: { id: number; length: number }[] }
export interface StrokeInfo {
  id: number; index: number; thickness: number; cap: 'butt' | 'round' | 'square'; join: 'miter' | 'round' | 'bevel'; miterLimit: number;
  paint: PaintInfo | null; trim: TrimInfo | null; dash: DashInfo | null;
}
export interface ShapeInfo {
  box: [number, number, number, number] | null; // x0, y0, x1, y1 in shape-local space
  geometry: { id: number; type: string }[];
  fills: { id: number; index: number; fillRule: 'nonzero' | 'evenodd'; paint: PaintInfo | null }[]; // index: among all the Shape's children
  strokes: StrokeInfo[];
}
export interface VertexInfo { id: number; x: number; y: number; inX: number; inY: number; outX: number; outY: number; cubic: boolean }
export interface ImportReport { width: number; height: number; paths: number; skipped: Record<string, number> }
export interface PathInfo { world: Matrix | null; paths: { id: number; closed: boolean; vertices: VertexInfo[] }[] }
export interface TreeNode { id: number; type: string; name: string; children: TreeNode[] }
export interface ArtboardInfo { id: number; name: string; width: number; height: number }
export interface PropInfo { value: JsonValue | null; mixed: boolean; animated: boolean }
export interface Bounds { aabb: Rect; obb: { corners: [Pt2, Pt2, Pt2, Pt2]; width: number; height: number; rotation: number } }
export interface EditorBlock { version: 1; selection: number[]; view: { x: number; y: number; zoom: number } }

export class EditorError extends Error {
  constructor(readonly code: string, message: string) {
    super(message);
    this.name = 'EditorError';
  }
}

/** Every id in the tree. */
export function treeIds(tree: TreeNode | null): Set<number> {
  const ids = new Set<number>();
  const walk = (n: TreeNode) => {
    ids.add(n.id);
    n.children.forEach(walk);
  };
  if (tree) walk(tree);
  return ids;
}
