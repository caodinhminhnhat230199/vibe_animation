import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import type { Edit } from '../app/edit';
import type { LiveEdit, Phase } from '../core/live';
import type { AnimationInfo, Command, Interpolation, KeyedInfo } from '../core/types';
import {
  common,
  curvePath,
  dragHandle,
  param,
  perSegment,
  PRESETS,
  PRO_PRESETS,
  projectSpeedCurve,
  projectValueCurve,
  segmentStarts,
  type Cubic,
  type CurvePoint,
  type Param,
} from './graph';
import { NumberField } from './NumberField';
import { liveChange, Select } from './PaintSection';

/** The curve square and its margin, px (Call 11). */
const SIZE = 160;
const M = 8;
const GLOBAL_W = 280;
const GLOBAL_H = 120;
const COLORS = ['#0d99ff', '#ff6b6b', '#51cf66', '#fcc419'];

export type GraphMode = 'curve' | 'value' | 'speed';

/** Sends handle `which` of `next` to every segment (each keeps its other handle). */
type Move = (next: Cubic, which: 1 | 2, phase: Phase) => void;
type Elastic = Extract<Interpolation, { type: 'elastic' }>;

export const TYPES: [Interpolation['type'], string][] = [['linear', 'Linear'], ['hold', 'Hold'], ['cubic', 'Cubic'], ['elastic', 'Elastic'], ['spring', 'Spring']];
export const EASINGS: [NonNullable<Elastic['easing']>, string][] = [['easeIn', 'Ease in'], ['easeOut', 'Ease out'], ['easeInOut', 'Ease in-out']];
/** What the type select applies: cubic starts as ease-in-out, elastic and spring as the runtime defaults. */
export const DEFAULTS: Record<Interpolation['type'], Interpolation> = {
  linear: { type: 'linear' }, hold: { type: 'hold' }, cubic: { type: 'cubic', x1: 0.42, y1: 0, x2: 0.58, y2: 1 },
  elastic: { type: 'elastic' }, spring: { type: 'spring' },
};

interface Drag { pointer: number; which: 1 | 2; start: Cubic; last: Cubic | null; x0: number; y0: number; move: Move }

const same = (a: Cubic, b: Cubic) => a.x1 === b.x1 && a.y1 === b.y1 && a.x2 === b.x2 && a.y2 === b.y2;

/**
 * The cubic curve, y up, with two handles. A handle drag is one LiveEdit (one undo step): moves preview, pointer-up
 * commits. Preserved for `SmInspector` and standalone segment editing.
 */
export function Curve({ c, live, move }: { c: Cubic; live: LiveEdit; move: Move }) {
  const drag = useRef<Drag | null>(null);

  useEffect(() => {
    const ac = new AbortController();
    const on = <K extends keyof WindowEventMap>(type: K, f: (e: WindowEventMap[K]) => void, capture = false) =>
      window.addEventListener(type, f, { capture, signal: ac.signal });
    const own = (e: PointerEvent) => drag.current?.pointer === e.pointerId;
    const end = (commit: boolean) => {
      const d = drag.current;
      drag.current = null;
      if (!d?.last) return;
      if (!commit) live.cancel();
      else if (live.open) d.move(d.last, d.which, 'commit');
    };
    on('pointermove', (e) => {
      const d = drag.current;
      if (!d || !own(e)) return;
      if ((e.buttons & 1) === 0) return end(false);
      if (d.last && !live.open) return void (drag.current = null);
      const next = dragHandle(d.start, d.which, [(e.clientX - d.x0) / SIZE, 1 - (e.clientY - d.y0) / SIZE]);
      if (d.last && same(next, d.last)) return;
      if (same(next, d.start)) {
        d.last = null;
        return live.cancel();
      }
      d.last = next;
      d.move(next, d.which, 'preview');
    });
    on('pointerup', (e) => own(e) && end(true));
    on('pointercancel', (e) => own(e) && end(false));
    on('lostpointercapture', (e) => own(e) && end(false));
    on('pointerdown', (e) => drag.current && !own(e) && end(false), true);
    on('keydown', (e) => {
      if (!drag.current || e.key !== 'Escape') return;
      e.stopPropagation();
      end(false);
    }, true);
    on('blur', () => end(false));
    return () => {
      ac.abort();
      end(false);
    };
  }, [live]);

  const at = (x: number, y: number) => ({ cx: x * SIZE, cy: (1 - y) * SIZE });
  const h1 = at(c.x1, c.y1);
  const h2 = at(c.x2, c.y2);
  const press = (which: 1 | 2) => (e: ReactPointerEvent<SVGCircleElement>) => {
    if (e.button !== 0 || drag.current) return;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    const h = which === 1 ? h1 : h2;
    drag.current = { pointer: e.pointerId, which, start: c, last: null, x0: e.clientX - h.cx, y0: e.clientY - h.cy, move };
  };
  return (
    <svg aria-label="Curve" className="curve" width={SIZE + 2 * M} height={SIZE + 2 * M}>
      <g transform={`translate(${M} ${M})`}>
        <rect className="frame" width={SIZE} height={SIZE} />
        <line className="arm" x1={0} y1={SIZE} x2={h1.cx} y2={h1.cy} />
        <line className="arm" x1={SIZE} y1={0} x2={h2.cx} y2={h2.cy} />
        <path d={curvePath(c, SIZE)} />
        <circle aria-label="Handle 1" r={5} {...h1} onPointerDown={press(1)} />
        <circle aria-label="Handle 2" r={5} {...h2} onPointerDown={press(2)} />
      </g>
    </svg>
  );
}

function GlobalCurvesCanvas({
  anim, keys, mode,
}: {
  anim: AnimationInfo;
  keys: number[];
  mode: 'value' | 'speed';
}) {
  const { series, minV, maxV } = useMemo(() => {
    const matching: KeyedInfo[] = anim.properties.filter(
      (p) =>
        p.keyframes.some((k) => typeof k.value === 'number') &&
        (keys.length === 0 || p.keyframes.some((k) => keys.includes(k.id))),
    );
    const curves: { prop: KeyedInfo; pts: CurvePoint[]; color: string }[] = [];
    let lo = Infinity;
    let hi = -Infinity;
    matching.slice(0, 4).forEach((prop, idx) => {
      const pts = mode === 'value'
        ? projectValueCurve(prop, anim.duration, 48)
        : projectSpeedCurve(prop, anim.duration, 48);
      if (pts.length > 0) {
        for (const pt of pts) {
          lo = Math.min(lo, pt.value);
          hi = Math.max(hi, pt.value);
        }
        curves.push({ prop, pts, color: COLORS[idx % COLORS.length] });
      }
    });
    if (!Number.isFinite(lo) || !Number.isFinite(hi)) {
      lo = 0;
      hi = 1;
    } else if (Math.abs(hi - lo) < 1e-4) {
      lo -= 1;
      hi += 1;
    }
    return { series: curves, minV: lo, maxV: hi };
  }, [anim.duration, anim.properties, keys, mode]);

  const toX = (t: number) => (anim.duration > 0 ? (t / anim.duration) * GLOBAL_W : 0);
  const toY = (v: number) => GLOBAL_H - ((v - minV) / (maxV - minV)) * (GLOBAL_H - 12) - 6;

  return (
    <svg aria-label={mode === 'value' ? 'Value graph' : 'Speed graph'} className="graph-global" width={GLOBAL_W} height={GLOBAL_H}>
      <rect className="frame" width={GLOBAL_W} height={GLOBAL_H} />
      {series.map(({ prop, pts, color }) => {
        const d = pts.map((p, i) => `${i === 0 ? 'M' : 'L'}${toX(p.time).toFixed(1)} ${toY(p.value).toFixed(1)}`).join(' ');
        return (
          <g key={prop.id}>
            <path d={d} fill="none" stroke={color} strokeWidth={1.75} />
            {mode === 'value' && prop.keyframes.map((k) => (
              typeof k.value === 'number' ? (
                <circle
                  key={k.id}
                  cx={toX(k.time)}
                  cy={toY(k.value)}
                  r={keys.includes(k.id) ? 3.5 : 2.5}
                  fill={keys.includes(k.id) ? '#ffffff' : color}
                  stroke={color}
                  strokeWidth={1.5}
                />
              ) : null
            ))}
          </g>
        );
      })}
    </svg>
  );
}

/**
 * The graph editor (Call 11 + T-24 Global Value/Speed Graph & Pro Presets).
 */
export function GraphEditor({ anim, keys, live, edit }: { anim: AnimationInfo; keys: number[]; live: LiveEdit; edit: Edit }) {
  const [expanded, setExpanded] = useState(false);
  const [mode, setMode] = useState<GraphMode>('curve');
  const starts = segmentStarts(anim, keys);
  const held = useRef(starts);
  if (!live.open) held.current = starts;
  if (starts.length === 0) return null;
  const type = common(starts, (i) => i.type);
  const shown = starts[0].interpolation;
  const change = liveChange(edit, live);
  const each = (f: (i: Interpolation) => Interpolation, phase: Phase = 'commit') => change((): Command[] => perSegment(held.current, f), phase);
  const set = (interpolation: Interpolation) => each(() => interpolation);
  const move: Move = (next, which, phase) =>
    each((i) => ({ ...i, ...(which === 1 ? { x1: next.x1, y1: next.y1 } : { x2: next.x2, y2: next.y2 }) }), phase);
  const cancel = () => live.cancel();
  const field = (label: string, key: Param, step: number, min: number) => (
    <NumberField
      label={label} value={common(starts, (i) => param(i, key))} step={step} min={min} onCancel={cancel}
      onChange={(v, phase, rel) => each((i) => ({ ...i, [key]: rel ? Math.max(min, param(i, key) + rel.delta) : v }), phase)}
    />
  );

  return (
    <div role="group" aria-label="Graph editor" className={expanded ? 'graph expanded' : 'graph'}>
      <div className="graph-toolbar">
        {(['curve', 'value', 'speed'] as const).map((m) => (
          <button
            key={m}
            type="button"
            aria-label={`Graph mode ${m}`}
            aria-pressed={mode === m}
            onClick={() => setMode(m)}
          >
            {m[0].toUpperCase() + m.slice(1)}
          </button>
        ))}
        <button
          type="button"
          aria-label={expanded ? 'Collapse graph' : 'Expand graph'}
          aria-pressed={expanded}
          onClick={() => setExpanded((v) => !v)}
        >
          {expanded ? 'Collapse' : 'Expand'}
        </button>
      </div>
      <Select
        label="Interpolation" value={type ?? ''} options={TYPES} empty="Mixed"
        pick={(t) => set(DEFAULTS[t as Interpolation['type']])}
      />
      <div className="presets">
        {[...PRESETS, ...PRO_PRESETS].map((p) => (
          <button key={p.label} type="button" onClick={() => set(p.interpolation)}>{p.label}</button>
        ))}
      </div>
      {mode === 'curve' && type === 'cubic' && shown.type === 'cubic' && <Curve c={shown} live={live} move={move} />}
      {(mode === 'value' || mode === 'speed') && (
        <GlobalCurvesCanvas anim={anim} keys={keys} mode={mode} />
      )}
      {type === 'elastic' && <>
        {field('Amplitude', 'amplitude', 0.01, 1)}
        {field('Period', 'period', 0.01, 0.01)}
        <label className="field">
          <span>Easing</span>
          <Select
            label="Easing" value={common(starts, (i) => (i.type === 'elastic' && i.easing) || 'easeOut') ?? ''} options={EASINGS}
            empty="Mixed" pick={(v) => each((i) => ({ ...i, easing: v as Elastic['easing'] }))}
          />
        </label>
      </>}
      {type === 'spring' && <>
        {field('Mass', 'mass', 0.01, 0.01)}
        {field('Stiffness', 'stiffness', 1, 0.01)}
        {field('Damping', 'damping', 0.1, 0)}
      </>}
    </div>
  );
}
