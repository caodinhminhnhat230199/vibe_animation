// What the templates share: SVG path input, confetti, and a short way to write animations and state machines.
import { createBuilder } from '../year-recap/builder.mjs';

export const C = {
  ink: '#FF1B1433', white: '#FFFFFFFF', red: '#FFFF5436', yellow: '#FFFFC531', indigo: '#FF3A2BD6',
  mint: '#FF7CE0B5', green: '#FF1FA971', lilac: '#FFCDBBFF', sand: '#FFF3EEE4', grey: '#FFE4E1EC', none: '#00FFFFFF',
};
/** The editor swaps this for its bundled Roboto, so each file does not carry its own copy. */
const FONT_BYTES = '$roboto';
const BASE = { x: 0, y: 0, rotation: 0, scaleX: 1, scaleY: 1, opacity: 1, start: 0, end: 1, offset: 0, progress: 1 };

export function template(name, width, height, props = {}) {
  const b = createBuilder();
  const { add, objects } = b;
  const board = add('Artboard', 0, { name, width, height, ...props });
  let font;

  const child = (parent, type) => objects.find((o) => o.parentId === parent && o.type === type)?.id;
  /** The colour object of a shape's fill or stroke, to animate `color`. */
  const color = (shape, kind = 'Fill') => child(child(shape, kind), 'SolidColor');
  /** Adds a TrimPath to a shape's stroke. */
  const trim = (shape, props = {}) => add('TrimPath', child(shape, 'Stroke'), props);
  const background = (c) => b.rect(board, width / 2, height / 2, width, height, { fill: c }, { name: 'Background' });

  /** One shape from absolute `M`, `L`, `C` and `Z` commands; every `M` starts a contour. */
  const curve = (parent, d, { fill, stroke, thickness = 4 } = {}, props = {}) => {
    const shape = add('Shape', parent, props);
    for (const contour of d.split('M').slice(1)) {
      const points = [];
      for (const [, op, args] of `M${contour}`.matchAll(/([MLC])([^MLCZ]*)/g)) {
        const n = args.trim().split(/[\s,]+/).map(Number);
        for (let i = 0; i < n.length; i += op === 'C' ? 6 : 2) {
          if (op === 'C') {
            Object.assign(points.at(-1), { out: [n[i], n[i + 1]] });
            points.push({ at: [n[i + 4], n[i + 5]], in: [n[i + 2], n[i + 3]] });
          } else points.push({ at: [n[i], n[i + 1]] });
        }
      }
      const closed = contour.includes('Z');
      const [first, last] = [points[0], points.at(-1)];
      if (closed && points.length > 1 && first.at.every((v, i) => v === last.at[i])) {
        first.in = last.in;
        points.pop();
      }
      const path = add('PointsPath', shape, { closed });
      for (const { at: [x, y], in: i, out: o } of points) {
        const rel = (p, kx, ky) => (p ? { [kx]: Number((p[0] - x).toFixed(3)), [ky]: Number((p[1] - y).toFixed(3)) } : {});
        add('Vertex', path, { x, y, ...((i || o) && { vertexKind: 'cubic' }), ...rel(i, 'inX', 'inY'), ...rel(o, 'outX', 'outY') });
      }
    }
    if (fill) add('SolidColor', add('Fill', shape), { color: fill });
    if (stroke) add('SolidColor', add('Stroke', shape, { thickness, cap: 'round', join: 'round' }), { color: stroke });
    return shape;
  };

  /** One line of text centred on (x, y); returns the Text, its run, and the style for more runs. */
  const label = (parent, x, y, text, fontSize, c, { width: w = width - 32, ...props } = {}) => {
    font ??= add('FontAsset', 0, { name: 'Roboto', bytes: FONT_BYTES });
    const id = add('Text', parent, { name: text || 'Label', x, y, width: w, height: fontSize * 1.2, align: 'center', ...props });
    const style = { fontId: font, fontSize, color: c };
    return { id, run: add('TextRun', id, { ...style, text }), style };
  };

  /** Pieces flying out of (x, y) from `t` on; returns a function that keys them in a clip. */
  const confetti = (parent, x, y, count, reach, colors = [C.yellow, C.red, C.indigo, C.mint]) => {
    const g = b.group(parent, { name: 'Confetti', x, y });
    const pieces = Array.from({ length: count }, (_, i) => {
      const angle = (i / count) * Math.PI * 2 + (i % 3) * 0.12;
      const far = reach * (0.72 + 0.28 * ((i * 7) % 5) / 4);
      const style = { fill: colors[i % colors.length], radius: 2 };
      const id = i % 3 === 0 ? b.ellipse(g, 0, 0, 9, 9, style, { name: `Dot ${i + 1}`, opacity: 0 })
        : b.rect(g, 0, 0, 7, 13, style, { name: `Paper ${i + 1}`, opacity: 0 });
      return { id, dx: Math.cos(angle) * far, dy: Math.sin(angle) * far, turn: (i % 2 ? 1 : -1) * (140 + i * 13) };
    });
    return (key, t, life = 1) => {
      for (const { id, dx, dy, turn } of pieces) {
        key(id, 'x', [0, 0], [t, 0], [t + life, dx, 'out']);
        key(id, 'y', [0, 0], [t, 0], [t + life * 0.55, dy, 'out'], [t + life, dy + 34, 'in']);
        key(id, 'rotation', [0, 0], [t, 0], [t + life, turn, 'out']);
        key(id, 'opacity', [0, 0], [t, 0], [t + 0.02, 1, 'linear'], [t + life * 0.6, 1], [t + life, 0, 'in']);
      }
    };
  };

  /** A clip: `key(id, prop, [time, value, easeIntoIt], …)`. A key at a time already used replaces it. */
  const clip = (name, duration, author, loop = 'oneShot') => {
    const slots = new Map();
    author((id, prop, ...keys) => {
      const out = [];
      for (const [t, v, e] of keys) {
        if (out.at(-1)?.t === t) out.pop();
        if (out.length && e) out.at(-1).e = e;
        out.push({ t, v });
      }
      slots.set(`${id}.${prop}`, { id, prop, keys: out });
    });
    return { name, duration, slots, loop };
  };
  const write = (c) => (c.id ??= b.writeAnimation(c.name, c.duration, c.slots, { loop: c.loop }));
  const rest = ({ id, prop }) => {
    const v = objects[id - 1][prop] ?? BASE[prop];
    return prop === 'rotation' ? (v * 180) / Math.PI : v;
  };

  /** A state machine. Every state of a layer keys every slot of the layer, so an interrupted effect never sticks. */
  const machine = (machineName) => {
    const sm = add('StateMachine', 0, { name: machineName });
    return {
      trigger: (n) => add('TriggerInput', sm, { name: n }),
      bool: (n) => add('BoolInput', sm, { name: n }),
      /** `change`: setTrue, setFalse or toggle for a bool; nothing for a trigger. */
      listen: (targetId, pointerEvent, inputId, change) => add(change ? 'ListenerBoolChange' : 'ListenerTriggerChange',
        add('Listener', sm, { targetId, pointerEvent }), { inputId, ...(change && { boolChange: change }) }),
      /** `transitions`: `[from, to, { on: input | [input, bool], after: share of the clip, mix: seconds }]`. */
      layer: (layerName, clips, transitions = [], events = {}) => {
        const layer = add('StateMachineLayer', sm, { name: layerName });
        const all = new Map(clips.flatMap((c) => [...c.slots]));
        for (const c of clips) for (const [k, s] of all)
          if (!c.slots.has(k)) c.slots.set(k, { id: s.id, prop: s.prop, keys: [{ t: 0, v: rest(s) }] });
        const states = Object.fromEntries(clips.map((c, i) => [c.name, add('AnimationState', layer, { animationId: write(c), x: 180 + i * 190, y: 80 + (i % 2) * 90 })]));
        add('StateTransition', add('EntryState', layer), { targetId: states[clips[0].name], duration: 0 });
        for (const [from, to, { on, after = 0, mix = 0 } = {}] of transitions) {
          const t = add('StateTransition', states[from], { targetId: states[to], duration: mix, exitTime: after, interruptible: mix > 0 });
          if (Array.isArray(on)) add('BoolCondition', t, { inputId: on[0], op: on[1] ? 'equal' : 'notEqual' });
          else if (on) add('TriggerCondition', t, { inputId: on });
        }
        for (const [state, event] of Object.entries(events)) add('StateEvent', states[state], { eventId: add('Event', 0, { name: event }), when: 'enter' });
      },
    };
  };

  /** Hover and press feedback on `group`, as its own layer. */
  const pressable = (sm, group, target) => {
    const [hover, down] = [sm.bool('hover'), sm.bool('down')];
    sm.listen(target, 'enter', hover, 'setTrue');
    sm.listen(target, 'exit', hover, 'setFalse');
    sm.listen(target, 'down', down, 'setTrue');
    sm.listen(target, 'up', down, 'setFalse');
    sm.listen(target, 'exit', down, 'setFalse');
    const pose = (n, v) => clip(n, 0.1, (key) => { key(group, 'scaleX', [0, v]); key(group, 'scaleY', [0, v]); });
    sm.layer('Press', [pose('Up', 1), pose('Hover', 1.05), pose('Down', 0.94)], [
      ['Up', 'Down', { on: [down, true], mix: 0.08 }], ['Hover', 'Down', { on: [down, true], mix: 0.08 }],
      ['Down', 'Up', { on: [down, false], mix: 0.14 }],
      ['Up', 'Hover', { on: [hover, true], mix: 0.14 }], ['Hover', 'Up', { on: [hover, false], mix: 0.14 }],
    ]);
  };

  return { ...b, board, child, color, trim, background, curve, label, confetti, clip, write, machine, pressable };
}
