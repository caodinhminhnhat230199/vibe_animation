import './agent-settings.css';
import './drawing-dialogs.css';
import { useEffect, useId, useRef, useState, type PointerEvent } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { blank, fill, lineCells, MAX_COLORS, MAX_FRAMES, newSprite, paint, pixelArgs, removeColor, resize, SIDES, type Frame, type Sprite } from './pixel-model';
import { useDialog } from './use-dialog';

type PixelTool = 'pencil' | 'eraser' | 'fill';
const VIEW = 384; // px, the drawing canvas
const MAX_UNDO = 100;

let kept: Sprite | null = null; // the last drawing, so closing the dialog does not lose it

function draw(canvas: HTMLCanvasElement | null, { side, palette }: Sprite, frame: Frame, under?: Frame, cursor: number | null = null): void {
  const ctx = canvas?.getContext('2d');
  if (!canvas || !ctx) return;
  const size = canvas.width / side;
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  for (const [cells, alpha] of [[under, 0.25], [frame, 1]] as const) {
    ctx.globalAlpha = alpha;
    cells?.forEach((value, i) => {
      if (value === 0) return;
      ctx.fillStyle = palette[value - 1];
      ctx.fillRect((i % side) * size, Math.floor(i / side) * size, size, size);
    });
  }
  ctx.globalAlpha = 1;
  if (cursor === null) return;
  ctx.strokeStyle = '#0d99ff';
  ctx.lineWidth = 3;
  ctx.strokeRect((cursor % side) * size, Math.floor(cursor / side) * size, size, size);
}

function Thumb({ sprite, frame, label }: { sprite: Sprite; frame: Frame; label?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => draw(ref.current, sprite, frame), [sprite, frame]);
  return <canvas ref={ref} width={sprite.side} height={sprite.side} aria-label={label} role={label && 'img'} />;
}

/** Draws pixel art or a short sprite animation on a grid and places it on the artboard as one undo step. */
export function PixelDialog({ core, ui, edit, onClose }: { core: EditorCore; ui: Store<UiState>; edit: Edit; onClose: () => void }) {
  const id = useId();
  const dialog = useDialog(onClose, (e) => onKey(e));
  const [sprite, setSprite] = useState<Sprite>(() => kept ?? newSprite());
  const [past, setPast] = useState<Sprite[]>([]);
  const [at, setAt] = useState(0);
  const [tool, setTool] = useState<PixelTool>('pencil');
  const [picked, setColor] = useState(0);
  const [cursor, setCursor] = useState<number | null>(null); // the cell the arrow keys are on, while the grid has focus
  const [mirror, setMirror] = useState(false);
  const [tick, setTick] = useState(0);
  const [error, setError] = useState('');
  const canvas = useRef<HTMLCanvasElement>(null);
  const last = useRef<number | null>(null); // the cell of the drag's last event
  const color = Math.min(picked, sprite.palette.length - 1); // an undo may have taken the color away
  const current = Math.min(at, sprite.frames.length - 1);
  const frame = sprite.frames[current];
  const moving = sprite.frames.length > 1;

  useEffect(() => { kept = sprite; }, [sprite]);
  useEffect(() => draw(canvas.current, sprite, frame, sprite.frames[current - 1], cursor), [sprite, frame, current, cursor]);
  useEffect(() => {
    if (!moving) return;
    const timer = window.setInterval(() => setTick((t) => t + 1), 1000 / sprite.fps);
    return () => clearInterval(timer);
  }, [moving, sprite.fps]);

  const remember = () => setPast((p) => [...p.slice(1 - MAX_UNDO), sprite]);
  const change = (next: Partial<Sprite>) => {
    remember();
    setSprite((s) => ({ ...s, ...next }));
  };
  const setFrame = (next: Frame) => setSprite((s) => ({ ...s, frames: s.frames.map((f, i) => (i === current ? next : f)) }));
  const undo = () => {
    const before = past.at(-1);
    if (!before) return;
    setSprite(before);
    setPast(past.slice(0, -1));
  };
  const cellAt = (e: PointerEvent<HTMLCanvasElement>): number => {
    const r = e.currentTarget.getBoundingClientRect();
    const on = (v: number, size: number) => Math.min(sprite.side - 1, Math.max(0, Math.floor((v / (size || VIEW)) * sprite.side)));
    return on(e.clientY - r.top, r.height) * sprite.side + on(e.clientX - r.left, r.width);
  };
  const value = tool === 'eraser' ? 0 : color + 1;
  const down = (e: PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return;
    const cell = cellAt(e);
    setCursor(null);
    remember();
    if (tool === 'fill') return setFrame(fill(frame, sprite.side, cell, value));
    e.currentTarget.setPointerCapture?.(e.pointerId);
    last.current = cell;
    setFrame(paint(frame, sprite.side, [cell], value, mirror));
  };
  const move = (e: PointerEvent<HTMLCanvasElement>) => {
    if (last.current === null) return;
    if ((e.buttons & 1) === 0) return void (last.current = null);
    const cell = cellAt(e);
    if (cell === last.current) return;
    setFrame(paint(frame, sprite.side, lineCells(sprite.side, last.current, cell), value, mirror));
    last.current = cell;
  };
  const onKey = (e: KeyboardEvent) => {
    if (document.activeElement !== canvas.current) return;
    const { side } = sprite;
    const from = Math.min(cursor ?? 0, side * side - 1);
    const [x, y] = [from % side, Math.floor(from / side)];
    const step: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    if (step[e.key]) {
      const on = (v: number) => Math.min(side - 1, Math.max(0, v));
      setCursor(cursor === null ? from : on(y + step[e.key][1]) * side + on(x + step[e.key][0]));
    } else if (e.key === ' ' || e.key === 'Enter') {
      remember();
      setCursor(from);
      setFrame(tool === 'fill' ? fill(frame, side, from, value) : paint(frame, side, [from], value, mirror));
    } else return;
    e.preventDefault();
  };
  const insert = () => {
    const board = core.artboard();
    if (!board) return;
    if (sprite.frames.some((f) => f.every((v) => v === 0))) return setError(moving ? 'A frame is empty: draw on it or delete it.' : 'Draw something first.');
    const size = Math.max(1, Math.floor((Math.min(board.width, board.height) * 0.5) / sprite.side)); // whole units stay sharp
    edit(() => {
      try {
        const out = core.callTool('draw_pixels', pixelArgs(sprite, [board.width / 2, board.height / 2], size));
        if (out.kind !== 'json') return;
        const made = out.value as { id: number; animationId?: number };
        ui.set({ selection: [made.id], tool: 'select', ...(made.animationId !== undefined && { mode: 'animate', tab: 'timeline', animation: made.animationId, time: 0, playing: true, keys: [] }) });
        onClose();
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      }
    });
  };
  const tools: [PixelTool, string][] = [['pencil', 'Pencil'], ['eraser', 'Eraser'], ['fill', 'Fill']];

  return (
    <div className="ai-settings-backdrop" onPointerDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={dialog} className="ai-settings-dialog pixel-dialog" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`}>
        <div className="ai-settings-head">
          <h2 id={`${id}-title`}>Pixel art</h2>
          <button type="button" className="ai-settings-close" aria-label="Close" onClick={onClose}>×</button>
        </div>
        <div className="ai-settings-body">
          <div className="draw-row" role="toolbar" aria-label="Pixel tools">
            {tools.map(([name, label]) => (
              <button key={name} type="button" aria-pressed={tool === name} onClick={() => setTool(name)}>{label}</button>
            ))}
            <label><input type="checkbox" checked={mirror} onChange={(e) => setMirror(e.currentTarget.checked)} /> Mirror</label>
            <button type="button" disabled={past.length === 0} onClick={undo}>Undo</button>
            <button type="button" onClick={() => change({ frames: sprite.frames.map((f, i) => (i === current ? blank(sprite.side) : f)) })}>Clear</button>
            <label>Grid <select aria-label="Grid size" value={sprite.side} onChange={(e) => {
              const side = Number(e.currentTarget.value);
              change({ side, frames: sprite.frames.map((f) => resize(f, sprite.side, side)) });
            }}>{SIDES.map((n) => <option key={n} value={n}>{n} × {n}</option>)}</select></label>
          </div>
          <div className="pixel-main">
            <canvas ref={canvas} className="pixel-canvas" width={VIEW} height={VIEW} tabIndex={0} role="application"
              aria-label={`Drawing${cursor === null ? '' : `, column ${(cursor % sprite.side) + 1}, row ${Math.floor(cursor / sprite.side) + 1}`}. Arrow keys move, Space draws.`}
              onBlur={() => setCursor(null)} style={{ '--cell': `${100 / sprite.side}%` } as object}
              onPointerDown={down} onPointerMove={move} onPointerUp={() => { last.current = null; }} onPointerCancel={() => { last.current = null; }} />
            <div className="pixel-palette" role="group" aria-label="Colors">
              {sprite.palette.map((c, i) => (
                <button key={i} type="button" aria-label={`Color ${i + 1}, ${c}`} aria-pressed={i === color} style={{ background: c }} onClick={() => { setColor(i); if (tool === 'eraser') setTool('pencil'); }} />
              ))}
              <button type="button" aria-label="Add color" disabled={sprite.palette.length >= MAX_COLORS} onClick={() => {
                change({ palette: [...sprite.palette, '#808080'] });
                setColor(sprite.palette.length);
              }}>+</button>
              <input type="color" aria-label="Edit color" value={sprite.palette[color]} onChange={(e) => {
                const next = e.currentTarget.value;
                setSprite((s) => ({ ...s, palette: s.palette.map((c, i) => (i === color ? next : c)) }));
              }} />
              <button type="button" className="wide" disabled={sprite.palette.length < 2} onClick={() => {
                remember();
                setSprite(removeColor(sprite, color));
                setColor(Math.max(0, color - 1));
              }}>Delete color</button>
              {moving && <Thumb sprite={sprite} frame={sprite.frames[tick % sprite.frames.length]} label="Animation preview" />}
            </div>
          </div>
          <div className="draw-row pixel-frames" role="group" aria-label="Frames">
            {sprite.frames.map((f, i) => (
              <button key={i} type="button" aria-label={`Frame ${i + 1}`} aria-pressed={i === current} onClick={() => setAt(i)}><Thumb sprite={sprite} frame={f} /></button>
            ))}
            <button type="button" disabled={sprite.frames.length >= MAX_FRAMES} onClick={() => {
              change({ frames: [...sprite.frames.slice(0, current + 1), frame, ...sprite.frames.slice(current + 1)] });
              setAt(current + 1);
            }}>Add frame</button>
            <button type="button" disabled={!moving} onClick={() => {
              change({ frames: sprite.frames.filter((_, i) => i !== current) });
              setAt(Math.max(0, current - 1));
            }}>Delete frame</button>
            {moving && <label>Speed <input type="number" min={1} max={60} value={sprite.fps} onChange={(e) => {
              const fps = Number(e.currentTarget.value);
              if (fps >= 1 && fps <= 60) setSprite((s) => ({ ...s, fps }));
            }} /> fps</label>}
          </div>
          {error && <p className="share-notice" role="alert" data-bad>{error}</p>}
          <div className="draw-row end"><button type="button" className="ai-settings-primary" onClick={insert}>Place on the artboard</button></div>
        </div>
      </div>
    </div>
  );
}
