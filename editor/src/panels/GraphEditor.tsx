import { useEffect, useRef, type PointerEvent as ReactPointerEvent } from 'react';
import type { Edit } from '../app/edit';
import type { LiveEdit, Phase } from '../core/live';
import type { AnimationInfo, Interpolation } from '../core/types';
import { curvePath, dragHandle, PRESETS, segmentStarts, type Cubic } from './graph';
import { NumberField } from './NumberField';
import { liveChange, Select } from './PaintSection';

/** The curve square and its margin, px (Call 11). */
const SIZE = 160;
const M = 8;

type Send = (i: Interpolation, phase?: Phase) => void;
type Elastic = Extract<Interpolation, { type: 'elastic' }>;

const TYPES: [Interpolation['type'], string][] = [['linear', 'Linear'], ['hold', 'Hold'], ['cubic', 'Cubic'], ['elastic', 'Elastic'], ['spring', 'Spring']];
const EASINGS: [NonNullable<Elastic['easing']>, string][] = [['easeIn', 'Ease in'], ['easeOut', 'Ease out'], ['easeInOut', 'Ease in-out']];
/** What the type select applies: cubic starts as ease-in-out, elastic and spring as the runtime defaults. */
const DEFAULTS: Record<Interpolation['type'], Interpolation> = {
  linear: { type: 'linear' }, hold: { type: 'hold' }, cubic: { type: 'cubic', x1: 0.42, y1: 0, x2: 0.58, y2: 1 },
  elastic: { type: 'elastic' }, spring: { type: 'spring' },
};

/** `last`: the last preview, null while nothing differs from `start`. `send` keeps the segment ids of the press. */
interface Drag { pointer: number; which: 1 | 2; start: Cubic; last: Cubic | null; left: number; top: number; send: Send }

const same = (a: Cubic, b: Cubic) => a.x1 === b.x1 && a.y1 === b.y1 && a.x2 === b.x2 && a.y2 === b.y2;

/**
 * The cubic curve, y up, with two handles. A handle drag is one LiveEdit (one undo step): moves preview, pointer-up
 * commits. It listens on window, so it survives re-renders; Esc, a lost pointer-up, pointer-cancel, lost capture,
 * window blur, a second pointer and unmount roll it back.
 */
function Curve({ c, live, send }: { c: Cubic; live: LiveEdit; send: Send }) {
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
      else if (live.open) d.send(d.last, 'commit');
    };
    on('pointermove', (e) => {
      const d = drag.current;
      if (!d || !own(e)) return;
      if ((e.buttons & 1) === 0) return end(false); // the pointer-up was lost
      if (d.last && !live.open) return void (drag.current = null); // another edit closed it
      const next = dragHandle(d.start, d.which, [(e.clientX - d.left - M) / SIZE, 1 - (e.clientY - d.top - M) / SIZE]);
      if (d.last && same(next, d.last)) return;
      if (same(next, d.start)) {
        d.last = null;
        return live.cancel(); // back at the start: no empty undo step
      }
      d.last = next;
      d.send(next, 'preview');
    });
    on('pointerup', (e) => own(e) && end(true));
    on('pointercancel', (e) => own(e) && end(false));
    on('lostpointercapture', (e) => own(e) && end(false)); // after pointer-up nothing is dragging: a no-op
    on('pointerdown', (e) => drag.current && !own(e) && end(false), true); // a second pointer
    on('keydown', (e) => {
      if (!drag.current || e.key !== 'Escape') return;
      e.stopPropagation(); // neither the timeline nor the canvas shortcuts see it
      end(false);
    }, true);
    on('blur', () => end(false));
    return () => {
      ac.abort();
      end(false);
    };
  }, [live]);

  const press = (which: 1 | 2) => (e: ReactPointerEvent<SVGCircleElement>) => {
    if (e.button !== 0 || drag.current) return;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    const r = e.currentTarget.ownerSVGElement?.getBoundingClientRect();
    drag.current = { pointer: e.pointerId, which, start: c, last: null, left: r?.left ?? 0, top: r?.top ?? 0, send };
  };
  const at = (x: number, y: number) => ({ cx: x * SIZE, cy: (1 - y) * SIZE });
  const h1 = at(c.x1, c.y1);
  const h2 = at(c.x2, c.y2);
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

/**
 * The graph editor (Call 11): the interpolation of the first selected segment start, shown when any selected key
 * starts a segment. Every edit sends `setInterpolation` to all selected segment starts, through `edit` and the
 * timeline's one LiveEdit, so a handle drag or a field scrub is one undo step.
 */
export function GraphEditor({ anim, keys, live, edit }: { anim: AnimationInfo; keys: number[]; live: LiveEdit; edit: Edit }) {
  const starts = segmentStarts(anim, keys);
  if (starts.length === 0) return null;
  const ids = starts.map((k) => k.id);
  const shown = starts[0].interpolation;
  const change = liveChange(edit, live);
  const send: Send = (interpolation, phase = 'commit') => change(() => [{ op: 'setInterpolation', ids, interpolation }], phase);
  const cancel = () => live.cancel();
  const field = (label: string, value: number, step: number, next: (v: number) => Interpolation) => (
    <NumberField label={label} value={value} step={step} onCancel={cancel} onChange={(v, phase) => send(next(v), phase)} />
  );

  return (
    <div role="group" aria-label="Graph editor" className="graph">
      <Select label="Interpolation" value={shown.type} options={TYPES} pick={(t) => send(DEFAULTS[t as Interpolation['type']])} />
      {shown.type === 'cubic' && <Curve c={shown} live={live} send={send} />}
      <div className="presets">
        {PRESETS.map((p) => <button key={p.label} type="button" onClick={() => send(p.interpolation)}>{p.label}</button>)}
      </div>
      {shown.type === 'elastic' && (() => {
        // Every change re-sends the full parameter set (defaults filled).
        const e = { type: 'elastic', amplitude: shown.amplitude ?? 1, period: shown.period ?? 0.3, easing: shown.easing ?? 'easeOut' } as const;
        return <>
          {field('Amplitude', e.amplitude, 0.01, (amplitude) => ({ ...e, amplitude }))}
          {field('Period', e.period, 0.01, (period) => ({ ...e, period }))}
          <label className="field">
            <span>Easing</span>
            <Select label="Easing" value={e.easing} options={EASINGS} pick={(v) => send({ ...e, easing: v as Elastic['easing'] })} />
          </label>
        </>;
      })()}
      {shown.type === 'spring' && (() => {
        const s = { type: 'spring', mass: shown.mass ?? 1, stiffness: shown.stiffness ?? 100, damping: shown.damping ?? 10 } as const;
        return <>
          {field('Mass', s.mass, 0.01, (mass) => ({ ...s, mass }))}
          {field('Stiffness', s.stiffness, 1, (stiffness) => ({ ...s, stiffness }))}
          {field('Damping', s.damping, 0.1, (damping) => ({ ...s, damping }))}
        </>;
      })()}
    </div>
  );
}
