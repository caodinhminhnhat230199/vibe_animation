export type Matrix = [number, number, number, number, number, number];
export type Rect = [number, number, number, number]; // x, y, w, h
export type Pt2 = [number, number];
export type JsonValue = number | string | boolean;
export type Command =
  | { op: 'create'; object: { type: string | number; id?: number; parentId?: number; props?: Record<string, JsonValue> }; index?: number }
  | { op: 'delete'; id: number }
  | { op: 'set'; id: number; key: string | number; value: JsonValue }
  | { op: 'unset'; id: number; key: string | number }
  | { op: 'move'; id: number; parentId?: number; index?: number }
  | { op: 'transform'; ids: number[]; matrix: Matrix };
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
