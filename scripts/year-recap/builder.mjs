// A small authoring layer over format v1: scene helpers plus a state-by-state animation compiler.
const EASE = {
  out: [0.16, 1, 0.3, 1],
  in: [0.6, 0, 0.9, 0.4],
  inOut: [0.65, 0, 0.35, 1],
  back: [0.34, 1.56, 0.64, 1],
};
const RAD = Math.PI / 180; // angles are authored in degrees; the format stores radians
const DEFAULTS = { x: 0, y: 0, rotation: 0, scaleX: 1, scaleY: 1, opacity: 1 };

export function createBuilder() {
  const objects = [];
  const byId = new Map();
  const eases = new Map();
  const add = (type, parent, props = {}) => {
    const o = { type, id: objects.length + 1, ...(parent && { parentId: parent }), ...props };
    if (props.rotation) o.rotation = props.rotation * RAD;
    objects.push(o);
    byId.set(o.id, o);
    return o.id;
  };
  const ease = (name) => {
    if (name === 'linear') return undefined;
    if (name === 'hold') {
      if (!eases.has(name)) eases.set(name, add('HoldInterpolator', 0));
      return eases.get(name);
    }
    if (!eases.has(name)) {
      const [x1, y1, x2, y2] = EASE[name];
      eases.set(name, add('CubicInterpolator', 0, { x1, y1, x2, y2 }));
    }
    return eases.get(name);
  };

  // --- Scene ---
  const group = (parent, props) => add('Group', parent, props);
  const paint = (shape, { fill, stroke, thickness = 4 }) => {
    if (fill) add('SolidColor', add('Fill', shape), { color: fill });
    if (stroke) add('SolidColor', add('Stroke', shape, { thickness, cap: 'round', join: 'round' }), { color: stroke });
  };
  const rect = (parent, x, y, width, height, style = {}, props = {}) => {
    const s = add('Shape', parent, { x, y, ...props });
    add('Rect', s, { width, height, cornerRadius: style.radius ?? 0 });
    paint(s, style);
    return s;
  };
  const ellipse = (parent, x, y, width, height, style = {}, props = {}) => {
    const s = add('Shape', parent, { x, y, ...props });
    add('Ellipse', s, { width, height });
    paint(s, style);
    return s;
  };
  const path = (parent, points, style = {}, props = {}) => {
    const s = add('Shape', parent, props);
    const p = add('PointsPath', s, { closed: style.closed ?? true });
    for (const [x, y] of points) add('Vertex', p, { x, y });
    paint(s, style);
    return s;
  };
  const clip = (parent, source) => add('ClipPath', parent, { sourceId: source });

  // --- Data ---
  const vm = new Map(); // property name -> id
  const viewModel = (name, props) => {
    const id = add('ViewModel', 0, { name });
    for (const [prop, v] of Object.entries(props)) {
      const kind = typeof v === 'number' ? { vmKind: 'number', numberValue: v }
        : Array.isArray(v) ? { vmKind: 'enumKind', enumValues: v.join(','), numberValue: 0 }
        : { vmKind: 'string', stringValue: v };
      vm.set(prop, add('ViewModelProperty', id, { name: prop, ...kind }));
    }
    return id;
  };
  /** Binds `target` of `parent` to a view model property; the id animates `progress`, from `fromValue` to the value. */
  const bind = (parent, prop, target, props = {}) => {
    if (!vm.has(prop)) throw new Error(`no view model property ${prop}`);
    return add('PropertyBinding', parent, { vmPropertyId: vm.get(prop), targetProperty: target, ...props });
  };

  /**
   * Text whose box is centred on (x, y). `bold` stacks offset copies: the bundled font has one weight.
   * `str` is a string, or runs: strings and `{ bind, size, thin, ...binding props }`, whose binding ids go to `counts`.
   */
  const text = (font) => (parent, x, y, width, str, fontSize, color, { align = 'center', bold = false, counts = [], lines, ...props } = {}) => {
    const runs = [str].flat().map((r) => (typeof r === 'string' ? { text: r } : r));
    const words = runs.map((r) => r.text ?? `{${r.bind}}`).join('').replace(/\s+/g, ' ').slice(0, 40);
    const g = group(parent, { name: words, x, y, ...props });
    const height = (lines ?? runs.map((r) => r.text ?? '').join('').split('\n').length) * fontSize * 1.2;
    for (const dx of bold ? [-0.02, 0, 0.02] : [0]) {
      const t = add('Text', g, { x: dx * fontSize, width, height, align, lineHeight: 1.2 });
      for (const { text = '', size = fontSize, thin = false, bind: prop, ...props } of runs) {
        const run = add('TextRun', t, { ...(prop && { name: prop }), text, fontId: font, fontSize: size, color: thin && dx ? '#00000000' : color });
        if (prop) counts.push(bind(run, prop, 'text', props));
      }
    }
    return g;
  };

  // --- Animations ---
  const touched = new Map(); // every slot any step moves -> its base value
  const base = (id, prop) => {
    const v = byId.get(id)[prop] ?? DEFAULTS[prop];
    return prop === 'rotation' ? v / RAD : v;
  };
  const writeAnimation = (name, duration, slots, props = {}) => {
    const a = add('Animation', 0, { name, duration, ...props });
    for (const { id, prop, keys } of slots.values()) {
      const k = add('KeyedProperty', a, { objectId: id, property: prop });
      for (const { t, v, e } of keys) {
        const interp = e && ease(e);
        const at = { time: Number(t.toFixed(4)), ...(interp && { interp }) };
        if (prop === 'color') add('KeyframeColor', k, { ...at, colorValue: v });
        else add('Keyframe', k, { ...at, value: prop === 'rotation' ? v * RAD : v });
      }
    }
    return a;
  };

  /**
   * One step of the story. It starts from where `from` ends, and also holds every slot `from` moved, so a
   * tap that cuts `from` short lands on its final pose. `from` steps must agree on slots this step leaves alone.
   */
  const step = (name, duration, from, author) => {
    const slots = new Map();
    const start = (key, id, prop) => {
      const ends = new Set(from.map((f) => f.end.get(key)?.v ?? base(id, prop)));
      return { v: [...ends].at(-1), agree: ends.size === 1 };
    };
    const slot = (id, prop) => {
      const key = `${id}.${prop}`;
      if (!touched.has(key)) touched.set(key, { id, prop, v: base(id, prop) });
      if (!slots.has(key)) {
        const { v, agree } = from.length ? start(key, id, prop) : { v: base(id, prop), agree: true };
        slots.set(key, { id, prop, keys: [{ t: 0, v }], agree });
      }
      return slots.get(key);
    };
    const api = {
      set(id, props) {
        for (const [prop, v] of Object.entries(props)) Object.assign(slot(id, prop), { keys: [{ t: 0, v }], agree: true });
      },
      to(id, props, t0, d, e = 'out') {
        for (const [prop, v] of Object.entries(props)) {
          const { keys } = slot(id, prop);
          const last = keys.at(-1);
          if (t0 < last.t - 1e-9 || t0 + d > duration + 1e-9) throw new Error(`${name}: bad time for ${prop} of ${id}`);
          if (t0 > last.t + 1e-9) keys.push({ t: t0, v: last.v });
          keys.at(-1).e = e;
          keys.push({ t: t0 + d, v });
        }
      },
    };
    author(api);
    const end = new Map(from.flatMap((f) => [...f.end]));
    for (const f of from) for (const key of f.slots.keys()) {
      const { id, prop } = touched.get(key);
      slot(id, prop);
    }
    for (const [key, s] of slots) {
      if (!s.agree) throw new Error(`${name}: the steps before it end differently on ${s.prop} of ${s.id}`);
      end.set(key, { v: s.keys.at(-1).v });
    }
    return { name, duration, slots, end };
  };

  /** Writes the steps; the first one also resets every slot, so replaying starts clean. */
  const finish = (steps) => {
    for (const [key, { id, prop, v }] of touched)
      if (!steps[0].slots.has(key)) steps[0].slots.set(key, { id, prop, keys: [{ t: 0, v }] });
    for (const s of steps) s.animationId = writeAnimation(s.name, s.duration, s.slots);
  };

  return { objects, add, group, rect, ellipse, path, clip, text, viewModel, bind, step, finish, writeAnimation };
}
