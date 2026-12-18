import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react';
import { editable } from '../app/dom';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import type { LiveEdit } from '../core/live';
import type { AnimationInfo, Command, InputInfo, LayerInfo, Pt2 } from '../core/types';
import { useStore, type Store } from '../store/store';
import type { Camera, UiState } from '../store/ui';
import { toArtboard, wheel } from '../viewport/camera';
import { Select } from './PaintSection';
import { fitView, NODE_H, NODE_W, nodeAt, type GraphEdge, type GraphNode } from './sm-graph';

type Drag =
  | { kind: 'node'; pointer: number; id: number; startX: number; startY: number; x0: number; y0: number; zoom: number; dx: number; dy: number }
  | { kind: 'connect'; pointer: number; from: GraphNode }
  | { kind: 'pan'; pointer: number; startX: number; startY: number; view0: Camera; moved: boolean };

interface Band { x1: number; y1: number; x2: number; y2: number }

export interface LayerDebugState {
  layerIndex: number;
  activeStateId: number | null;
  activeStateName: string;
  mixFromStateId: number | null;
  mixProgress: number | null;
}

const z = (n: number) => (n === 0 ? 0 : n);
const viewTransform = (v: Camera) => `translate(${z(v.x)} ${z(v.y)}) scale(${v.zoom})`;

export function StateGraph({ layer, nodes, edges, anims, inputs, ui, edit, core, live, preview = false, activeStates, debugState, lastFiredEvent, onForceState }: {
  layer: LayerInfo; nodes: GraphNode[]; edges: GraphEdge[];
  anims: AnimationInfo[]; inputs: InputInfo[];
  ui: Store<UiState>; edit: Edit; core: Pick<EditorCore, 'apply'>; live: LiveEdit;
  preview?: boolean;
  activeStates?: ReadonlySet<number>;
  debugState?: LayerDebugState;
  lastFiredEvent?: string;
  onForceState?: (stateId: number) => void;
}) {
  const graphSel = useStore(ui, (s) => s.graphSel);
  const [view, setView] = useState<Camera>({ x: 0, y: 0, zoom: 1 });
  const [band, setBand] = useState<Band | null>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const sizeRef = useRef({ w: 600, h: 200 });
  const viewRef = useRef(view);
  viewRef.current = view;
  const nodesRef = useRef(nodes);
  nodesRef.current = nodes;
  const drag = useRef<Drag | null>(null);
  const suppressClick = useRef(false);
  const clickTimer = useRef(0);

  const armSuppress = () => {
    window.clearTimeout(clickTimer.current);
    suppressClick.current = true;
    clickTimer.current = window.setTimeout(() => { suppressClick.current = false; }, 0);
  };
  const clearSuppress = () => {
    window.clearTimeout(clickTimer.current);
    suppressClick.current = false;
  };

  const readSize = () => {
    const r = svgRef.current?.getBoundingClientRect();
    return { w: r && r.width > 0 ? r.width : sizeRef.current.w, h: r && r.height > 0 ? r.height : sizeRef.current.h };
  };

  useEffect(() => {
    const el = svgRef.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver((entries) => {
      const r = entries[0]?.contentRect;
      if (r && r.width > 0 && r.height > 0) sizeRef.current = { w: r.width, h: r.height };
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const el = svgRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      setView((c) => wheel(c, {
        deltaX: e.deltaX, deltaY: e.deltaY, deltaMode: e.deltaMode,
        mod: e.ctrlKey || e.metaKey, x: e.clientX - r.left, y: e.clientY - r.top,
      }));
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, []);

  useLayoutEffect(() => {
    const toGraph = (clientX: number, clientY: number): Pt2 => {
      const r = svgRef.current?.getBoundingClientRect();
      return toArtboard(viewRef.current, [clientX - (r?.left ?? 0), clientY - (r?.top ?? 0)]);
    };
    const ac = new AbortController();
    const on = <K extends keyof WindowEventMap>(type: K, f: (e: WindowEventMap[K]) => void, capture = false) =>
      window.addEventListener(type, f, { capture, signal: ac.signal });
    const own = (e: PointerEvent) => drag.current?.pointer === e.pointerId;

    const end = (commit: boolean, upEvent?: PointerEvent) => {
      const d = drag.current;
      drag.current = null;
      if (!d) return;
      if (d.kind === 'node') {
        if (d.dx === 0 && d.dy === 0) return clearSuppress();
        if (!commit) {
          clearSuppress();
          live.cancel();
        } else {
          armSuppress();
          if (live.open) {
            edit(() => live.change(() => [
              { op: 'set', id: d.id, key: 'x', value: d.x0 + d.dx },
              { op: 'set', id: d.id, key: 'y', value: d.y0 + d.dy },
            ], 'commit'), live);
          }
        }
        return;
      }
      if (d.kind === 'connect') {
        setBand(null);
        if (!commit || !upEvent) return clearSuppress();
        armSuppress();
        const target = nodeAt(nodesRef.current, toGraph(upEvent.clientX, upEvent.clientY));
        if (!target) return;
        if (target.kind === 'entry' || target.kind === 'any') {
          ui.set({ status: 'Transitions cannot end at Entry or Any' });
          return;
        }
        edit(() => {
          const [id] = core.apply([{ op: 'addTransition', fromId: d.from.id, toId: target.id }]);
          ui.set({ graphSel: { kind: 'transition', id } });
        });
        return;
      }
      if (!commit) {
        clearSuppress();
        if (d.moved) setView(d.view0);
      } else if (d.moved) {
        armSuppress();
      } else if (ui.get().graphSel) {
        ui.set({ graphSel: null });
      }
    };

    on('pointermove', (e) => {
      const d = drag.current;
      if (!d || !own(e)) return;
      if ((e.buttons & 1) === 0) return end(false);
      if (d.kind === 'node') {
        if ((d.dx !== 0 || d.dy !== 0) && !live.open) return void (drag.current = null);
        const dx = Math.round((e.clientX - d.startX) / d.zoom);
        const dy = Math.round((e.clientY - d.startY) / d.zoom);
        if (dx === d.dx && dy === d.dy) return;
        d.dx = dx;
        d.dy = dy;
        if (dx === 0 && dy === 0) live.cancel();
        else {
          edit(() => live.change(() => [
            { op: 'set', id: d.id, key: 'x', value: d.x0 + dx },
            { op: 'set', id: d.id, key: 'y', value: d.y0 + dy },
          ], 'preview'), live);
        }
        return;
      }
      if (d.kind === 'connect') {
        const [x2, y2] = toGraph(e.clientX, e.clientY);
        setBand({ x1: d.from.x + NODE_W / 2, y1: d.from.y, x2, y2 });
        return;
      }
      const dx = e.clientX - d.startX;
      const dy = e.clientY - d.startY;
      if (dx !== 0 || dy !== 0) d.moved = true;
      setView({ x: z(d.view0.x + dx), y: z(d.view0.y + dy), zoom: d.view0.zoom });
    });

    on('pointerup', (e) => own(e) && end(true, e));
    on('pointercancel', (e) => own(e) && end(false));
    on('lostpointercapture', (e) => own(e) && end(false));
    on('pointerdown', (e) => drag.current && !own(e) && end(false), true);
    on('keydown', (e) => {
      if (!drag.current) return;
      if (e.key === 'Escape') return end(false);
      e.preventDefault();
      e.stopImmediatePropagation();
    }, true);
    for (const type of ['copy', 'cut', 'paste'] as const) {
      on(type, (e) => {
        if (!drag.current) return;
        e.preventDefault();
        e.stopImmediatePropagation();
      }, true);
    }
    on('blur', () => end(false));
    return () => {
      ac.abort();
      clearSuppress();
      end(false);
    };
  }, [live, edit, core, ui]);

  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (editable(e.target)) return;
    if (e.key === 'Backspace' || e.key === 'Delete') {
      e.preventDefault();
      e.stopPropagation();
      const sel = ui.get().graphSel;
      if (!sel) return;
      if (sel.kind === 'state' && nodes.find((n) => n.id === sel.id)?.fixed) {
        ui.set({ status: 'Entry, Any and Exit states cannot be deleted' });
        return;
      }
      edit(() => {
        core.apply([{ op: 'delete', id: sel.id }]);
        ui.set({ graphSel: null });
      });
      return;
    }
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.stopPropagation(); // never nudge canvas nodes from the graph
    }
  };

  const center = (): Pt2 => {
    const { w, h } = readSize();
    const [gx, gy] = toArtboard(viewRef.current, [w / 2, h / 2]);
    return [z(Math.round(gx)), z(Math.round(gy))];
  };

  const placeState = (cmd: Extract<Command, { op: 'addState' }>) => edit(() => {
    const [id] = core.apply([cmd]);
    ui.set({ graphSel: { kind: 'state', id } });
  });

  const firstNum = inputs.find((i) => i.type === 'number') ?? null;
  const addKind = (kind: 'entry' | 'any' | 'exit', label: string) =>
    !layer.states.some((s) => s.kind === kind) && (
      <button type="button" onClick={() => { const [x, y] = center(); placeState({ op: 'addState', layerId: layer.id, kind, x, y }); }}>
        {label}
      </button>
    );

  return (
    <div
      className="sm-graph"
      tabIndex={0}
      aria-label="State machine graph"
      onKeyDown={onKey}
      onClick={() => ui.get().graphSel && ui.set({ graphSel: null })}
    >
      <div className="sm-bar" inert={preview || undefined} onClick={(e) => e.stopPropagation()} onPointerDown={(e) => e.stopPropagation()}>
        <Select
          label="Add animation state"
          value=""
          empty="+ Animation"
          options={anims.map((a) => [String(a.id), a.name || `Untitled #${a.id}`])}
          pick={(v) => {
            if (!v) return;
            const [x, y] = center();
            placeState({ op: 'addState', layerId: layer.id, kind: 'animation', x, y, animationId: Number(v) });
          }}
        />
        <button
          type="button"
          disabled={!firstNum}
          onClick={() => {
            if (!firstNum) return;
            const [x, y] = center();
            placeState({ op: 'addState', layerId: layer.id, kind: 'blend1D', x, y, inputId: firstNum.id });
          }}
        >Add blend state</button>
        {addKind('entry', 'Add entry state')}
        {addKind('any', 'Add any state')}
        {addKind('exit', 'Add exit state')}
        <button type="button" className="sm-fit" onClick={() => { const { w, h } = readSize(); setView(fitView(nodes, w, h)); }}>
          Fit
        </button>
        {preview && lastFiredEvent && (
          <span className="sm-event-flash" data-testid="sm-firing-event">⚡ {lastFiredEvent}</span>
        )}
      </div>
      <svg
        ref={svgRef}
        width="100%"
        height="100%"
        onClickCapture={(e) => {
          if (!suppressClick.current) return;
          clearSuppress();
          e.stopPropagation();
        }}
        onPointerDown={(e) => {
          if (e.button !== 0 || drag.current) return;
          clearSuppress();
          e.currentTarget.setPointerCapture?.(e.pointerId);
          drag.current = { kind: 'pan', pointer: e.pointerId, startX: e.clientX, startY: e.clientY, view0: viewRef.current, moved: false };
        }}
      >
        <defs>
          <marker id="sm-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
            <path d="M 0 1.5 L 9 5 L 0 8.5 z" fill="context-stroke" />
          </marker>
        </defs>
        <g data-view="" transform={viewTransform(view)}>
          {edges.map((edge) => {
            const selected = graphSel?.kind === 'transition' && graphSel.id === edge.id;
            return (
              <g
                key={edge.id}
                role="button"
                aria-label={`Transition ${edge.label}`}
                aria-pressed={selected}
                className={selected ? 'sm-edge selected' : 'sm-edge'}
                onPointerDown={(e) => e.stopPropagation()}
                onClick={(e) => {
                  e.stopPropagation();
                  ui.set({ graphSel: { kind: 'transition', id: edge.id } });
                }}
              >
                <path className="hit" d={edge.path} />
                <path className="line" d={edge.path} markerEnd="url(#sm-arrow)" />
              </g>
            );
          })}
          {band && <line className="sm-band" x1={band.x1} y1={band.y1} x2={band.x2} y2={band.y2} markerEnd="url(#sm-arrow)" />}
          {nodes.map((node) => {
            const selected = graphSel?.kind === 'state' && graphSel.id === node.id;
            const cls = [
              'sm-node',
              node.fixed ? 'fixed' : '',
              selected ? 'selected' : '',
              activeStates?.has(node.id) ? 'active' : '',
            ].filter(Boolean).join(' ');
            return (
              <g
                key={node.id}
                role="button"
                aria-label={`State ${node.label}`}
                aria-pressed={selected}
                className={cls}
                onPointerDown={(e) => {
                  if (preview || e.button !== 0 || drag.current) return;
                  e.stopPropagation();
                  clearSuppress();
                  e.currentTarget.setPointerCapture?.(e.pointerId);
                  ui.set({ graphSel: { kind: 'state', id: node.id } });
                  drag.current = {
                    kind: 'node', pointer: e.pointerId, id: node.id,
                    startX: e.clientX, startY: e.clientY, x0: node.x, y0: node.y,
                    zoom: viewRef.current.zoom, dx: 0, dy: 0,
                  };
                }}
                onClick={(e) => {
                  e.stopPropagation();
                  if (!preview) ui.set({ graphSel: { kind: 'state', id: node.id } });
                }}
              >
                <rect x={node.x - NODE_W / 2} y={node.y - NODE_H / 2} width={NODE_W} height={NODE_H} rx={6} />
                {preview && debugState?.activeStateId === node.id && debugState.mixProgress != null && (
                  <rect
                    className="sm-progress"
                    data-testid={`sm-progress-${node.id}`}
                    x={node.x - NODE_W / 2}
                    y={node.y + NODE_H / 2 - 3}
                    width={Math.max(2, NODE_W * debugState.mixProgress)}
                    height={3}
                    fill="#38bdf8"
                  />
                )}
                <text x={node.x} y={node.y} textAnchor="middle" dominantBaseline="central">{node.label}</text>
                {preview && !node.fixed && onForceState && (
                  <text
                    x={node.x + NODE_W / 2 - 14}
                    y={node.y - NODE_H / 2 + 10}
                    className="sm-force-btn"
                    role="button"
                    aria-label={`Force ${node.label}`}
                    onPointerDown={(e) => e.stopPropagation()}
                    onClick={(e) => {
                      e.stopPropagation();
                      onForceState(node.id);
                    }}
                  >▶</text>
                )}
                {node.kind !== 'exit' && (
                  <circle
                    className="sm-port"
                    role="button"
                    aria-label={`Connect ${node.label}`}
                    cx={node.x + NODE_W / 2}
                    cy={node.y}
                    r={5}
                    onClick={(e) => e.stopPropagation()}
                    onPointerDown={(e) => {
                      if (preview || e.button !== 0 || drag.current) return;
                      e.stopPropagation();
                      clearSuppress();
                      e.currentTarget.setPointerCapture?.(e.pointerId);
                      drag.current = { kind: 'connect', pointer: e.pointerId, from: node };
                    }}
                  />
                )}
              </g>
            );
          })}
        </g>
      </svg>
    </div>
  );
}
