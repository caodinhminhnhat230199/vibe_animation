import { topmost } from '../app/selection';
import type { EditorCore } from '../core/editor-core';
import { captureMotion, motionCommands, myMotions, saveMotions, type MyMotion } from '../core/my-motions';
import { EditorError, type AnimationInfo, type TreeNode } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';

/** What a motion needs selected: any layers, layers with a stroke, layers whose position is animated, one shape, a leader and a follower, or two drawn paths. */
type Needs = 'any' | 'stroke' | 'moving' | 'shape' | 'pair' | 'paths';
export interface Motion {
  id: string; label: string; group: string; needs: Needs; duration: number;
  /** It ends where it began, so a new animation for it loops. */
  loops?: boolean;
  /** The highest strength the core takes (character presets stop at 1). */
  max?: number;
  hint?: string;
}
export interface MotionSettings { duration: number; strength: number; stagger: number }
export type MotionCore = Pick<EditorCore, 'tree' | 'shape' | 'animations' | 'apply' | 'begin' | 'commit' | 'rollback' | 'callTool' | 'effects' | 'baseProps'>;

const MAX_LAYERS = 32;

const list = (group: string, items: (Omit<Motion, 'group' | 'needs'> & { needs?: Needs })[]): Motion[] =>
  items.map((m) => ({ needs: 'any', ...m, group }));

export const MOTIONS: Motion[] = [
  ...list('In and out', [
    { id: 'fadeIn', label: 'Fade in', duration: 0.4 },
    { id: 'popIn', label: 'Pop in', duration: 0.5 },
    { id: 'slideUp', label: 'Slide up', duration: 0.5 },
    { id: 'overshoot', label: 'Drop in', duration: 0.6 },
    { id: 'radialBurst', label: 'Burst out', duration: 0.6, hint: 'Layers fly out from the middle of the selection' },
    { id: 'suckIn', label: 'Suck in', duration: 0.5, hint: 'Layers shrink into the middle of the selection' },
    { id: 'drawOn', label: 'Draw on', duration: 1, needs: 'stroke' },
  ]),
  ...list('Emphasis', [
    { id: 'shake', label: 'Shake', duration: 0.4 },
    { id: 'pulseGlow', label: 'Pulse', duration: 1, loops: true },
    { id: 'squashStretch', label: 'Squash', duration: 0.6 },
    { id: 'anticipation', label: 'Wind up', duration: 0.6 },
    { id: 'twinkle', label: 'Twinkle', duration: 1, loops: true },
    { id: 'shockwave', label: 'Shockwave', duration: 0.6 },
    { id: 'wiggle', label: 'Wiggle', duration: 2, loops: true },
    { id: 'flicker', label: 'Flicker', duration: 1.5, loops: true },
    { id: 'sheen', label: 'Sheen', duration: 0.6, needs: 'shape', hint: 'A band of light sweeps across the shape' },
    { id: 'borderSweep', label: 'Border sweep', duration: 1.2, needs: 'stroke' },
  ]),
  ...list('Character', [
    { id: 'breathe', label: 'Breathe', duration: 2.4, loops: true, max: 1 },
    { id: 'blink', label: 'Blink', duration: 4, loops: true, max: 1 },
    { id: 'idleSway', label: 'Sway', duration: 3, loops: true, max: 1 },
    { id: 'hop', label: 'Hop', duration: 0.8, max: 1 },
    { id: 'nod', label: 'Nod', duration: 0.8, max: 1 },
    { id: 'wave', label: 'Wave', duration: 1.2, loops: true, max: 1 },
    { id: 'tailWag', label: 'Tail wag', duration: 1, loops: true, max: 1 },
    { id: 'earFlick', label: 'Ear flick', duration: 1, max: 1 },
  ]),
  ...list('Effects', [
    { id: 'particleBurst', label: 'Particles', duration: 0.8, needs: 'shape', hint: 'Copies of the shape fly out and shrink' },
    { id: 'motionBlur', label: 'Motion blur', duration: 1, needs: 'moving', hint: 'Blurs the layer by how fast it moves; press again after changing the motion' },
    { id: 'followThrough', label: 'Follow', duration: 1, needs: 'pair', hint: 'The second layer trails the first one’s motion like a spring' },
    { id: 'morphPath', label: 'Morph', duration: 0.6, needs: 'paths', hint: 'The first path takes the outline of the second' },
  ]),
];

/** The properties a follower can trail, the likeliest first. */
const FOLLOWED = ['rotation', 'x', 'y', 'scaleX', 'scaleY'];

const within = (root: TreeNode | null, id: number): TreeNode[] => {
  const all = (n: TreeNode): TreeNode[] => [n, ...n.children.flatMap(all)];
  const node = root && all(root).find((n) => n.id === id);
  return node ? all(node) : [];
};
const shapesIn = (core: MotionCore, id: number) => within(core.tree(), id).filter((n) => n.type === 'Shape');
const strokesIn = (core: MotionCore, id: number) => shapesIn(core, id).flatMap((n) => core.shape(n.id).strokes);
const NO_STROKE = 'Add a stroke to the layer first';
/** Whether `id` holds a stroke. A big import counts as having one: the panel asks on every move of a drag. */
const mayHaveStroke = (core: MotionCore, id: number) => {
  const shapes = shapesIn(core, id);
  return shapes.length > MAX_LAYERS || shapes.some((n) => core.shape(n.id).strokes.length > 0);
};
const pathOf = (core: MotionCore, id: number): number | null => {
  const node = within(core.tree(), id)[0];
  const geometry = node?.type === 'Shape' ? core.shape(id).geometry : [];
  return geometry.length === 1 && geometry[0]!.type === 'PointsPath' ? geometry[0]!.id : null;
};
const drivenKey = (anim: AnimationInfo | undefined, driver: number) =>
  FOLLOWED.find((key) => anim?.properties.some((p) => p.objectId === driver && p.key === key && p.keyframes.length > 1));

const moves = (anim: AnimationInfo | undefined, id: number) =>
  anim?.properties.some((p) => p.objectId === id && (p.key === 'x' || p.key === 'y') && p.keyframes.length > 1) ?? false;

/** The animation a motion goes into: the selected one, or none yet. */
const target = (core: MotionCore, ui: Store<UiState>) => core.animations().find((a) => a.id === ui.get().animation);

/** Why `motion` cannot run on `ids`, or null when it can. */
export function misfit(core: MotionCore, ui: Store<UiState>, ids: number[], motion: Motion): string | null {
  if (ids.length === 0) return 'Select a layer first';
  if (ids.length > MAX_LAYERS) return `Select at most ${MAX_LAYERS} layers`;
  switch (motion.needs) {
    case 'any': return null;
    case 'stroke': return ids.every((id) => mayHaveStroke(core, id)) ? null : NO_STROKE;
    case 'moving': return ids.every((id) => moves(target(core, ui), id)) ? null : 'Animate the position first, then add this';
    case 'shape': return ids.length === 1 && within(core.tree(), ids[0]!)[0]?.type === 'Shape' ? null : 'Select one shape';
    case 'paths': return ids.length === 2 && ids.every((id) => pathOf(core, id) !== null) ? null : 'Select two layers drawn with the pen';
    case 'pair':
      if (ids.length !== 2) return 'Select two layers: the leader, then the follower';
      return drivenKey(target(core, ui), ids[0]!) ? null : 'Animate the first of the two layers, then add this';
  }
}

/** The blurs Motion blur made in this session, which a second press may replace; any other is the user's own. */
const made = new WeakMap<object, Set<number>>();
function madeBlurs(core: MotionCore): Set<number> {
  let ids = made.get(core);
  if (!ids) made.set(core, (ids = new Set()));
  return ids;
}

/**
 * Adds `motion` to the selected animation at the playhead, as one undo step, and plays it. Without an animation it
 * makes one; an animation that ends too early is lengthened. Throws an EditorError, with the document as it was, when
 * the motion does not fit the layers.
 */
export function applyMotion(core: MotionCore, ui: Store<UiState>, selection: number[], motion: Motion, settings: MotionSettings): void {
  const ids = topmost(core.tree(), selection);
  const reason = misfit(core, ui, ids, motion);
  if (reason) throw new EditorError('badQuery', reason);
  const strokes = motion.needs === 'stroke' ? ids.map((id) => strokesIn(core, id)) : [];
  if (strokes.some((own) => own.length === 0)) throw new EditorError('badQuery', NO_STROKE);
  const anim = target(core, ui);
  const { duration } = settings;
  // A motion blur covers the motion that is there; it needs no time of its own.
  const span = motion.needs === 'moving' ? 0 : duration + settings.stagger * (motion.needs === 'any' || motion.needs === 'stroke' ? ids.length - 1 : 0);
  const intensity = Math.min(settings.strength, motion.max ?? Infinity);
  atPlayhead(core, ui, span, motion.loops === true, (at) => {
    const { animationId } = at;
    switch (motion.id) {
      case 'sheen':
        core.callTool('sheen', { ...at, id: ids[0], duration });
        break;
      case 'particleBurst':
        core.callTool('particle_burst', {
          ...at, sourceId: ids[0], count: 12, lifetime: duration, speed: [80 * settings.strength, 160 * settings.strength], gravity: 120,
        });
        break;
      case 'motionBlur': {
        const blurs = new Set(anim?.properties.filter((p) => p.key === 'blurRadius').map((p) => p.objectId));
        for (const id of ids) {
          const old = core.effects(id).filter((fx) => fx.type === 'LayerBlur' && blurs.has(fx.id));
          if (old.some((fx) => !madeBlurs(core).has(fx.id))) {
            throw new EditorError('badQuery', 'This layer already has an animated blur. Delete it in the effect stack first.');
          }
          if (old.length > 0) core.apply(old.map((fx) => ({ op: 'delete', id: fx.id })));
          const before = new Set(core.effects(id).map((fx) => fx.id));
          core.callTool('motion_blur', { animationId, id, strength: 0.02 * settings.strength, fps: Math.min(30, 590 / (anim?.duration ?? 1)) });
          for (const fx of core.effects(id)) if (fx.type === 'LayerBlur' && !before.has(fx.id)) madeBlurs(core).add(fx.id);
        }
        break;
      }
      case 'followThrough': {
        const [driverId, followerId] = ids as [number, number];
        core.callTool('follow_through', {
          animationId, driverId, followerId, key: drivenKey(anim, driverId), gain: settings.strength,
          inherit: within(core.tree(), driverId).some((n) => n.id === followerId),
        });
        break;
      }
      case 'morphPath':
        core.callTool('morph_path', { ...at, pathId: pathOf(core, ids[0]!), targetPathId: pathOf(core, ids[1]!), duration });
        break;
      default:
        if (motion.needs === 'stroke') {
          const bare = strokes.flat().filter((stroke) => !stroke.trim);
          if (bare.length > 0) core.apply(bare.map((stroke) => ({ op: 'create', object: { type: 'TrimPath', parentId: stroke.id } })));
        }
        core.callTool('animate_preset', { ...at, targets: ids, preset: motion.id, duration, stagger: settings.stagger, intensity });
    }
  });
}

/** Saves the selected layer's own movement in the selected animation under `name`. */
export function saveMotion(core: MotionCore, ui: Store<UiState>, id: number, name: string): void {
  const base = core.baseProps([id]);
  const motion = captureMotion(target(core, ui), id, (key) => Number(base[key]?.value ?? 0), name);
  if (!motion) throw new EditorError('badQuery', 'Animate the layer first, then save its motion');
  saveMotions([motion, ...myMotions.get().list]);
}

/** Adds a saved motion to the selected layers at the playhead, as `applyMotion` does. `duration` null keeps its own time. */
export function applyMyMotion(core: MotionCore, ui: Store<UiState>, selection: number[], motion: MyMotion, settings: { duration: number | null; strength: number; stagger: number }): void {
  const ids = topmost(core.tree(), selection).slice(0, MAX_LAYERS);
  if (ids.length === 0) throw new EditorError('badQuery', 'Select a layer first');
  const duration = settings.duration ?? motion.duration;
  atPlayhead(core, ui, duration + settings.stagger * (ids.length - 1), motion.loops, ({ animationId, startTime }) => {
    core.apply(ids.flatMap((id, i) => {
      const base = core.baseProps([id]);
      return motionCommands(motion, id, { animationId, startTime: startTime + i * settings.stagger }, (key) => Number(base[key]?.value ?? 0), duration / motion.duration, settings.strength);
    }));
  });
}

/** Runs `add` in the selected animation, or a new one, made long enough for `span` seconds from the playhead; one undo step. */
function atPlayhead(core: MotionCore, ui: Store<UiState>, span: number, loops: boolean, add: (at: { animationId: number; startTime: number }) => void): void {
  const s = ui.get();
  const anim = target(core, ui);
  // As when playing: the end of a finished one-shot means its start.
  const startTime = anim && s.mode === 'animate' && s.time < anim.duration ? s.time : 0;
  let animationId: number;
  core.begin();
  try {
    if (anim) {
      animationId = anim.id;
      if (startTime + span > anim.duration) core.apply([{ op: 'set', id: anim.id, key: 'duration', value: startTime + span }]);
    } else {
      animationId = core.apply([{ op: 'addAnimation', duration: loops ? span : Math.max(1, span), ...(loops && { loop: 'loop' }) }])[0]!;
    }
    add({ animationId, startTime });
    core.commit();
  } catch (e) {
    core.rollback();
    throw e;
  }
  ui.set({ mode: 'animate', tab: 'timeline', animation: animationId, time: startTime, playing: true, keys: [] });
}
