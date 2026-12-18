import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { FPS, pause, snap, stepFrame, togglePlay } from '../app/animate';
import { editable } from '../app/dom';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { LiveEdit, type Phase } from '../core/live';
import type { AnimationInfo, Command, EventInfo, JsonValue } from '../core/types';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { GraphEditor } from './GraphEditor';
import { NumberField } from './NumberField';
import { liveChange, Select } from './PaintSection';
import { LABEL_W, labelEvery, PAD, ticks, timeOf, xOf } from './timeline-model';
import { TimelineRows } from './TimelineRows';
import type { WorkArea } from '../app/playback';

const LOOPS: [string, string][] = [['oneShot', 'One shot'], ['loop', 'Loop'], ['pingPong', 'Ping-pong']];
const RULER_HEIGHT = 24;
const NONE: ReadonlySet<number> = new Set();
const NO_EVENTS: EventInfo[] = [];

/** The element's content width from a ResizeObserver; 600 px while it reads 0 (jsdom, before layout). */
function useWidth() {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    if (!ref.current) return;
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    observer.observe(ref.current);
    return () => observer.disconnect();
  }, []);
  return [ref, width || 600] as const;
}

export interface TabItem { id: number; name: string }

/**
 * Tabs with click-select, double-click inline rename (Enter/blur commits, Esc cancels), × delete, and roving
 * tabIndex for ←/→ keyboard navigation.
 */
export function Tabs<T extends TabItem>({
  items, current, noun, label, focusSelector, onSelect, onRename, onDelete,
}: {
  items: T[]; current: number | null; noun: 'animation' | 'layer'; label: string; focusSelector?: string;
  onSelect(item: T): void; onRename(id: number, name: string): void; onDelete(id: number): void;
}) {
  const [renaming, setRenaming] = useState<number | null>(null);
  const cap = noun[0].toUpperCase() + noun.slice(1);
  // Enter and Esc end through blur, so blur is the single commit point; Esc first restores the old name.
  const key = (name: string, e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') e.currentTarget.value = name;
    if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur();
  };
  const rename = (item: T, value: string) => {
    setRenaming(null);
    const name = value.trim();
    if (name !== '' && name !== item.name) onRename(item.id, name);
  };
  const arrows = (e: KeyboardEvent<HTMLDivElement>) => {
    const by = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!by || !(e.target instanceof HTMLElement) || e.target.getAttribute('role') !== 'tab') return;
    e.preventDefault();
    e.stopPropagation(); // not a frame step, nor a canvas nudge
    const tabs = [...e.currentTarget.querySelectorAll<HTMLElement>('[role="tab"]')];
    const i = (tabs.indexOf(e.target) + by + tabs.length) % tabs.length;
    tabs[i].focus();
    onSelect(items[i]);
  };
  // No tab selected (none yet): the first one is in the tab order.
  const focusable = items.some((a) => a.id === current) ? current : items[0]?.id;
  return (
    <div role="tablist" aria-label={label} className="tabs" onKeyDown={arrows}>
      {items.map((a) => (
        <div key={a.id} role="presentation" className={a.id === current ? 'tab-row selected' : 'tab-row'}>
          <div role="tab" aria-selected={a.id === current} tabIndex={a.id === focusable ? 0 : -1} className="tab"
            onClick={(e) => {
              onSelect(a);
              if (focusSelector && e.detail > 0) e.currentTarget.closest<HTMLElement>(focusSelector)?.focus();
            }}
            onDoubleClick={() => setRenaming(a.id)}>
            {renaming === a.id
              ? (
                <input
                  aria-label={`${cap} name`} defaultValue={a.name} autoFocus
                  onFocus={(e) => e.currentTarget.select()}
                  onKeyDown={(e) => key(a.name, e)}
                  onBlur={(e) => rename(a, e.currentTarget.value)}
                  onClick={(e) => e.stopPropagation()} // not a tab click
                />
              )
              : title(a)}
          </div>
          <button aria-label={`Delete ${noun} ${title(a)}`} onClick={() => onDelete(a.id)}>×</button>
        </div>
      ))}
    </div>
  );
}

/** A tab's text: an item without a stored name (P1 files) still gets a visible, clickable tab. */
const title = (a: TabItem) => a.name || `Untitled #${a.id}`;

/** The ruler: frame ticks, second labels, optional draggable Work Area bar, and playhead scrub. */
function Ruler({
  duration, scale, width, workArea, onWorkArea, onTime,
}: {
  duration: number; scale: number; width: number;
  workArea: WorkArea | null;
  onWorkArea(next: WorkArea): void;
  onTime(t: number, start: boolean): void;
}) {
  const drag = useRef<{ pointer: number; mode: 'scrub' | 'start' | 'end' } | null>(null);
  // A release outside the window may never arrive.
  useEffect(() => {
    const blur = () => void (drag.current = null);
    window.addEventListener('blur', blur);
    return () => window.removeEventListener('blur', blur);
  }, []);
  const every = labelEvery(scale);
  const at = (e: PointerEvent<Element>, svg: SVGSVGElement | null) => {
    const left = (svg ?? e.currentTarget).getBoundingClientRect().left;
    return timeOf(e.clientX - left, scale, duration);
  };
  const svgRef = useRef<SVGSVGElement>(null);
  const end = (e: PointerEvent<SVGSVGElement>) => {
    if (drag.current?.pointer === e.pointerId) drag.current = null;
  };
  const workValid = workArea && workArea.start >= 0 && workArea.end <= duration && workArea.end > workArea.start;
  const xStart = workValid ? xOf(workArea.start, scale) : 0;
  const xEnd = workValid ? xOf(workArea.end, scale) : 0;
  return (
    <svg
      ref={svgRef}
      aria-label="Ruler" className="ruler" width={width} height={RULER_HEIGHT}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture?.(e.pointerId);
        drag.current = { pointer: e.pointerId, mode: 'scrub' };
        onTime(at(e, svgRef.current), true);
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d || d.pointer !== e.pointerId) return;
        if ((e.buttons & 1) === 0) return void (drag.current = null);
        const t = at(e, svgRef.current);
        if (d.mode === 'scrub') {
          onTime(t, false);
        } else if (workArea) {
          const minSpan = 1 / FPS;
          if (d.mode === 'start') onWorkArea({ start: Math.min(t, workArea.end - minSpan), end: workArea.end });
          else onWorkArea({ start: workArea.start, end: Math.max(t, workArea.start + minSpan) });
        }
      }}
      onPointerUp={end} onPointerCancel={end} onLostPointerCapture={end}
    >
      {workValid && (
        <g className="work-area">
          <rect x={xStart} y={0} width={Math.max(2, xEnd - xStart)} height={5} />
          <rect
            role="slider" aria-label="Work Area Start" aria-valuemin={0} aria-valuemax={duration} aria-valuenow={workArea.start}
            x={xStart - 4} y={0} width={8} height={10} className="work-handle"
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              e.stopPropagation();
              svgRef.current?.setPointerCapture?.(e.pointerId);
              drag.current = { pointer: e.pointerId, mode: 'start' };
            }}
          />
          <rect
            role="slider" aria-label="Work Area End" aria-valuemin={0} aria-valuemax={duration} aria-valuenow={workArea.end}
            x={xEnd - 4} y={0} width={8} height={10} className="work-handle"
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              e.stopPropagation();
              svgRef.current?.setPointerCapture?.(e.pointerId);
              drag.current = { pointer: e.pointerId, mode: 'end' };
            }}
          />
        </g>
      )}
      {ticks(duration, scale).map(({ frame, major }) => {
        const x = Math.round(xOf(frame / FPS, scale)) + 0.5; // crisp 1 px lines
        const label = major && (frame / FPS) % every === 0;
        return (
          <g key={frame} className={major ? 'major' : undefined}>
            <line x1={x} x2={x} y1={major ? 4 : 16} y2={RULER_HEIGHT} />
            {label && (x + 24 < width
              ? <text x={x + 4} y={12}>{frame / FPS}s</text>
              : <text x={x - 4} y={12} textAnchor="end">{frame / FPS}s</text>)}
          </g>
        );
      })}
    </svg>
  );
}

/**
 * The Animate-mode timeline (Call 10): animation tabs and settings on the left; the ruler, keyframe rows of `nodes`
 * (all rows when empty) and playhead in the middle; the graph editor (Call 11) at the right end. Document changes go
 * through `edit` (settings, key drags and graph edits through one LiveEdit, so a scrub is one undo step); the playhead
 * is UI state only. With the timeline focused, ←/→ step
 * frames, ⌫/Delete delete the selected keys, Esc rolls back a key drag, and none reach the canvas shortcuts.
 */
export function Timeline({ core, ui, edit, anims, nodes = NONE, events = NO_EVENTS }: {
  core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>; ui: Store<UiState>; edit: Edit; anims: AnimationInfo[];
  nodes?: ReadonlySet<number>; events?: EventInfo[];
}) {
  const current = useStore(ui, (s) => s.animation);
  const time = useStore(ui, (s) => s.time);
  const playing = useStore(ui, (s) => s.playing);
  const keys = useStore(ui, (s) => s.keys);
  const dopeSheet = useStore(ui, (s) => Boolean(s.dopeSheet));
  const workAreas = useStore(ui, (s) => s.workAreas ?? {});
  const live = useMemo(() => new LiveEdit(core), [core]);
  const [track, width] = useWidth();
  const anim = anims.find((a) => a.id === current);
  const scale = anim && anim.duration > 0 ? Math.max(1, width - 2 * PAD) / anim.duration : null;
  const workArea = anim ? workAreas[anim.id] ?? null : null;
  const setWorkArea = (next: WorkArea | null) => {
    if (!anim) return;
    const prev = { ...ui.get().workAreas };
    if (next) prev[anim.id] = next;
    else delete prev[anim.id];
    ui.set({ workAreas: prev });
  };
  const stop = () => pause(ui, () => anims);

  // The playhead stays within the chosen animation; another animation drops the key selection.
  const choose = (id: number, duration: number) =>
    ui.set((s) => ({ animation: id, time: Math.min(s.time, duration), ...(s.animation !== id && { keys: [] }) }));
  const add = () => edit(() => {
    const [id] = core.apply([{ op: 'addAnimation', duration: 1 }]);
    choose(id, 1);
  });
  const change = liveChange(edit, live);
  const set = (key: string) => (value: JsonValue, phase: Phase = 'commit') =>
    anim && change((): Command[] => [{ op: 'set', id: anim.id, key, value }], phase);
  const cancel = () => live.cancel();
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (editable(e.target)) return;
    if (e.key === 'Escape' && live.open) {
      e.stopPropagation();
      return live.cancel();
    }
    if (e.key === 'Backspace' || e.key === 'Delete') {
      e.preventDefault();
      e.stopPropagation(); // keys, never nodes, while the timeline has focus
      return edit(() => {
        const ids = ui.get().keys;
        if (ids.length === 0) return;
        core.apply([{ op: 'deleteKeyframe', ids }]);
        ui.set({ keys: [] });
      });
    }
    const frames = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!frames) return;
    e.preventDefault();
    e.stopPropagation(); // the canvas would nudge the selection too, even with no animation to step
    if (!anim) return;
    stop();
    ui.set({ time: stepFrame(ui.get().time, frames, anim.duration) });
  };

  return (
    <div className="timeline" tabIndex={0} aria-label="Timeline" onKeyDown={onKey}>
      <div className="timeline-side">
        <header>
          Animations
          <button aria-label="Add animation" onClick={add}>+</button>
        </header>
        <Tabs
          items={anims} current={current} noun="animation" label="Animations" focusSelector=".timeline"
          onSelect={(a) => choose(a.id, a.duration)}
          onRename={(id, value) => edit(() => core.apply([{ op: 'set', id, key: 'name', value }]))}
          onDelete={(id) => edit(() => core.apply([{ op: 'deleteAnimation', id }]))}
        />
        {anim && (
          <div className="timeline-settings">
            {/* App's capture-phase pause skips [data-play]: the click toggles from the state before the press. */}
            <button data-play="" className="play" aria-label={playing ? 'Pause' : 'Play'} onClick={() => togglePlay(ui, anim)}>
              {playing ? '❚❚' : '▶'}
            </button>
            <NumberField
              label="Duration" value={anim.duration} min={1 / FPS} step={1 / FPS} suffix="s" onCancel={cancel}
              onChange={(v, phase) => set('duration')(Math.max(1 / FPS, snap(v)), phase)} // on the frame grid
            />
            <NumberField label="Speed" value={anim.speed} step={0.01} onCancel={cancel} onChange={set('speed')} />
            <label className="field loop">
              <span>Loop</span>
              <Select label="Loop" value={anim.loop} options={LOOPS} pick={(v) => set('loop')(v)} />
            </label>
            <button
              type="button"
              aria-label="Dope sheet"
              aria-pressed={dopeSheet}
              onClick={() => ui.set({ dopeSheet: !dopeSheet })}
            >Group</button>
            <button
              type="button"
              aria-label="Work area"
              aria-pressed={Boolean(workArea)}
              onClick={() => setWorkArea(workArea ? null : { start: snap(anim.duration * 0.25), end: Math.max(1 / FPS, snap(anim.duration * 0.75)) })}
            >Work</button>
          </div>
        )}
      </div>
      <div className="timeline-track">
        <div className="ruler-row">
          <div className="ruler-cell" ref={track}>
            {anim && scale !== null && (
              <Ruler duration={anim.duration} scale={scale} width={width} workArea={workArea} onWorkArea={setWorkArea} onTime={(t, start) => {
                if (start) stop();
                ui.set({ time: t });
              }} />
            )}
          </div>
        </div>
        {anim && scale !== null && <>
          <TimelineRows
            anim={anim}
            scale={scale}
            nodes={nodes}
            ui={ui}
            live={live}
            edit={edit}
            events={events}
            onAddEventKey={(eventId) => edit(() => core.apply([{ op: 'addEventKey', animationId: anim.id, eventId, time: ui.get().time }]))}
          />
          <div className="playhead" style={{ left: LABEL_W + Math.round(xOf(time, scale)) }} />
        </>}
      </div>
      {anim && <GraphEditor anim={anim} keys={keys} live={live} edit={edit} />}
    </div>
  );
}
