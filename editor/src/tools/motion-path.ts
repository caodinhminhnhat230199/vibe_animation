import type { EditorCore } from '../core/editor-core';
import { LiveEdit } from '../core/live';
import type { Command, MotionPathInfo, Pt2 } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';

export type MotionPathCore = Pick<EditorCore, 'begin' | 'commit' | 'rollback'>
  & Partial<Pick<EditorCore, 'motionPath' | 'docRevision' | 'baseProps' | 'applyAt'>>;
/** The key held by a drag, or the place on the path where a drag makes one. */
export interface PathGrab { animation: number; id: number; time: number; missing: { key: 'x' | 'y'; times: number[] }[] }

const PICK_PX = 6;

/** Drags the keys of the motion path the viewport shows for the selected layer in Animate mode. */
export class MotionPathHandles {
  readonly #core: MotionPathCore;
  readonly #ui: Store<UiState>;
  #cache: { key: string; path: MotionPathInfo | null } | null = null;
  #held: PathGrab | null = null;
  readonly #live: LiveEdit;

  constructor(core: MotionPathCore, ui: Store<UiState>) {
    this.#core = core;
    this.#ui = ui;
    // Keys at the held key's own time; the playhead stays where it is.
    const apply = (cmds: Command[]) => (this.#held ? core.applyAt!({ animation: this.#held.animation, time: this.#held.time }, cmds) : []);
    this.#live = new LiveEdit({ apply, begin: () => core.begin(), commit: () => core.commit(), rollback: () => core.rollback() });
  }

  #path(): MotionPathInfo | null {
    const { mode, animation, selection, playing, locked } = this.#ui.get();
    if (!this.#core.motionPath || mode !== 'animate' || animation === null || playing || selection.length !== 1 || locked?.includes(selection[0])) return null;
    const key = `${this.#core.docRevision}:${animation}:${selection[0]}`;
    if (this.#cache?.key !== key) {
      let path: MotionPathInfo | null = null;
      try {
        path = this.#core.motionPath(animation, selection[0], 32); // the samples the viewport draws
      } catch { /* not a layer: no path */ }
      this.#cache = { key, path };
    }
    return this.#cache.path;
  }

  /** What a press at artboard point `a` grabs: a key, or with `between` also a dot of the path between two keys. */
  pick(a: Pt2, zoom: number, between: boolean): PathGrab | null {
    const path = this.#path();
    if (!path || path.keyframes.length === 0) return null;
    const near = (dots: readonly { time: number; x: number; y: number }[]) => {
      const d = (p: { x: number; y: number }) => Math.hypot(p.x - a[0], p.y - a[1]);
      const best = dots.reduce((m, p) => (d(p) < d(m) ? p : m), dots[0]);
      return best && d(best) <= PICK_PX / zoom ? best : null;
    };
    const { keyframes: keys } = path;
    const moving = path.samples.filter((s) => s.time > keys[0].time && s.time < keys[keys.length - 1].time);
    const hit = near(keys) ?? (between ? near(moving) : null);
    if (!hit) return null;
    // An axis without any key: one key alone would move the whole path along it.
    const times = keys.map((k) => k.time);
    const missing = (['x', 'y'] as const)
      .filter((axis) => keys.every((k) => (axis === 'x' ? k.keyXId : k.keyYId) === null)).map((key) => ({ key, times }));
    return { animation: path.animationId, id: path.nodeId, time: hit.time, missing };
  }

  drag(grab: PathGrab, [dx, dy]: Pt2): void {
    this.#held = grab;
    const { id, animation: animationId } = grab;
    const base = grab.missing.length > 0 ? this.#core.baseProps!([id]) : {};
    this.#live.drag([
      ...grab.missing.flatMap(({ key, times }) => times.map((time): Command => ({ op: 'setKeyframe', animationId, id, key, time, value: Number(base[key]?.value ?? 0) }))),
      { op: 'transform', ids: [id], matrix: [1, 0, 0, 1, dx, dy] },
    ]);
  }

  commit(): void {
    this.#live.commit();
    this.#held = null;
  }

  cancel(): void {
    this.#live.cancel();
    this.#held = null;
  }
}
