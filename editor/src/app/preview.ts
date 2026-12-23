import { useCallback, useEffect, useMemo, useRef } from 'react';
import type { EditorCore } from '../core/editor-core';
import { EditorError, POINTER, type PlayEvent, type PointerKind, type Pt2 } from '../core/types';
import { useStore, type Store } from '../store/store';
import type { BottomTab, Mode, ToolName, UiState } from '../store/ui';
import type { Edit } from './edit';
import { pruneMachine } from './machine';
import { pruneSelection } from './selection';

export const MAX_LOG = 50;

export interface PreviewSnapshot {
  tool: ToolName;
  selection: number[];
  editing: number | null;
  mode: Mode;
  tab: BottomTab;
}

export interface LiveControls {
  inputs: ReturnType<EditorCore['playInputs']>;
  log: PlayEvent[];
  setBool(name: string, v: boolean): void;
  setNumber(name: string, v: number): void;
  fireTrigger(name: string): void;
  clearLog(): void;
}

export const capturePreview = (s: UiState): PreviewSnapshot => ({
  tool: s.tool,
  selection: s.selection,
  editing: s.editing,
  mode: s.mode,
  tab: s.tab,
});

export function pointerKinds(e: { type: string; button: number; isPrimary: boolean; pointerType: string }): PointerKind[] {
  if (!e.isPrimary) return [];
  switch (e.type) {
    case 'pointerdown': return e.button <= 0 ? [POINTER.down] : [];
    case 'pointerup': return e.pointerType !== 'mouse' ? [POINTER.up, POINTER.leave] : [POINTER.up];
    case 'pointermove': return [POINTER.move];
    case 'pointerleave':
    case 'pointercancel': return [POINTER.leave];
    default: return [];
  }
}

export function appendLog(log: PlayEvent[], events: PlayEvent[]): PlayEvent[] {
  if (events.length === 0) return log;
  return [...log, ...events].slice(-MAX_LOG);
}

export function stepPreview(core: Pick<EditorCore, 'playAdvance' | 'playEvents'>, ui: Store<UiState>, dt: number): void {
  core.playAdvance(dt);
  const events = core.playEvents();
  if (events.length > 0) ui.set((s) => ({ log: appendLog(s.log, events) }));
}

export function startPreview(core: Pick<EditorCore, 'playAdvance' | 'playEvents'>, ui: Store<UiState>, onStopped?: () => void): () => void {
  let raf = 0;
  let prev = 0;
  const tick = (now: number) => {
    const dt = prev === 0 ? 0 : Math.min(0.25, Math.max(0, (now - prev) / 1000));
    prev = now;
    try {
      stepPreview(core, ui, dt);
    } catch (e) {
      if (e instanceof EditorError && e.code === 'notPlaying') {
        onStopped?.();
        return;
      }
      throw e;
    }
    raf = requestAnimationFrame(tick);
  };
  raf = requestAnimationFrame(tick);
  return () => cancelAnimationFrame(raf);
}

export function usePreviewController(
  core: EditorCore,
  ui: Store<UiState>,
  edit: Edit,
  report: (e: unknown) => void,
  revision: number,
) {
  const preview = useStore(ui, (s) => s.preview);
  const log = useStore(ui, (s) => s.log);
  const saved = useRef<PreviewSnapshot | null>(null);

  const exitPreview = useCallback((status?: string) => {
    if (!ui.get().preview && !core.playing) return;
    const snap = saved.current;
    saved.current = null;
    ui.set({ preview: false, log: [], ...(snap ?? {}), ...(status !== undefined ? { status } : {}) });
    core.invalidateDraw();
    core.playStop();
    pruneSelection(ui, core);
    pruneMachine(ui, core.stateMachines());
  }, [core, ui]);

  useEffect(() => (preview ? startPreview(core, ui, () => exitPreview('Preview stopped')) : undefined), [core, ui, preview, exitPreview]);

  /** Plays the document again from the start after it changed; ends the preview when its machine went away. */
  const restartPreview = useCallback(() => {
    const { machine } = ui.get();
    try {
      if (machine === null) throw new EditorError('notStateMachine', 'Preview stopped');
      core.playStart(machine);
    } catch {
      exitPreview('Preview stopped');
    }
  }, [core, ui, exitPreview]);

  const togglePreview = useCallback(() => {
    if (ui.get().preview) return exitPreview();
    const ms = core.stateMachines();
    const id = ms.find((m) => m.id === ui.get().machine)?.id ?? ms[0]?.id;
    if (id === undefined) return;
    edit(() => {});
    const snap = capturePreview(ui.get());
    saved.current = snap;
    ui.set({ preview: true, editing: null, log: [], machine: id, tab: 'stateMachine' });
    try {
      core.playStart(id);
    } catch (e) {
      saved.current = null;
      ui.set({ preview: false, log: [], ...snap, status: e instanceof Error ? e.message : String(e) });
    }
  }, [core, ui, edit, exitPreview]);

  const runPlay = useCallback((f: () => void) => {
    try {
      f();
    } catch (e) {
      if (e instanceof EditorError && e.code === 'notPlaying') exitPreview('Preview stopped');
      else report(e);
    }
  }, [exitPreview, report]);

  const liveInputs = useMemo<LiveControls | undefined>(() => {
    void revision;
    if (!preview || !core.playing) return undefined;
    let inputs: ReturnType<EditorCore['playInputs']>;
    try {
      inputs = core.playInputs();
    } catch {
      return undefined;
    }
    return {
      inputs,
      log,
      setBool: (name, v) => runPlay(() => { core.playSetBool(name, v); stepPreview(core, ui, 0); }),
      setNumber: (name, v) => runPlay(() => { core.playSetNumber(name, v); stepPreview(core, ui, 0); }),
      fireTrigger: (name) => runPlay(() => { core.playFireTrigger(name); stepPreview(core, ui, 0); }),
      clearLog: () => ui.set({ log: [] }),
    };
  }, [preview, core, revision, log, runPlay, ui]);

  const activeStates = useMemo<ReadonlySet<number> | undefined>(() => {
    void revision;
    if (!preview || !core.playing) return undefined;
    try {
      return new Set(core.playCurrentStates().filter((id): id is number => id !== null));
    } catch {
      return undefined;
    }
  }, [preview, core, revision]);

  const layerDebugStates = useMemo(() => {
    void revision;
    if (!preview || !core.playing) return undefined;
    try {
      return core.playLayerDebugStates();
    } catch {
      return undefined;
    }
  }, [preview, core, revision]);

  const onForceState = useCallback((layerIndex: number, stateId: number) => {
    runPlay(() => {
      core.playForceState(layerIndex, stateId);
    });
  }, [core, runPlay]);

  const onPreviewPointer = useCallback((kind: PointerKind, p: Pt2) => {
    runPlay(() => {
      core.playPointer(kind, p[0], p[1]);
      stepPreview(core, ui, 0);
    });
  }, [core, ui, runPlay]);

  return { preview, exitPreview, restartPreview, togglePreview, liveInputs, activeStates, layerDebugStates, onForceState, onPreviewPointer };
}
