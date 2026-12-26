import type { EditorCore } from '../core/editor-core';
import type { Command, Pt2, TreeNode } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { toArtboard } from '../viewport/camera';
import type { KeyIn, PointerIn, Tool } from './tool';

type Core = Pick<EditorCore, 'apply' | 'artboard' | 'shape' | 'text' | 'tree'>;

let pixel: CanvasRenderingContext2D | null = null;

/** The '#RRGGBB' shown at `at` (CSS px) on `canvas`. Read through a 1 px copy: reading the canvas itself would slow its drawing. */
export function canvasColor(canvas: HTMLCanvasElement | null, at: Pt2): string | null {
  if (!canvas || canvas.clientWidth === 0) return null;
  if (!pixel) {
    const one = document.createElement('canvas');
    one.width = one.height = 1;
    pixel = one.getContext('2d', { willReadFrequently: true });
  }
  if (!pixel) return null;
  const scale = canvas.width / canvas.clientWidth;
  pixel.clearRect(0, 0, 1, 1);
  pixel.drawImage(canvas, Math.floor(at[0] * scale), Math.floor(at[1] * scale), 1, 1, 0, 0, 1, 1);
  const [r, g, b, a] = pixel.getImageData(0, 0, 1, 1).data;
  return a === 0 ? null : `#${[r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('')}`.toUpperCase();
}

/**
 * A click gives the color under the pointer to the selected layers in one undo step: the first solid fill of a Shape
 * (its stroke when it has no fill), the color of a Text. The cursor shows the color.
 */
export class EyedropperTool implements Tool {
  readonly #core: Core;
  readonly #ui: Store<UiState>;
  readonly #sample: (at: Pt2) => string | null;

  constructor(core: Core, ui: Store<UiState>, sample: (at: Pt2) => string | null) {
    this.#core = core;
    this.#ui = ui;
    this.#sample = sample;
  }

  #color(p: PointerIn): string | null {
    const board = this.#core.artboard();
    const [x, y] = toArtboard(this.#ui.get().camera, [p.x, p.y]);
    return board && x >= 0 && y >= 0 && x < board.width && y < board.height ? this.#sample([p.x, p.y]) : null;
  }

  down(): void {}
  move(): void {}
  cancel(): void {}

  up(p: PointerIn): void {
    const color = this.#color(p);
    if (!color) return;
    const cmds = this.#commands(`#FF${color.slice(1)}`);
    if (cmds.length > 0) this.#core.apply(cmds);
    this.#ui.set({ tool: 'select', status: `Picked ${color}${cmds.length > 0 ? '' : '. No selected layer has a solid color to change'}` });
  }

  #commands(value: string): Command[] {
    const selected = new Set(this.#ui.get().selection);
    const out: Command[] = [];
    const set = (id: number) => out.push({ op: 'set', id, key: 'color', value });
    const walk = (n: TreeNode) => {
      if (selected.has(n.id) && n.type === 'Text') this.#core.text(n.id).runs.forEach((run) => set(run.id));
      if (selected.has(n.id) && n.type === 'Shape') {
        const { fills, strokes } = this.#core.shape(n.id);
        const solid = (fills.length > 0 ? fills : strokes).find((o) => o.paint?.type === 'SolidColor')?.paint;
        if (solid) set(solid.id);
      }
      n.children.forEach(walk);
    };
    const tree = this.#core.tree();
    if (tree) walk(tree);
    return out;
  }

  key(k: KeyIn): boolean {
    if (k.key !== 'Escape') return false;
    this.#ui.set({ tool: 'select' });
    return true;
  }

  cursor(p: PointerIn): string {
    const color = this.#color(p);
    if (!color) return 'crosshair';
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><path d="M8 0v16M0 8h16" stroke="#fff" stroke-width="3"/><path d="M8 0v16M0 8h16" stroke="#000"/><circle cx="22" cy="22" r="8" fill="${color}" stroke="#fff" stroke-width="2"/></svg>`;
    return `url("data:image/svg+xml,${encodeURIComponent(svg)}") 8 8, crosshair`;
  }
}
