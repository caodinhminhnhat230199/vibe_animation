import { memo, useEffect, useMemo, useRef, useState, type MouseEvent, type PointerEvent as ReactPointerEvent } from 'react';
import type { Edit } from '../app/edit';
import type { LiveEdit } from '../core/live';
import type { AnimationInfo, Command, EventInfo } from '../core/types';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { Select } from './PaintSection';
import { eventRow, keysIn, LABEL_W, rows, SAME_TIME, snapDelta, xOf } from './timeline-model';

const NO_EVENTS: EventInfo[] = [];

/** `lo`/`hi`: the delta range that keeps every dragged key within [0, duration]. */
interface Drag { pointer: number; x: number; ids: number[]; shown: number; time: number; scale: number; lo: number; hi: number; delta: number }
interface Marquee { pointer: number; base: number[]; x: number; y: number }
interface Box { x0: number; y0: number; x1: number; y1: number }

const seconds = (t: number) => `${Number(t.toFixed(3))}s`;
const move = (d: Drag): Command[] => [{ op: 'moveKeyframe', ids: d.ids, delta: d.delta }];

/** ⇧ toggles `id` in the key selection, else it becomes the selection. */
const pick = (keys: number[], id: number, shift: boolean) =>
  shift ? (keys.includes(id) ? keys.filter((k) => k !== id) : [...keys, id]) : [id];

/** A pointer position in track coordinates (x from the track's left, y from the first row's top). */
function at(e: ReactPointerEvent<HTMLElement>) {
  const r = e.currentTarget.getBoundingClientRect();
  return { x: e.clientX - r.left - LABEL_W, y: e.clientY - r.top + e.currentTarget.scrollTop };
}

/**
 * Keyframe rows (Call 10): a label and a track of ◆ and segment lines per KeyedProperty of `anim` on `nodes`.
 * Click selects, ⇧-click toggles, a segment selects its start key, a click on empty track clears and a drag there
 * marquee-selects (⇧ adds). Dragging a selected ◆ moves every selected key as one LiveEdit (one undo step), stopping
 * the group at 0 and at the duration so no keys collide there. The drag listens on window (the grabbed ◆ may
 * unmount): a lost pointer-up, blur, a second pointer, pointer-cancel, lost capture, Esc or unmount rolls it back.
 * Keys past the duration are drawn at its end, marked `past`. Memoized: playback re-renders the Timeline every frame.
 */
export const TimelineRows = memo(function TimelineRows({ anim, scale, nodes, ui, live, edit, events = NO_EVENTS, onAddEventKey }: {
  anim: AnimationInfo; scale: number; nodes: ReadonlySet<number>; ui: Store<UiState>; live: LiveEdit; edit: Edit;
  events?: EventInfo[]; onAddEventKey?: (eventId: number) => void;
}) {
  const keys = useStore(ui, (s) => s.keys);
  const drag = useRef<Drag | null>(null);
  const marquee = useRef<Marquee | null>(null);
  const handled = useRef(false); // the press (or drag) already did what its click would
  const [box, setBox] = useState<Box | null>(null);
  const list = useMemo(() => {
    const ev = eventRow(anim, events);
    const propRows = rows(anim, nodes);
    return ev ? [ev, ...propRows] : propRows;
  }, [anim, events, nodes]);
  const eventNames = useMemo(() => {
    const names = new Map(events.map((e) => [e.id, e.name || `#${e.id}`]));
    return new Map(anim.events.map((ek) => [ek.id, names.get(ek.eventId) ?? '?']));
  }, [anim.events, events]);
  const shown = (t: number) => Math.min(t, anim.duration);

  // The one place hidden keys leave the selection (a narrower node set): ⌫ deletes only what is shown.
  useEffect(() => {
    const visible = new Set(list.flatMap((r) => r.keys.map((k) => k.id)));
    const { keys: now } = ui.get();
    if (now.some((k) => !visible.has(k))) ui.set({ keys: now.filter((k) => visible.has(k)) });
  }, [list, ui]);

  // Every exit path closes the drag: pointer-up commits, anything else rolls back.
  useEffect(() => {
    const ac = new AbortController();
    const on = <K extends keyof WindowEventMap>(type: K, f: (e: WindowEventMap[K]) => void, capture = false) =>
      window.addEventListener(type, f, { capture, signal: ac.signal });
    const own = (e: PointerEvent) => drag.current?.pointer === e.pointerId;
    const end = (commit: boolean) => {
      const d = drag.current;
      drag.current = null;
      if (!d || d.delta === 0) return;
      if (!commit) live.cancel();
      else if (live.open) edit(() => live.change(() => move(d), 'commit'), live);
    };
    on('pointermove', (e) => {
      const d = drag.current;
      if (!d || !own(e)) return;
      if ((e.buttons & 1) === 0) return end(false); // the pointer-up was lost
      if (d.delta !== 0 && !live.open) return void (drag.current = null); // another edit closed it
      // The grabbed ◆ follows the pointer from where it is drawn (a key past the end too); the group stops at the edges.
      const want = snapDelta(d.shown, (e.clientX - d.x) / d.scale) - (d.time - d.shown);
      const delta = d.lo > d.hi ? 0 : Math.min(d.hi, Math.max(d.lo, want));
      if (delta === d.delta) return;
      d.delta = delta;
      handled.current = true; // the click after a drag keeps the selection
      if (delta === 0) live.cancel();
      else edit(() => live.change(() => move(d), 'preview'), live);
    });
    on('pointerup', (e) => own(e) && end(true));
    on('pointercancel', (e) => own(e) && end(false));
    on('lostpointercapture', (e) => own(e) && end(false)); // after pointer-up nothing is dragging: a no-op
    on('pointerdown', (e) => drag.current && !own(e) && end(false), true); // a second pointer
    on('keydown', (e) => {
      if (!drag.current || e.key !== 'Escape') return;
      e.stopPropagation(); // the canvas shortcuts never see it
      end(false);
    }, true);
    on('blur', () => {
      end(false);
      marquee.current = null;
      setBox(null);
    });
    return () => {
      ac.abort();
      end(false);
    };
  }, [live, edit]);

  const press = (e: ReactPointerEvent<HTMLElement>, k: { id: number; time: number }) => {
    if (e.button !== 0) return;
    e.stopPropagation(); // not a marquee
    const before = ui.get().keys;
    handled.current = !before.includes(k.id);
    if (handled.current) ui.set({ keys: pick(before, k.id, e.shiftKey) });
    e.currentTarget.setPointerCapture?.(e.pointerId);
    const ids = ui.get().keys;
    // Bounds from the keys' own times: a past key must come back inside, and no key may land beyond an edge.
    const times = list.flatMap((r) => r.keys).filter((f) => ids.includes(f.id)).map((f) => f.time);
    drag.current = {
      pointer: e.pointerId, x: e.clientX, ids, shown: shown(k.time), time: k.time, scale,
      lo: -Math.min(...times), hi: anim.duration - Math.max(...times), delta: 0,
    };
  };
  const click = (id: number) => (e: MouseEvent<HTMLElement>) => {
    e.stopPropagation(); // not an empty-track click
    if (handled.current) return void (handled.current = false);
    ui.set({ keys: pick(ui.get().keys, id, e.shiftKey) });
  };

  const marqueeStart = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    handled.current = false;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    marquee.current = { pointer: e.pointerId, base: e.shiftKey ? ui.get().keys : [], ...at(e) };
  };
  const marqueeMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    const m = marquee.current;
    if (!m || m.pointer !== e.pointerId) return;
    if ((e.buttons & 1) === 0) return marqueeEnd(e);
    const p = at(e);
    const b = { x0: m.x, y0: m.y, x1: p.x, y1: p.y };
    if (!handled.current && Math.hypot(p.x - m.x, p.y - m.y) < 3) return; // still a click
    handled.current = true;
    setBox(b);
    const hits = keysIn(list, scale, anim.duration, b).filter((id) => !m.base.includes(id));
    ui.set({ keys: [...m.base, ...hits] });
  };
  const marqueeEnd = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (marquee.current?.pointer !== e.pointerId) return;
    marquee.current = null;
    setBox(null);
  };

  return (
    <div
      aria-label="Keyframe rows" className="rows"
      onPointerDown={marqueeStart} onPointerMove={marqueeMove} onPointerUp={marqueeEnd} onPointerCancel={marqueeEnd}
      onLostPointerCapture={marqueeEnd}
      onClick={() => {
        if (handled.current) return void (handled.current = false); // a marquee ended
        ui.set({ keys: [] });
      }}
    >
      {list.map((row) => (
        <div key={row.id} className="row">
          {row.kind === 'event' ? (
            <span className="row-label row-events" onPointerDown={(e) => e.stopPropagation()} onClick={(e) => e.stopPropagation()}>
              <span>{row.label}</span>
              <Select
                label="Add event key"
                value=""
                empty="+"
                options={events.map((ev) => [String(ev.id), ev.name || `#${ev.id}`])}
                pick={(v) => v && onAddEventKey?.(Number(v))}
              />
            </span>
          ) : (
            <span className="row-label" title={row.label}>{row.label}</span>
          )}
          <div className="row-track">
            {row.kind !== 'event' && row.keys.slice(0, -1).map((k, i) => {
              const left = xOf(shown(k.time), scale);
              return (
                <div
                  key={k.id} aria-label={`Segment ${row.label} ${seconds(k.time)}`} className="segment"
                  style={{ left, width: xOf(shown(row.keys[i + 1].time), scale) - left }}
                  onPointerDown={(e) => e.stopPropagation()} onClick={click(k.id)}
                />
              );
            })}
            {row.keys.map((k) => {
              const label = row.kind === 'event'
                ? `Event key ${eventNames.get(k.id) ?? '?'} ${seconds(k.time)}`
                : `Keyframe ${row.label} ${seconds(k.time)}`;
              const cls = [
                'key',
                row.kind === 'event' ? 'event' : '',
                keys.includes(k.id) ? 'selected' : '',
                k.time > anim.duration + SAME_TIME ? 'past' : '',
              ].filter(Boolean).join(' ');
              return (
                <div
                  key={k.id} role="button" aria-label={label}
                  aria-pressed={keys.includes(k.id)}
                  className={cls}
                  style={{ left: xOf(shown(k.time), scale) }}
                  tabIndex={-1} onPointerDown={(e) => press(e, k)} onClick={click(k.id)}
                />
              );
            })}
          </div>
        </div>
      ))}
      {box && (
        <div className="marquee" style={{
          left: LABEL_W + Math.min(box.x0, box.x1), top: Math.min(box.y0, box.y1),
          width: Math.abs(box.x1 - box.x0), height: Math.abs(box.y1 - box.y0),
        }} />
      )}
    </div>
  );
});
