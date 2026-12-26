import type { EditorCore } from '../core/editor-core';
import { LiveEdit } from '../core/live';
import { treeIds, type Command, type Pt2, type RigInfo, type SkinWeightInfo, type TreeNode } from '../core/types';
import type { Store } from '../store/store';
import { defaultWeights, type Camera, type UiState, type WeightSettings } from '../store/ui';
import { toArtboard, toScreen } from '../viewport/camera';
import { tolerance, type KeyIn, type PointerIn, type Tool } from './tool';
import { applyWeightBrush, type BrushVertex } from './weight_brush';

type Core = Pick<EditorCore, 'tree' | 'rig' | 'skinPoints' | 'hitTest' | 'apply' | 'begin' | 'commit' | 'rollback' | 'revision'>;

const RADII = [2, 1000] as const;
const find = (n: TreeNode | null, id: number): TreeNode | null =>
  !n || n.id === id ? n : n.children.reduce<TreeNode | null>((hit, c) => hit ?? find(c, id), null);

/** The skins of the selected layers and of the layers inside them. */
export function selectedSkins(core: Pick<EditorCore, 'tree' | 'rig'>, selection: readonly number[], rig: RigInfo = core.rig()) {
  if (rig.skins.length === 0) return [];
  const tree = core.tree();
  const ids = new Set(selection.flatMap((id) => [...treeIds(find(tree, id))]));
  return rig.skins.filter((s) => ids.has(s.shapeId));
}

/**
 * Paints how much a bone moves the vertices under the brush. One drag is one undo step; ⌥ takes weight away, `[` `]`
 * change the radius. A press on another layer with a skin selects it first.
 */
export class WeightTool implements Tool {
  readonly #core: Core;
  readonly #ui: Store<UiState>;
  readonly #live: LiveEdit;
  #cache: { key: string; bones: number[]; vertices: BrushVertex[] } | null = null;
  #drag: { bone: number; vertices: Map<number, BrushVertex>; painted: Set<number>; last: Pt2 } | null = null;
  #hover: PointerIn | null = null;

  constructor(core: Core, ui: Store<UiState>) {
    this.#core = core;
    this.#ui = ui;
    this.#live = new LiveEdit(core);
  }

  get #settings(): WeightSettings {
    return this.#ui.get().weights ?? defaultWeights;
  }

  /** The selection's vertices where they are drawn, read again when the document or the pose changes. */
  #skins() {
    const { selection } = this.#ui.get();
    const key = `${this.#core.revision}:${selection.join()}`;
    if (this.#cache?.key !== key) {
      const skins = selectedSkins(this.#core, selection);
      const vertices = skins.flatMap((skin) => {
        const points = this.#core.skinPoints(skin.id);
        return skin.vertices.flatMap((v, i) => (points[i] ? [{ id: v.id, pos: points[i], weights: v.weights }] : []));
      });
      this.#cache = { key, vertices, bones: [...new Set(skins.flatMap((s) => s.boneIds))] };
    }
    return this.#cache;
  }

  #bone(): number | undefined {
    const { bones } = this.#skins();
    const { boneId } = this.#settings;
    return boneId !== null && bones.includes(boneId) ? boneId : bones[0];
  }

  down(p: PointerIn): void {
    const at = toArtboard(this.#ui.get().camera, [p.x, p.y]);
    if (this.#skins().vertices.length === 0) {
      const hit = this.#core.hitTest(at[0], at[1], tolerance(this.#ui.get().camera.zoom))?.[0];
      if (hit === undefined || selectedSkins(this.#core, [hit]).length === 0) {
        return this.#ui.set({ status: 'Select a layer that is bound to bones, then paint its weights.' });
      }
      return this.#ui.set({ selection: [hit], status: '' });
    }
    const bone = this.#bone();
    if (bone === undefined) return;
    this.#drag = { bone, vertices: new Map(this.#skins().vertices.map((v) => [v.id, v])), painted: new Set(), last: at };
    this.#dab(at, p.alt);
  }

  #dab(center: Pt2, alt: boolean): void {
    const drag = this.#drag;
    if (!drag) return;
    const { radius, strength, mode } = this.#settings;
    drag.last = center;
    const cmds = applyWeightBrush([...drag.vertices.values()], {
      center, radius, strength, boneId: drag.bone, mode: !alt || mode === 'smooth' ? mode : mode === 'add' ? 'subtract' : 'add',
    });
    for (const c of cmds) {
      if (c.op !== 'setVertexWeights') continue;
      drag.painted.add(c.vertexId);
      drag.vertices.set(c.vertexId, { ...drag.vertices.get(c.vertexId)!, weights: c.weights as SkinWeightInfo[] });
    }
    if (cmds.length === 0) {
      if (mode !== 'smooth' && (mode === 'subtract') !== alt && [...drag.vertices.values()].some((v) => Math.hypot(v.pos[0] - center[0], v.pos[1] - center[1]) < radius)) {
        this.#ui.set({ status: 'Nothing to take away here: a point needs a second bone to hand its weight to. Paint that bone instead.' });
      }
      return;
    }
    this.#live.drag([...drag.painted].map((id): Command => ({ op: 'setVertexWeights', vertexId: id, weights: [...drag.vertices.get(id)!.weights] })));
  }

  move(p: PointerIn): void {
    this.#hover = p;
    if (!this.#drag) return;
    const to = toArtboard(this.#ui.get().camera, [p.x, p.y]);
    if (Math.hypot(to[0] - this.#drag.last[0], to[1] - this.#drag.last[1]) >= this.#settings.radius / 5) this.#dab(to, p.alt);
  }

  up(): void {
    this.#drag = null;
    this.#live.commit();
  }

  cancel(): void {
    this.#drag = null;
    this.#live.cancel();
  }

  key(k: KeyIn): boolean {
    if (k.key === 'Escape') {
      if (this.#drag) this.cancel();
      else this.#ui.set({ tool: 'select' });
      return true;
    }
    if (k.mod || k.alt || (k.key !== '[' && k.key !== ']')) return false;
    const radius = Math.round(this.#settings.radius * (k.key === ']' ? 1.25 : 0.8));
    this.#ui.set({ weights: { ...this.#settings, radius: Math.min(RADII[1], Math.max(RADII[0], radius)) } });
    return true;
  }

  cursor(): string {
    return 'crosshair';
  }

  /** Each vertex from blue (the bone does not move it) to red (it moves with the bone), and the brush. */
  overlay(ctx: CanvasRenderingContext2D, camera: Camera): void {
    const bone = this.#bone();
    ctx.save();
    ctx.lineWidth = 1;
    ctx.strokeStyle = '#ffffff';
    for (const v of this.#skins().vertices) {
      const total = v.weights.reduce((sum, w) => sum + w.weight, 0);
      const part = total > 0 ? (v.weights.find((w) => w.boneId === bone)?.weight ?? 0) / total : 0;
      const [x, y] = toScreen(camera, v.pos);
      ctx.fillStyle = `hsl(${Math.round(220 * (1 - part))} 90% 50%)`;
      ctx.beginPath();
      ctx.arc(x, y, 3.5, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    }
    if (this.#hover) {
      ctx.strokeStyle = '#0d99ff';
      ctx.beginPath();
      ctx.arc(this.#hover.x, this.#hover.y, this.#settings.radius * camera.zoom, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.restore();
  }
}
