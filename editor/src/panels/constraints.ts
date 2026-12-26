import type { EditorCore } from '../core/editor-core';
import type { BoneInfo, ConstraintInfo, ConstraintKind, TreeNode } from '../core/types';

export type ConstraintsCore = Pick<EditorCore, 'tree' | 'geometryShapes' | 'apply' | 'begin' | 'commit' | 'rollback'>;

const NODE_TYPES = new Set(['Group', 'Bone', 'Shape', 'Image', 'Text']);

export interface TargetOption {
  id: number;
  type: string;
  label: string;
}

export function collectNodes(root: TreeNode | null, excludeId: number): TreeNode[] {
  if (!root) return [];
  const out: TreeNode[] = [];
  const walk = (n: TreeNode) => {
    if (n.id !== excludeId && NODE_TYPES.has(n.type)) out.push(n);
    for (const c of n.children) walk(c);
  };
  walk(root);
  return out;
}

export function ikChainIds(nodeId: number, bones: readonly BoneInfo[], chainCount: number): Set<number> {
  const byId = new Map(bones.map((b) => [b.id, b]));
  const blocked = new Set<number>();
  let cur: number | null = nodeId;
  let rem = Math.max(1, chainCount);
  while (cur != null && rem > 0) {
    const bone = byId.get(cur);
    if (!bone) break;
    blocked.add(bone.id);
    rem -= 1;
    cur = bone.parentId;
  }
  return blocked;
}

/** The Shapes with a path that `nodeId` can follow. */
export function pathOptions(core: Pick<EditorCore, 'tree' | 'geometryShapes'>, nodeId: number): TargetOption[] {
  const withGeometry = new Set(core.geometryShapes());
  return buildTargetOptions(core, nodeId).filter((o) => withGeometry.has(o.id));
}

export function buildTargetOptions(core: Pick<EditorCore, 'tree'>, nodeId: number): TargetOption[] {
  const nodes = collectNodes(core.tree(), nodeId);
  const counts = new Map<string, number>();
  for (const n of nodes) counts.set(n.name, (counts.get(n.name) ?? 0) + 1);
  return nodes.map((n) => ({
    id: n.id,
    type: n.type,
    label: (counts.get(n.name) ?? 0) > 1 ? `${n.name} (${n.id})` : n.name,
  }));
}

export function targetsForKind(
  core: ConstraintsCore,
  options: readonly TargetOption[],
  bones: readonly BoneInfo[],
  nodeId: number,
  type: ConstraintInfo['type'],
  chainCount: number,
): TargetOption[] {
  if (type === 'ik') {
    const blocked = ikChainIds(nodeId, bones, chainCount);
    return options.filter((o) => !blocked.has(o.id));
  }
  if (type === 'followPath') {
    const withGeometry = new Set(core.geometryShapes());
    return options.filter((o) => withGeometry.has(o.id));
  }
  return [...options];
}

export function defaultKind(type: ConstraintInfo['type'], ikChain: number): ConstraintKind {
  switch (type) {
    case 'ik': return { type: 'ik', chainCount: ikChain };
    case 'transform': return { type: 'transform' };
    case 'rotation': return { type: 'rotation' };
    case 'scale': return { type: 'scale' };
    case 'distance': return { type: 'distance', distance: 50, distanceMode: 'limit' };
    case 'followPath': return { type: 'followPath' };
  }
}
