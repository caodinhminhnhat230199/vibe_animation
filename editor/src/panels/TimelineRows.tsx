import { useCallback, useEffect, useRef, useState, type MouseEvent, type PointerEvent } from 'react';
import type { Edit } from '../app/edit';
import type { LiveEdit } from '../core/live';
import type { AnimationInfo, Command } from '../core/types';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { keysIn, LABEL_W, rows, snapDelta, xOf } from './timeline-model';

interface Drag { pointer: number; x: number; ids: number[]; shown: number; time: number; delta: number }
interface Marquee { pointer: number; base: number[]; x: number; y: number }
interface Box { x0: number; y0: number; x1: number; y1: number }

const seconds = (t: number) => `${Number(t.toFixed(3))}s`;
const move = (d: Drag): Command[] => [{ op: 'moveKeyframe', ids: d.ids, delta: d.delta }];

/** ⇧ toggles `id` in the key selection, else it becomes the selection. */
const pick = (keys: number[], id: number, shift: boolean) =>
  shift ? (keys.includes(id) ? keys.filter((k) => k !== id) : [...keys, id]) : [id];

/** A pointer position in track coordinates (x from the track's left, y from the first row's top). */
function at(e: PointerEvent<HTMLElement>) {
  const r = e.currentTarget.getBoundingClientRect();
  return { x: e.clientX - r.left - LABEL_W, y: e.clientY - r.top + e.currentTarget.scrollTop };
}

/**
 * Keyframe rows (Call 10): a label and a track of ◆ and segment lines per KeyedProperty of `anim` on `nodes`.
 * Click selects, ⇧-click toggles, a segment selects its start key, a click on empty track clears and a drag there
 * marquee-selects (⇧ adds). Dragging a selected ◆ moves every selected key as one LiveEdit (one undo step); a lost
 * pointer-up, blur, a second pointer, pointer-cancel, Esc (Timeline) or unmount rolls it back. Keys past the duration
 * are drawn at its end, marked `past`.
 */
export function TimelineRows({ anim, scale, nodes, ui, live, edit }: {
  anim: AnimationInfo; scale: number; nodes: ReadonlySet<number>; ui: Store<UiState>; live: LiveEdit; edit: Edit;
}) {
  const keys = useStore(ui, (s) => s.keys);
  const drag = useRef<Drag | null>(null);
  const marquee = useRef<Marquee | null>(null);
  const handled = useRef(false); // the press (or drag) already did what its click would
  const [box, setBox] = useState<Box | null>(null);
  const list = rows(anim, nodes);
  const shown = (t: number) => Math.min(t, anim.duration);

  // Every exit path closes the drag: pointer-up commits, anything else rolls back.
  const end = useCallback((commit: boolean) => {
    const d = drag.current;
    drag.current = null;
    if (!d || d.delta === 0) return;
    if (!commit) live.cancel();
    else if (live.open) edit(() => live.change(() => move(d), 'commit'), live);
  }, [live, edit]);
  useEffect(() => {
    const ac = new AbortController();
    window.addEventListener('blur', () => {
      end(false);
      marquee.current = null;
      setBox(null);
    }, { signal: ac.signal });
    window.addEventListener('pointerdown', (e) => {
      if (drag.current && e.pointerId !== drag.current.pointer) end(false); // a second pointer
    }, { capture: true, signal: ac.signal });
    return () => {
      ac.abort();
      end(false);
    };
  }, [end]);

  const press = (e: PointerEvent<HTMLElement>, k: { id: number; time: number }) => {
    if (e.button !== 0) return;
    e.stopPropagation(); // not a marquee
    const before = ui.get().keys;
    handled.current = !before.includes(k.id);
    if (handled.current) ui.set({ keys: pick(before, k.id, e.shiftKey) });
    e.currentTarget.setPointerCapture?.(e.pointerId);
    drag.current = { pointer: e.pointerId, x: e.clientX, ids: ui.get().keys, shown: shown(k.time), time: k.time, delta: 0 };
  };
  const dragMove = (e: PointerEvent<HTMLElement>) => {
    const d = drag.current;
    if (!d || d.pointer !== e.pointerId) return;
    if ((e.buttons & 1) === 0) return end(false); // the pointer-up was lost
    if (d.delta !== 0 && !live.open) return void (drag.current = null); // Esc or another edit closed it
    // A key past the end moves from where it is drawn.
    const delta = snapDelta(d.shown, (e.clientX - d.x) / scale) - (d.time - d.shown);
    if (delta === d.delta) return;
    d.delta = delta;
    handled.current = true; // the click after a drag keeps the selection
    if (delta === 0) live.cancel();
    else edit(() => live.change(() => move(d), 'preview'), live);
  };
  const dragEnd = (commit: boolean) => (e: PointerEvent<HTMLElement>) => {
    if (drag.current?.pointer === e.pointerId) end(commit);
  };
  const click = (id: number) => (e: MouseEvent<HTMLElement>) => {
    e.stopPropagation(); // not an empty-track click
    if (handled.current) return void (handled.current = false);
    ui.set({ keys: pick(ui.get().keys, id, e.shiftKey) });
  };

  const marqueeStart = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    handled.current = false;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    marquee.current = { pointer: e.pointerId, base: e.shiftKey ? ui.get().keys : [], ...at(e) };
  };
  const marqueeMove = (e: PointerEvent<HTMLDivElement>) => {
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
  const marqueeEnd = (e: PointerEvent<HTMLDivElement>) => {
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
          <span className="row-label" title={row.label}>{row.label}</span>
          <div className="row-track">
            {row.keys.slice(0, -1).map((k, i) => {
              const left = xOf(shown(k.time), scale);
              return (
                <div
                  key={k.id} aria-label={`Segment ${row.label} ${seconds(k.time)}`} className="segment"
                  style={{ left, width: xOf(shown(row.keys[i + 1].time), scale) - left }}
                  onPointerDown={(e) => e.stopPropagation()} onClick={click(k.id)}
                />
              );
            })}
            {row.keys.map((k) => (
              <div
                key={k.id} role="button" aria-label={`Keyframe ${row.label} ${seconds(k.time)}`}
                aria-pressed={keys.includes(k.id)}
                className={`key${keys.includes(k.id) ? ' selected' : ''}${k.time > anim.duration + 1e-4 ? ' past' : ''}`}
                style={{ left: xOf(shown(k.time), scale) }}
                onPointerDown={(e) => press(e, k)} onPointerMove={dragMove}
                onPointerUp={dragEnd(true)} onPointerCancel={dragEnd(false)} onLostPointerCapture={dragEnd(false)}
                onClick={click(k.id)}
              />
            ))}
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
}
