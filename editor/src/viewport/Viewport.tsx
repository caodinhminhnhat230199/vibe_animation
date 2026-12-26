import { browserHost, decode, DecodeError, Replayer, type Command } from '@vbie/web/render';
import { useEffect, useRef } from 'react';
import { pause as pausePlayback } from '../app/animate';
import { editable } from '../app/dom';
import { pointerKinds } from '../app/preview';
import { pruneSelection } from '../app/selection';
import { allowedInPreview, allowedWhileDragging, keepsPlaying, shortcut, type Action } from '../app/shortcuts';
import type { EditorCore } from '../core/editor-core';
import type { ArtboardInfo, BoneInfo, ConstraintInfo, MotionPathInfo, PointerKind, Pt2 } from '../core/types';
import { isImage } from '../io/image';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { HandTool } from '../tools/hand';
import type { PointerIn, Tool } from '../tools/tool';
import { toArtboard, wheel, zoom100, zoomToRect } from './camera';
import { watchDpr } from './dpr';
import { OnionSkinRenderer } from './onion_skin';
import { drawBones, drawConstraints, drawMotionPath, drawPixelGrid, drawRulers } from './overlay';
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

export type Actions = Partial<Record<Action, () => void>> & { exitPreview?: () => void };
const inspectorButton = (target: EventTarget | null) =>
  target instanceof Element && target.closest('.inspector-tabs button, .agent-panel button') !== null;

/**
 * Canvas filling its cell. Redraws on requestAnimationFrame only; listeners just mark it dirty.
 * While a pointer drag is active only camera shortcuts run; a drag that loses its pointer-up is cancelled.
 * A multi-gesture session (pen) is finished before any non-camera action, on a tool change and on unmount.
 */
export function Viewport({ core, ui, tool, actions: appActions, onDropFiles, preview, draftLocked, onFrame }: {
  core: EditorCore; ui: Store<UiState>; tool: Tool | null; actions?: Actions;
  onDropFiles?: (files: File[], at: Pt2) => void; // the dropped SVG, PNG and JPEG files; `at`: the drop point in artboard units
  preview?: (kind: PointerKind, p: Pt2) => void;
  draftLocked?: () => boolean;
  onFrame?: (nowMs: number, commands: readonly Command[]) => void;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  const toolRef = useRef(tool);
  const actionsRef = useRef(appActions);
  const dropRef = useRef(onDropFiles);
  const previewRef = useRef(preview);
  const onFrameRef = useRef(onFrame);
  const refreshRef = useRef<() => void>(() => {});
  const cancelActiveRef = useRef<() => void>(() => {});
  useEffect(() => {
    onFrameRef.current = onFrame;
    if (onFrame) refreshRef.current();
  }, [onFrame]);
  useEffect(() => {
    toolRef.current = tool;
    return () => tool?.finish?.(); // on a tool change (the previous tool) and on unmount: no open session is left
  }, [tool]);
  useEffect(() => {
    actionsRef.current = appActions;
    dropRef.current = onDropFiles;
  }, [appActions, onDropFiles]);
  useEffect(() => {
    previewRef.current = preview;
    if (preview) cancelActiveRef.current();
    refreshRef.current();
  }, [preview]);

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return;
    const view = { w: 0, h: 0, dpr: 1 };
    let raf = 0;
    let docDirty = true;
    let rigDirty = true;
    let lastDocRev = -1;
    let hasRig = true;
    let refCache: { url: string; image: HTMLImageElement } | null = null;
    const onionSkins = new OnionSkinRenderer();
    let motionPathCache: { key: string; path: MotionPathInfo | null } | null = null;
    let cmds: Command[] = [];
    let artboard: ArtboardInfo | null = null;
    let bones: BoneInfo[] = [];
    let constraints: ConstraintInfo[] = [];
    // Zoom to fit on mount and after every open, unless a camera is set first (a restored editor view).
    let fitPending = true;
    let generation = core.generation;
    let spaceHeld = false;
    let active: Tool | null = null; // receives the current drag
    let activePointer = -1; // its pointerId
    let last: PointerIn = { x: 0, y: 0, shift: false, alt: false, mod: false, down: false };

    const requestRender = () => {
      raf ||= requestAnimationFrame(frame);
    };
    const replayer = new Replayer(browserHost, requestRender);
    core.invalidateDraw(); // draw lists are deltas: the fresh replayer needs every definition first
    const hand = new HandTool(ui);
    const routed = (): Tool | null => {
      if (previewRef.current) return spaceHeld ? hand : null;
      if (draftLocked?.()) return spaceHeld || ui.get().tool === 'hand' ? hand : null;
      return spaceHeld || ui.get().tool === 'hand' ? hand : toolRef.current;
    };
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
        const docChanged = lastDocRev !== core.docRevision;
        if (docChanged) {
          lastDocRev = core.docRevision;
          rigDirty = true;
          artboard = core.artboard();
        } else if (hasRig) {
          rigDirty = true;
        }
        cmds = decodeNow(core.drawList());
      }
      if (rigDirty) {
        rigDirty = false;
        const rig = !previewRef.current && typeof core.rig === 'function' ? core.rig() : null;
        bones = rig?.bones ?? [];
        constraints = rig?.constraints ?? [];
        hasRig = bones.length > 0 || constraints.length > 0;
      }
      if (fitPending) {
        fitPending = false;
        if (artboard) fit([0, 0, artboard.width, artboard.height]);
      }
      const uiState = ui.get();
      const camera = uiState.camera;
      let referenceImage: { image: HTMLImageElement; opacity: number } | null = null;
      const overlayRef = uiState.referenceOverlay;
      if (overlayRef?.visible && overlayRef.url) {
        if (!refCache || refCache.url !== overlayRef.url) {
          const img = new Image();
          img.onload = requestRender;
          img.src = overlayRef.url;
          refCache = { url: overlayRef.url, image: img };
        }
        referenceImage = { image: refCache.image, opacity: overlayRef.opacity };
      } else if (!overlayRef) {
        refCache = null;
      }
      const viewOpts = uiState.viewOptions;
      let ghosts = undefined;
      if (
        !previewRef.current &&
        viewOpts?.onionSkin &&
        uiState.mode === 'animate' &&
        uiState.animation !== null &&
        artboard &&
        typeof core.drawListAt === 'function' &&
        typeof core.animations === 'function'
      ) {
        const anim = core.animations().find((a) => a.id === uiState.animation);
        if (anim) {
          ghosts = onionSkins.collectGhosts({
            docRevision: core.docRevision,
            animationId: anim.id,
            time: uiState.time,
            duration: anim.duration,
            artboardWidth: artboard.width,
            artboardHeight: artboard.height,
            invalidateDraw: () => core.invalidateDraw(),
            drawListAt: (pose) => core.drawListAt(pose),
          });
        }
      }
      let activeMotionPath: MotionPathInfo | null = null;
      if (
        !previewRef.current &&
        uiState.mode === 'animate' &&
        uiState.animation !== null &&
        uiState.selection.length === 1 &&
        typeof core.motionPath === 'function'
      ) {
        const mpKey = `${core.docRevision}:${uiState.animation}:${uiState.selection[0]}`;
        if (motionPathCache?.key === mpKey) {
          activeMotionPath = motionPathCache.path;
        } else {
          try {
            activeMotionPath = core.motionPath(uiState.animation, uiState.selection[0], 32);
          } catch {
            activeMotionPath = null;
          }
          motionPathCache = { key: mpKey, path: activeMotionPath };
        }
      }
      renderFrame(ctx, {
        width: view.w, height: view.h, dpr: view.dpr, camera, artboard, cmds, replayer,
        onionSkins: ghosts,
        referenceImage,
        overlay: previewRef.current || uiState.tool === 'eyedropper' // it samples this canvas: only artwork may show
          ? undefined
          : (c) => {
              if (viewOpts?.pixelGrid) drawPixelGrid(c, view.w, view.h, camera);
              if (viewOpts?.showBones !== false) drawBones(c, bones, ui.get().selection, camera);
              if (viewOpts?.showConstraints !== false) drawConstraints(c, constraints, ui.get().selection, camera);
              if (activeMotionPath) drawMotionPath(c, activeMotionPath, camera);
              if (!draftLocked?.()) toolRef.current?.overlay?.(c, camera);
              if (viewOpts?.rulers) drawRulers(c, view.w, view.h, camera);
            },
      });
      onFrameRef.current?.(performance.now(), cmds);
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
      return { x: e.clientX - r.left, y: e.clientY - r.top, shift: e.shiftKey, alt: e.altKey, mod: e.metaKey || e.ctrlKey, down: (e.buttons & 1) !== 0, ...('pointerType' in e && e.pointerType === 'pen' && { pressure: e.pressure }) };
    };
    // Overlay changes (hover, marquee) need a frame; the hand only moves the camera, which the store reports.
    const after = (t: Tool | null) => {
      setCursor();
      if (t?.overlay) requestRender();
    };
    const endDrag = (f: (t: Tool) => void) => {
      const t = active;
      active = null;
      if (t) ui.set({ pressed: false });
      try {
        if (t) f(t);
      } finally {
        after(t);
      }
    };
    const cancelDrag = () => endDrag((t) => t.cancel());
    refreshRef.current = () => {
      rigDirty = true;
      setCursor();
      requestRender();
    };
    cancelActiveRef.current = cancelDrag;
    const ac = new AbortController();
    const on = <K extends keyof HTMLElementEventMap>(
      target: HTMLElement | Window, type: K, f: (e: HTMLElementEventMap[K]) => void, passive?: boolean,
    ) => target.addEventListener(type, f as EventListener, { signal: ac.signal, passive });

    const sendPreview = (e: PointerEvent | MouseEvent) => {
      const fn = previewRef.current;
      if (!fn) return false;
      const p = pointer(e);
      const art = toArtboard(ui.get().camera, [p.x, p.y]);
      for (const kind of pointerKinds({
        type: e.type,
        button: e.button,
        isPrimary: 'isPrimary' in e ? Boolean(e.isPrimary) : true,
        pointerType: 'pointerType' in e ? String(e.pointerType) : 'mouse',
      })) fn(kind, art);
      return true;
    };

    // A press or an editing key pauses playback first: no edit keys a moving playhead.
    const pause = () => pausePlayback(ui, () => core.animations());
    on(canvas, 'pointerdown', (e) => {
      if (previewRef.current && !spaceHeld) {
        sendPreview(e);
        return;
      }
      if (e.button !== 0 || !e.isPrimary) return;
      pause();
      if (active) cancelDrag(); // its pointer-up never came
      last = pointer(e);
      active = routed();
      if (!active) return;
      ui.set({ pressed: true });
      activePointer = e.pointerId;
      canvas.setPointerCapture(e.pointerId);
      const t = active;
      try {
        t.down(last);
      } finally {
        after(t);
      }
    });
    on(canvas, 'pointermove', (e) => {
      if (!e.isPrimary) return;
      last = pointer(e);
      if (active) {
        if (draftLocked?.() && active !== hand) return cancelDrag();
        if (!last.down) return cancelDrag(); // the button was released where we could not see it
        try {
          active.move(last);
        } finally {
          after(active);
        }
        return;
      }
      if (sendPreview(e)) return;
      const t = routed();
      try {
        t?.move(last);
      } finally {
        after(t);
      }
    });
    on(canvas, 'pointerup', (e) => {
      if (!e.isPrimary) return;
      last = pointer(e);
      if (!active && sendPreview(e)) return;
      if (draftLocked?.() && active !== hand) return cancelDrag();
      endDrag((t) => t.up(last));
    });
    on(canvas, 'pointerleave', (e) => {
      if (!active) sendPreview(e);
    });
    // Only for the drag's own pointer: a stale capture loss must not cancel a newer drag.
    const ownCancel = (e: PointerEvent) => {
      if (!active) sendPreview(e);
      if (e.pointerId === activePointer) cancelDrag();
    };
    on(canvas, 'pointercancel', ownCancel);
    on(canvas, 'lostpointercapture', (e) => e.pointerId === activePointer && cancelDrag()); // after pointerup nothing is active: a no-op
    on(canvas, 'dblclick', (e) => {
      if (active || previewRef.current) return;
      const t = routed();
      try {
        t?.dblclick?.(pointer(e));
      } finally {
        after(t);
      }
    });
    // Files dragged anywhere: accept the drop, else the browser navigates to the file. On the canvas the pictures
    // are handed over at the artboard point.
    const files = (e: DragEvent) => e.dataTransfer?.types.includes('Files') ?? false;
    const swallow = (e: DragEvent) => void (files(e) && e.preventDefault());
    on(window, 'dragover', swallow);
    on(window, 'drop', swallow);
    on(canvas, 'drop', (e) => {
      if (!files(e) || previewRef.current) return;
      const p = pointer(e);
      const known = [...(e.dataTransfer?.files ?? [])].filter((f) => /\.svg$/i.test(f.name) || f.type === 'image/svg+xml' || isImage(f));
      if (known.length > 0) dropRef.current?.(known, toArtboard(ui.get().camera, [p.x, p.y]));
    });
    // A clipboard event mid-drag would run inside the drag's open transaction: stop it before App's listeners.
    for (const type of ['copy', 'paste']) {
      window.addEventListener(type, (e) => {
        if (!active) return;
        e.stopImmediatePropagation();
        e.preventDefault();
      }, { signal: ac.signal, capture: true });
    }
    on(canvas, 'contextmenu', (e) => e.preventDefault()); // macOS Ctrl+click would swallow the pointer-up
    on(canvas, 'wheel', (e) => {
      e.preventDefault();
      const p = pointer(e);
      ui.set((s) => ({ camera: wheel(s.camera, { deltaX: e.deltaX, deltaY: e.deltaY, deltaMode: e.deltaMode, mod: p.mod, x: p.x, y: p.y }) }));
    }, false);
    on(window, 'keydown', (e) => {
      if (editable(e.target)) return;
      if (e.key === 'Enter' && e.target instanceof Element && e.target.closest('button')) return; // the button's own click
      if (e.code === 'Space' && inspectorButton(e.target)) return;
      if (e.code === 'Space' && e.shiftKey && !e.altKey && !e.metaKey && !e.ctrlKey) {
        e.preventDefault();
        if (!e.repeat && (!active || previewRef.current)) actionsRef.current?.preview?.();
        return;
      }
      if (e.code === 'Space') {
        e.preventDefault();
        spaceHeld = true;
        return setCursor();
      }
      if (previewRef.current) {
        if (e.key === 'Escape') {
          e.preventDefault();
          actionsRef.current?.exitPreview?.();
          return;
        }
        const k = { key: e.key, code: e.code, shift: e.shiftKey, alt: e.altKey, mod: e.metaKey || e.ctrlKey };
        const action = shortcut(k);
        if (action) e.preventDefault();
        const run = action && allowedInPreview(action) ? actions[action] ?? actionsRef.current?.[action] : undefined;
        if (run) {
          run();
          requestRender();
        }
        return;
      }
      const k = { key: e.key, code: e.code, shift: e.shiftKey, alt: e.altKey, mod: e.metaKey || e.ctrlKey };
      if (!keepsPlaying(k)) pause(); // e.g. a nudge
      // The tool first: Esc mid-drag reaches the dragging tool, ⌫ deletes a vertex in path edit mode.
      if (!draftLocked?.() && (active ?? toolRef.current)?.key?.(k)) {
        e.preventDefault();
        return requestRender();
      }
      if (active && k.mod) e.preventDefault(); // mid-drag ⌘V/⌘C/⌘X: no browser clipboard event either
      const action = shortcut(k);
      const run = action && (active ? allowedWhileDragging(action) && actions[action] : actions[action] ?? actionsRef.current?.[action]);
      if (action) e.preventDefault(); // even blocked mid-drag: keep the browser's own ⌘S/⌘O dialogs away
      if (!run) return;
      if (!allowedWhileDragging(action)) toolRef.current?.finish?.(); // e.g. ⌘Z mid-path: commit the path, then undo it
      run();
      requestRender();
    });
    on(window, 'keyup', (e) => {
      if (e.code !== 'Space') return;
      if (!spaceHeld && inspectorButton(e.target)) return;
      e.preventDefault(); // a focused button would click on Space up
      spaceHeld = false;
      setCursor();
    });
    on(window, 'blur', () => {
      spaceHeld = false;
      cancelDrag(); // also refreshes the cursor
    });

    const resize = (w: number, h: number) => {
      [view.w, view.h, view.dpr] = [w, h, window.devicePixelRatio || 1];
      canvas.width = Math.round(view.w * view.dpr);
      canvas.height = Math.round(view.h * view.dpr);
      frame(); // resizing clears the canvas: repaint now, not a frame later
    };
    const observer = new ResizeObserver(([entry]) => resize(entry.contentRect.width, entry.contentRect.height));
    observer.observe(canvas);
    const unwatchDpr = watchDpr(() => resize(view.w, view.h)); // another display or browser zoom: keep the backing store sharp
    let prev = ui.get();
    const unsubUi = ui.subscribe(() => {
      const s = ui.get();
      if (s.camera !== prev.camera) fitPending = false;
      if (
        s.camera !== prev.camera ||
        s.selection !== prev.selection ||
        s.viewOptions !== prev.viewOptions ||
        s.referenceOverlay !== prev.referenceOverlay
      ) requestRender();
      if (s.tool !== prev.tool) {
        setCursor();
        requestRender(); // the new tool's overlay
      }
      prev = s;
    });
    const unsubCore = core.subscribe(() => {
      docDirty = true;
      if (generation !== core.generation) {
        generation = core.generation;
        replayer.clear();
        onionSkins.clear();
        core.invalidateDraw();
        fitPending = true;
      }
      requestRender();
    });
    setCursor();
    return () => {
      if (active) ui.set({ pressed: false });
      cancelAnimationFrame(raf);
      ac.abort();
      observer.disconnect();
      unwatchDpr();
      unsubUi();
      unsubCore();
      active?.cancel();
      refreshRef.current = () => {};
      cancelActiveRef.current = () => {};
      replayer.clear();
      onionSkins.clear();
    };
  }, [core, ui, draftLocked]);

  return <canvas ref={ref} className="viewport" />;
}
