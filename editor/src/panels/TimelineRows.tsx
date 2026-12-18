import { memo, useEffect, useMemo, useRef, useState, type MouseEvent, type PointerEvent as ReactPointerEvent } from 'react';
import type { Edit } from '../app/edit';
import type { LiveEdit } from '../core/live';
import type { AnimationInfo, Command, EventInfo } from '../core/types';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { Select } from './PaintSection';
import { eventRow, groupedRows, keysIn, LABEL_W, rows, SAME_TIME, snapDelta, xOf, type RowKey } from './timeline-model';

const NO_EVENTS: EventInfo[] = [];

type Drag =
  | {
      kind: 'move';
      pointer: number;
      x: number;
      ids: number[];
      shown: number;
      time: number;
      scale: number;
      lo: number;
      hi: number;
      delta: number;
    }
  | {
      kind: 'stretch';
      pointer: number;
      x: number;
      ids: number[];
      shown: number;
      time: number;
      scale: number;
      anchor: number;
      factor: number;
    };

interface Marquee { pointer: number; base: number[]; x: number; y: number }
interface Box { x0: number; y0: number; x1: number; y1: number }

const seconds = (t: number) => `${Number(t.toFixed(3))}s`;
const dragCommand = (d: Drag): Command[] =>
  d.kind === 'move'
    ? [{ op: 'moveKeyframe', ids: d.ids, delta: d.delta }]
    : [{ op: 'scaleKeyframes', ids: d.ids, anchor: d.anchor, factor: d.factor }];

/** ⇧ toggles `ids` in the key selection, else `ids` become the selection. */
const pickGroup = (keys: number[], ids: number[], shift: boolean) => {
  if (!shift) return ids;
  const allPresent = ids.every((id) => keys.includes(id));
  if (allPresent) return keys.filter((k) => !ids.includes(k));
  const next = [...keys];
  for (const id of ids) if (!next.includes(id)) next.push(id);
  return next;
};

/** A pointer position in track coordinates (x from the track's left, y from the first row's top). */
function at(e: ReactPointerEvent<HTMLElement>) {
  const r = e.currentTarget.getBoundingClientRect();
  return { x: e.clientX - r.left - LABEL_W, y: e.clientY - r.top + e.currentTarget.scrollTop };
}

/**
 * Keyframe rows (Dope Sheet + Property rows): supports single/group summary diamonds,
 * Alt-drag time stretch, marquee box selection, and LiveEdit atomic drag/undo.
 */
export const TimelineRows = memo(function TimelineRows({
  anim, scale, nodes, ui, live, edit, events = NO_EVENTS, onAddEventKey, nodeNames,
}: {
  anim: AnimationInfo; scale: number; nodes: ReadonlySet<number>; ui: Store<UiState>; live: LiveEdit; edit: Edit;
  events?: EventInfo[]; onAddEventKey?: (eventId: number) => void; nodeNames?: ReadonlyMap<number, string>;
}) {
  const keys = useStore(ui, (s) => s.keys);
  const dopeSheet = useStore(ui, (s) => Boolean(s.dopeSheet));
  const [collapsedNodes, setCollapsedNodes] = useState<Set<number>>(() => new Set());
  const drag = useRef<Drag | null>(null);
  const marquee = useRef<Marquee | null>(null);
  const handled = useRef(false); // the press (or drag) already did what its click would
  const [box, setBox] = useState<Box | null>(null);
  const list = useMemo(() => {
    const ev = eventRow(anim, events);
    const propRows = dopeSheet ? groupedRows(anim, nodes, collapsedNodes, nodeNames) : rows(anim, nodes);
    return ev ? [ev, ...propRows] : propRows;
  }, [anim, events, nodes, dopeSheet, collapsedNodes, nodeNames]);
  const eventNames = useMemo(() => {
    const names = new Map(events.map((e) => [e.id, e.name || `#${e.id}`]));
    return new Map(anim.events.map((ek) => [ek.id, names.get(ek.eventId) ?? '?']));
  }, [anim.events, events]);
  const shown = (t: number) => Math.min(t, anim.duration);

  // The one place hidden keys leave the selection (a narrower node set): ⌫ deletes only what is shown.
  useEffect(() => {
    const visible = new Set(list.flatMap((r) => r.keys.flatMap((k) => k.ids ?? [k.id])));
    const { keys: now } = ui.get();
    if (now.some((k) => !visible.has(k))) ui.set({ keys: now.filter((k) => visible.has(k)) });
  }, [list, ui]);

  // Every exit path closes the drag: pointer-up commits, anything else rolls back.
  useEffect(() => {
    const ac = new AbortController();
    const on = <K extends keyof WindowEventMap>(type: K, f: (e: WindowEventMap[K]) => void, capture = false) =>
      window.addEventListener(type, f, { capture, signal: ac.signal });
    const own = (e: PointerEvent) => drag.current?.pointer === e.pointerId;
    const isZero = (d: Drag) => (d.kind === 'move' ? d.delta === 0 : Math.abs(d.factor - 1) < 1e-6);
    const end = (commit: boolean) => {
      const d = drag.current;
      drag.current = null;
      if (!d || isZero(d)) return;
      if (!commit) live.cancel();
      else if (live.open) edit(() => live.change(() => dragCommand(d), 'commit'), live);
    };
    on('pointermove', (e) => {
      const d = drag.current;
      if (!d || !own(e)) return;
      if ((e.buttons & 1) === 0) return end(false);
      if (!isZero(d) && !live.open) return void (drag.current = null);
      if (d.kind === 'move') {
        const want = snapDelta(d.shown, (e.clientX - d.x) / d.scale) - (d.time - d.shown);
        const delta = d.lo > d.hi ? 0 : Math.min(d.hi, Math.max(d.lo, want));
        if (delta === d.delta) return;
        d.delta = delta;
        handled.current = true;
        if (delta === 0) live.cancel();
        else edit(() => live.change(() => dragCommand(d), 'preview'), live);
      } else {
        const span = d.time - d.anchor;
        if (Math.abs(span) <= SAME_TIME) return;
        const delta = snapDelta(d.shown, (e.clientX - d.x) / d.scale);
        const targetTime = Math.min(anim.duration, Math.max(0, d.time + delta));
        const factor = Math.max(0.01, (targetTime - d.anchor) / span);
        if (Math.abs(factor - d.factor) < 1e-6) return;
        d.factor = factor;
        handled.current = true;
        if (Math.abs(factor - 1) < 1e-6) live.cancel();
        else edit(() => live.change(() => dragCommand(d), 'preview'), live);
      }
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
    on('blur', () => {
      end(false);
      marquee.current = null;
      setBox(null);
    });
    return () => {
      ac.abort();
      end(false);
    };
  }, [live, edit, anim.duration]);

  const press = (e: ReactPointerEvent<HTMLElement>, k: RowKey) => {
    if (e.button !== 0) return;
    e.stopPropagation(); // not a marquee
    const keyIds = k.ids ?? [k.id];
    const before = ui.get().keys;
    handled.current = keyIds.some((id) => !before.includes(id));
    if (handled.current) ui.set({ keys: pickGroup(before, keyIds, e.shiftKey) });
    e.currentTarget.setPointerCapture?.(e.pointerId);
    const ids = ui.get().keys;
    const times = list
      .filter((r) => r.kind !== 'group')
      .flatMap((r) => r.keys)
      .filter((f) => ids.includes(f.id))
      .map((f) => f.time);
    const minT = Math.min(...times);
    const maxT = Math.max(...times);
    if (e.altKey && maxT - minT > SAME_TIME) {
      const anchor = Math.abs(k.time - minT) >= Math.abs(maxT - k.time) ? minT : maxT;
      if (Math.abs(k.time - anchor) > SAME_TIME) {
        drag.current = {
          kind: 'stretch',
          pointer: e.pointerId,
          x: e.clientX,
          ids,
          shown: shown(k.time),
          time: k.time,
          scale,
          anchor,
          factor: 1,
        };
        return;
      }
    }
    drag.current = {
      kind: 'move',
      pointer: e.pointerId,
      x: e.clientX,
      ids,
      shown: shown(k.time),
      time: k.time,
      scale,
      lo: -minT,
      hi: anim.duration - maxT,
      delta: 0,
    };
  };
  const click = (keyIds: number[]) => (e: MouseEvent<HTMLElement>) => {
    e.stopPropagation();
    if (handled.current) return void (handled.current = false);
    ui.set({ keys: pickGroup(ui.get().keys, keyIds, e.shiftKey) });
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
    if (!handled.current && Math.hypot(p.x - m.x, p.y - m.y) < 3) return;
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

  const toggleGroup = (nodeId: number) => {
    setCollapsedNodes((prev) => {
      const next = new Set(prev);
      if (next.has(nodeId)) next.delete(nodeId);
      else next.add(nodeId);
      return next;
    });
  };

  return (
    <div
      aria-label="Keyframe rows" className="rows"
      onPointerDown={marqueeStart} onPointerMove={marqueeMove} onPointerUp={marqueeEnd} onPointerCancel={marqueeEnd}
      onLostPointerCapture={marqueeEnd}
      onClick={() => {
        if (handled.current) return void (handled.current = false);
        ui.set({ keys: [] });
      }}
    >
      {list.map((row) => (
        <div key={row.id} className={row.kind === 'group' ? 'row row-group' : 'row'}>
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
          ) : row.kind === 'group' && row.nodeId !== null && row.nodeId !== undefined ? (
            <span className="row-label row-group-label" title={row.label} onPointerDown={(e) => e.stopPropagation()}>
              <button
                type="button"
                aria-label={`${row.collapsed ? 'Expand' : 'Collapse'} ${row.label}`}
                aria-expanded={!row.collapsed}
                onClick={(e) => {
                  e.stopPropagation();
                  toggleGroup(row.nodeId!);
                }}
              >
                {row.collapsed ? '▸' : '▾'}
              </button>
              <span>{row.label}</span>
            </span>
          ) : (
            <span className="row-label" title={row.label}>{row.label}</span>
          )}
          <div className="row-track">
            {row.kind !== 'event' && row.kind !== 'group' && row.keys.slice(0, -1).map((k, i) => {
              const left = xOf(shown(k.time), scale);
              return (
                <div
                  key={k.id} aria-label={`Segment ${row.label} ${seconds(k.time)}`} className="segment"
                  style={{ left, width: xOf(shown(row.keys[i + 1].time), scale) - left }}
                  onPointerDown={(e) => e.stopPropagation()} onClick={click([k.id])}
                />
              );
            })}
            {row.keys.map((k) => {
              const keyIds = k.ids ?? [k.id];
              const isSelected = keyIds.every((id) => keys.includes(id));
              const isPartial = !isSelected && keyIds.some((id) => keys.includes(id));
              const label = row.kind === 'event'
                ? `Event key ${eventNames.get(k.id) ?? '?'} ${seconds(k.time)}`
                : row.kind === 'group'
                  ? `Summary ${row.label} ${seconds(k.time)}`
                  : `Keyframe ${row.label} ${seconds(k.time)}`;
              const cls = [
                'key',
                row.kind === 'event' ? 'event' : '',
                row.kind === 'group' ? 'summary' : '',
                isSelected ? 'selected' : '',
                isPartial ? 'partial' : '',
                k.time > anim.duration + SAME_TIME ? 'past' : '',
              ].filter(Boolean).join(' ');
              return (
                <div
                  key={`${row.id}-${k.id}`} role="button" aria-label={label}
                  aria-pressed={isSelected}
                  className={cls}
                  style={{ left: xOf(shown(k.time), scale) }}
                  tabIndex={-1} onPointerDown={(e) => press(e, k)} onClick={click(keyIds)}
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
