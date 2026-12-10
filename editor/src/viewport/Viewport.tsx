import { browserHost, decode, DecodeError, Replayer, type Command } from '@vbie/web/render';
import { useEffect, useRef } from 'react';
import { pruneSelection } from '../app/selection';
import { shortcut, type Action } from '../app/shortcuts';
import type { EditorCore } from '../core/editor-core';
import type { ArtboardInfo } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { HandTool } from '../tools/hand';
import type { PointerIn, Tool } from '../tools/tool';
import { wheel, zoom100, zoomToRect } from './camera';
import { renderFrame } from './render';

/** Decodes at once (ADR-0005); a damaged list draws what decoded before the error. */
function decodeNow(bytes: Uint8Array): Command[] {
  try {
    return decode(bytes);
  } catch (e) {
    if (e instanceof DecodeError) return e.commands;
    throw e;
  }
}

export type Actions = Partial<Record<Action, () => void>>;

/** Typing in a field must not trigger shortcuts, Space panning or tool keys. */
const editable = (t: EventTarget | null) =>
  t instanceof HTMLElement && (t.isContentEditable || t.matches('input, textarea, select'));

/**
 * Canvas filling its cell. Redraws on requestAnimationFrame only; listeners just mark it dirty.
 * `actions` (from the app) are ignored while a pointer drag is active.
 */
export function Viewport({ core, ui, tool, actions: appActions }: { core: EditorCore; ui: Store<UiState>; tool: Tool | null; actions?: Actions }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const toolRef = useRef(tool);
  const actionsRef = useRef(appActions);
  useEffect(() => {
    toolRef.current = tool;
    actionsRef.current = appActions;
  }, [tool, appActions]);

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return;
    const view = { w: 0, h: 0, dpr: 1 };
    let raf = 0;
    let docDirty = true;
    let cmds: Command[] = [];
    let artboard: ArtboardInfo | null = null;
    let fitted = -1; // core.generation last fitted
    let spaceHeld = false;
    let active: Tool | null = null; // receives the current drag
    let last: PointerIn = { x: 0, y: 0, shift: false, alt: false, mod: false, down: false };

    const requestRender = () => {
      raf ||= requestAnimationFrame(frame);
    };
    const replayer = new Replayer(browserHost, requestRender);
    const hand = new HandTool(ui);
    const routed = () => (spaceHeld || ui.get().tool === 'hand' ? hand : toolRef.current);
    const setCursor = () => {
      canvas.style.cursor = (active ?? routed())?.cursor(last) ?? 'default';
    };
    const fit = (rect: [number, number, number, number]) => ui.set({ camera: zoomToRect(rect, view.w, view.h) });

    const frame = () => {
      cancelAnimationFrame(raf); // a resize paints at once; drop the pending frame
      raf = 0;
      if (view.w === 0 || view.h === 0) return;
      if (docDirty) {
        docDirty = false;
        cmds = decodeNow(core.drawList(0));
        artboard = core.artboard();
      }
      if (fitted !== core.generation) {
        fitted = core.generation;
        if (artboard) fit([0, 0, artboard.width, artboard.height]);
      }
      const camera = ui.get().camera;
      renderFrame(ctx, {
        width: view.w, height: view.h, dpr: view.dpr, camera, artboard, cmds, replayer,
        overlay: (c) => toolRef.current?.overlay?.(c, camera),
      });
    };

    const actions: Actions = {
      zoomFit: () => artboard && fit([0, 0, artboard.width, artboard.height]),
      zoom100: () => ui.set((s) => ({ camera: zoom100(s.camera, view.w, view.h) })),
      zoomSelection: () => {
        pruneSelection(ui, core); // a stale id would make bounds throw
        const sel = ui.get().selection;
        const b = sel.length > 0 ? core.bounds(sel) : null;
        if (b) fit(b.aabb);
      },
      toolSelect: () => ui.set({ tool: 'select' }),
      toolHand: () => ui.set({ tool: 'hand' }),
    };

    const pointer = (e: PointerEvent | MouseEvent): PointerIn => {
      const r = canvas.getBoundingClientRect();
      return { x: e.clientX - r.left, y: e.clientY - r.top, shift: e.shiftKey, alt: e.altKey, mod: e.metaKey || e.ctrlKey, down: (e.buttons & 1) !== 0 };
    };
    // Overlay changes (hover, marquee) need a frame; the hand only moves the camera, which the store reports.
    const after = (t: Tool | null) => {
      setCursor();
      if (t?.overlay) requestRender();
    };
    const endDrag = (f: (t: Tool) => void) => {
      const t = active;
      active = null;
      if (t) f(t);
      after(t);
    };
    const ac = new AbortController();
    const on = <K extends keyof HTMLElementEventMap>(
      target: HTMLElement | Window, type: K, f: (e: HTMLElementEventMap[K]) => void, passive?: boolean,
    ) => target.addEventListener(type, f as EventListener, { signal: ac.signal, passive });

    on(canvas, 'pointerdown', (e) => {
      if (e.button !== 0) return;
      last = pointer(e);
      active = routed();
      if (!active) return;
      canvas.setPointerCapture(e.pointerId);
      active.down(last);
      after(active);
    });
    on(canvas, 'pointermove', (e) => {
      last = pointer(e);
      const t = active ?? routed();
      t?.move(last);
      after(t);
    });
    on(canvas, 'pointerup', (e) => {
      last = pointer(e);
      endDrag((t) => t.up(last));
    });
    on(canvas, 'pointercancel', () => endDrag((t) => t.cancel()));
    on(canvas, 'wheel', (e) => {
      e.preventDefault();
      const p = pointer(e);
      ui.set((s) => ({ camera: wheel(s.camera, { deltaX: e.deltaX, deltaY: e.deltaY, deltaMode: e.deltaMode, mod: p.mod, x: p.x, y: p.y }) }));
    }, false);
    on(window, 'keydown', (e) => {
      if (editable(e.target)) return;
      if (e.code === 'Space') {
        e.preventDefault();
        spaceHeld = true;
        return setCursor();
      }
      const k = { key: e.key, code: e.code, shift: e.shiftKey, alt: e.altKey, mod: e.metaKey || e.ctrlKey };
      const action = shortcut(k);
      const run = action && (actions[action] ?? (active ? undefined : actionsRef.current?.[action]));
      if (run) run();
      else if (!toolRef.current?.key?.(k)) return;
      e.preventDefault();
      requestRender();
    });
    on(window, 'keyup', (e) => {
      if (e.code !== 'Space') return;
      e.preventDefault(); // a focused button would click on Space up
      spaceHeld = false;
      setCursor();
    });
    on(window, 'blur', () => {
      spaceHeld = false;
      setCursor();
    });

    const observer = new ResizeObserver(([entry]) => {
      view.w = entry.contentRect.width;
      view.h = entry.contentRect.height;
      view.dpr = window.devicePixelRatio || 1;
      canvas.width = Math.round(view.w * view.dpr);
      canvas.height = Math.round(view.h * view.dpr);
      frame(); // resizing clears the canvas: repaint now, not a frame later
    });
    observer.observe(canvas);
    let prev = ui.get();
    const unsubUi = ui.subscribe(() => {
      const s = ui.get();
      if (s.camera !== prev.camera || s.selection !== prev.selection) requestRender();
      if (s.tool !== prev.tool) setCursor();
      prev = s;
    });
    const unsubCore = core.subscribe(() => {
      docDirty = true;
      requestRender();
    });
    setCursor();
    return () => {
      cancelAnimationFrame(raf);
      ac.abort();
      observer.disconnect();
      unsubUi();
      unsubCore();
      active?.cancel();
      replayer.clear();
    };
  }, [core, ui]);

  return <canvas ref={ref} className="viewport" />;
}
