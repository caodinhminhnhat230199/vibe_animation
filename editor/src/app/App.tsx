import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type CSSProperties, type PointerEvent as ReactPointerEvent, type ReactNode } from 'react';
import type { AgentModel } from '../core/agent-reference';
import { analyzeReferenceFrame } from '../core/reference-analysis';
import {
  loadAgentSettings,
  resetAgentPreferences,
  saveApiKey,
  saveAutoApply,
  saveGatewayUrl,
  saveModel,
  saveQualityMode,
  saveReasoningEffort,
  saveRenderReview,
  type AgentSettings,
  type ReasoningEffort,
} from '../core/agent-settings';
import type { EditorCore } from '../core/editor-core';
import { commitOpen } from '../core/live';
import { EditorError, treeIds, type AnimationInfo, type Pt2, type TreeNode } from '../core/types';
import { clipText, importMessage, MAX_SVG_BYTES, readClip, TOO_BIG } from '../io/clipboard';
import { exportName, FileTooLarge, isAbort, openFile, saveFile, saveName, SOURCE_TYPES } from '../io/files';
import { FIGMA_TOO_BIG, figmaImportMessage, MAX_FIGMA_BYTES } from '../io/figma';
import { restoreView } from '../io/view';
import { ArtboardBar, AssetsPanel } from '../panels/AssetsPanel';
import { BottomPanel } from '../panels/BottomPanel';
import { InspectorTabs } from '../panels/InspectorTabs';
import { AgentSettingsDialog } from '../panels/AgentSettingsDialog';
import { DesignPanel } from '../panels/DesignPanel';
import { ComponentsPanel } from '../panels/ComponentsPanel';
import { CodeHandoffPanel } from '../panels/CodeHandoffPanel';
import { LayersPanel } from '../panels/LayersPanel';
import { SmInspector } from '../panels/SmInspector';
import { ViewModelPanel } from '../panels/ViewModelPanel';
import { useStore, type Store } from '../store/store';
import { defaultViewOptions, type Mode, type ToolName, type UiState } from '../store/ui';
import { SelectTool } from '../tools/select';
import { BoneTool } from '../tools/bone';
import { PenTool } from '../tools/pen';
import { ShapeTool } from '../tools/shape';
import { TextTool } from '../tools/text';
import type { Tool } from '../tools/tool';
import { VertexTool } from '../tools/vertex';
import { Viewport, type Actions } from '../viewport/Viewport';
import { FpsMeter, PerfHud } from '../viewport/PerfHud';
import { pause, poseOf, pruneAnimation, stepFrame, togglePlay } from './animate';
import { useAgentDraft } from './agent-draft';
import { editable } from './dom';
import { makeEdit, structuralActions, type Edit } from './edit';
import { pruneMachine } from './machine';
import { startPlayback } from './playback';
import { usePreviewController } from './preview';
import { pruneSelection, topmost, watchEditing } from './selection';
import { Toast } from './Toast';
import { Toolbar, type FileActions } from './Toolbar';
import { CommandPalette } from './CommandPalette';
import { buildAlignBatch, buildEditorActions } from './commands';

const WIDTH_STORAGE = 'vbie.ai.panel-width';
const DEFAULT_AGENT_W = 420;
const clampAgentWidth = (w: number) => Math.round(Math.min(680, Math.max(320, w)));
function loadAgentWidth(): number {
  try {
    const raw = Number(localStorage.getItem(WIDTH_STORAGE));
    return Number.isFinite(raw) && raw > 0 ? clampAgentWidth(raw) : DEFAULT_AGENT_W;
  } catch { return DEFAULT_AGENT_W; }
}
function saveAgentWidth(w: number) {
  try { localStorage.setItem(WIDTH_STORAGE, String(w)); } catch { /* ignore */ }
}

/** Selectable ids: the tree without its artboard (not transformable). */
function selectable(core: EditorCore): Set<number> {
  const tree = core.tree();
  const ids = treeIds(tree);
  if (tree) ids.delete(tree.id);
  return ids;
}

/** The selected nodes and everything under them: the timeline shows their keyframe rows. */
function selectedNodes(tree: TreeNode | null, selection: number[]): Set<number> {
  const out = new Set<number>();
  const top = new Set(topmost(tree, selection));
  const walk = (n: TreeNode, under: boolean) => {
    if (under || top.has(n.id)) out.add(n.id);
    n.children.forEach((c) => walk(c, under || top.has(n.id)));
  };
  if (tree) walk(tree, false);
  return out;
}

/** Enter/K play or pause, `,`/`.` step a frame (Call 9); no-ops in Design mode or without an animation. */
function playbackActions(ui: Store<UiState>, selected: () => AnimationInfo | undefined): Actions {
  const animating = (f: (a: AnimationInfo, s: UiState) => void) => () => {
    const s = ui.get();
    const a = s.mode === 'animate' ? selected() : undefined;
    if (a) f(a, s);
  };
  const step = (frames: number) => animating((a, s) => ui.set({ time: stepFrame(s.time, frames, a.duration), playing: false }));
  return {
    play: animating((a) => togglePlay(ui, a)),
    prevFrame: step(-1),
    nextFrame: step(1),
  };
}

/** Hooks a project tab bar into the App: shown in the menu row, with New and Close in the File menu. */
export interface ProjectControls {
  tabs: ReactNode;
  /** The tab's own AI chat (see `chatStorageKey`). */
  chatKey: string;
  onNew: () => void;
  onClose: () => void;
}

export function App({ core, ui, project }: { core: EditorCore; ui: Store<UiState>; project?: ProjectControls }) {
  const tool = useStore(ui, (s) => s.tool);
  const selection = useStore(ui, (s) => s.selection);
  const editing = useStore(ui, (s) => s.editing);
  const mode = useStore(ui, (s) => s.mode);
  const tab = useStore(ui, (s) => s.tab);
  const machineId = useStore(ui, (s) => s.machine);
  const layerId = useStore(ui, (s) => s.layer);
  const graphSel = useStore(ui, (s) => s.graphSel);
  const playing = useStore(ui, (s) => s.playing);
  const animation = useStore(ui, (s) => s.animation);
  const posedTime = useStore(ui, (s) => (s.playing ? -1 : s.time));
  const subscribe = useMemo(() => (l: () => void) => core.subscribe(l), [core]);
  const revision = useSyncExternalStore(subscribe, () => core.revision);
  const docRevision = useSyncExternalStore(subscribe, () => core.docRevision);
  const [openedRevision] = useState(() => core.docRevision);
  useEffect(() => {
    if (ui.get().savedRevision === undefined) ui.set({ savedRevision: openedRevision });
  }, [ui, openedRevision]);
  const savedDocRevision = useStore(ui, (s) => s.savedRevision ?? openedRevision);
  const setSavedDocRevision = useCallback((revision: number) => ui.set({ savedRevision: revision }), [ui]);
  const dirty = docRevision !== savedDocRevision;
  const openingRef = useRef(false);
  useEffect(() => {
    if (!dirty) return;
    const onBeforeUnload = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = '';
    };
    window.addEventListener('beforeunload', onBeforeUnload);
    return () => window.removeEventListener('beforeunload', onBeforeUnload);
  }, [dirty]);
  // Document structure queries only re-run on actual document edits (not 60fps pose ticks).
  const tree = useMemo(() => core.tree(), [core, docRevision]);
  const artboards = useMemo(() => (typeof core.artboards === 'function' ? core.artboards() : []), [core, docRevision]);
  const assets = useMemo(
    () => (typeof core.assets === 'function' ? core.assets() : { swatches: [], fonts: [], images: [] }),
    [core, docRevision],
  );
  const anims = useMemo(() => core.animations(), [core, docRevision]);
  const machines = useMemo(() => core.stateMachines(), [core, docRevision]);
  const events = useMemo(() => core.events(), [core, docRevision]);
  const fileName = useStore(ui, (s) => s.fileName);
  // The design panel's ◆ toggles read the selected animation at the playhead while paused in Animate mode.
  const keys = useMemo(() => {
    const a = mode === 'animate' && !playing ? anims.find((x) => x.id === animation) : undefined;
    return a ? { animation: a, time: posedTime } : null;
  }, [mode, playing, anims, animation, posedTime]);
  // Keyed by the ids, not the tree: the timeline rows (memo) keep one Set while the selected subtree is unchanged.
  const nodeKey = useMemo(() => [...selectedNodes(tree, selection)].join(','), [tree, selection]);
  const nodes = useMemo(() => new Set(nodeKey ? nodeKey.split(',').map(Number) : []), [nodeKey]);
  const live = useMemo(() => {
    const ids = treeIds(tree);
    return selection.filter((id) => ids.has(id)); // undo may have removed some before the prune
  }, [tree, selection]);

  // A fresh clip source per document: pastes bind outside references only within the copied document.
  useEffect(() => core.setClipSource(crypto.randomUUID()), [core]); // the core's initial new document
  useEffect(() => watchEditing(ui), [ui]); // a tool switch or another selection leaves path edit mode
  // The pose follows the UI (Call 8). Every core notification first prunes the UI against the document, in the
  // same call stack: the core drops a pose whose animation went away (undo, open), and no later UI change may set
  // it back. setPose is a no-op when equal, so the nested notifications settle.
  // Any press anywhere pauses first, in the capture phase: a field scrub latches its start value at the paused frame.
  useEffect(() => {
    const ac = new AbortController();
    // The play button toggles from the state before the press, so this pause skips it.
    window.addEventListener('pointerdown', (e) => {
      if (!(e.target instanceof Element && e.target.closest('[data-play]'))) pause(ui, () => core.animations());
    }, { capture: true, signal: ac.signal });
    return () => ac.abort();
  }, [core, ui]);
  // The Viewport runs the hand itself (also under Space).
  const tools = useMemo<Partial<Record<ToolName, Tool>>>(() => ({
    select: new SelectTool(core, ui),
    rect: new ShapeTool(core, ui, 'rect'),
    ellipse: new ShapeTool(core, ui, 'ellipse'),
    polygon: new ShapeTool(core, ui, 'polygon'),
    star: new ShapeTool(core, ui, 'star'),
    pen: new PenTool(core, ui),
    text: new TextTool(core, ui),
    bone: new BoneTool(core, ui),
  }), [core, ui]);
  const vertex = useMemo(() => new VertexTool(core, ui), [core, ui]);
  // Every UI document change outside the canvas tools goes through `edit` (it closes a pen session first).
  const prepareEdit = useMemo(() => makeEdit(ui, () => tools[ui.get().tool]?.finish?.(), () => core.animations()), [core, ui, tools]);
  const agent = useAgentDraft(core, ui, prepareEdit);
  const { cancel: cancelDraft, locked: agentLocked } = agent;
  const edit = useMemo<Edit>(() => (run, own) => { cancelDraft(); prepareEdit(run, own); }, [cancelDraft, prepareEdit]);
  // Errors outside `edit` (a clipboard or drop handler) go to the status line: nothing throws out of an event handler.
  const report = useMemo(() => (e: unknown) => ui.set({ status: e instanceof Error ? e.message : String(e) }), [ui]);
  const { preview, exitPreview, restartPreview, togglePreview, liveInputs, activeStates, layerDebugStates, onForceState, onPreviewPointer } = usePreviewController(
    core, ui, prepareEdit, report, revision,
  );
  useEffect(() => {
    const sync = () => { if (!ui.get().preview) core.setPose(poseOf(ui.get())); };
    let lastDocRev = core.docRevision;
    const unsubUi = ui.subscribe(sync);
    const unsubCore = core.subscribe(() => {
      if (ui.get().preview && !core.playing) {
        // A running agent edits the document under the preview: play the new version.
        if (agentLocked()) restartPreview();
        else exitPreview('Preview stopped');
      }
      if (core.docRevision !== lastDocRev) {
        lastDocRev = core.docRevision;
        pruneAnimation(ui, core.animations(), agentLocked());
        pruneMachine(ui, core.stateMachines());
      }
      sync();
    });
    pruneAnimation(ui, core.animations());
    pruneMachine(ui, core.stateMachines());
    sync();
    return () => {
      unsubUi();
      unsubCore();
    };
  }, [core, ui, exitPreview, restartPreview, agentLocked]);
  // Once a draft or a preview ends, Animate needs an animation again.
  useEffect(() => {
    if (!agent.active && !preview) pruneAnimation(ui, core.animations());
  }, [core, ui, agent.active, preview]);
  const selected = useMemo(() => () => core.animations().find((a) => a.id === ui.get().animation), [core, ui]);
  useEffect(() => (playing ? startPlayback(ui, selected) : undefined), [ui, playing, selected]);
  const toastTimer = useRef(0);
  useEffect(() => () => clearTimeout(toastTimer.current), []);
  const toast = useMemo(() => (text: string) => {
    clearTimeout(toastTimer.current); // a newer toast restarts the 4 s
    ui.set({ toast: text });
    toastTimer.current = window.setTimeout(() => ui.set({ toast: '' }), 4000);
  }, [ui]);
  /** Imports SVG text as one undo step, selects it and reports in a toast; a bad SVG's error goes to the toast too. */
  const importText = useMemo(() => {
    return (svg: string, name: string, at?: Pt2) => edit(() => {
      if (svg.length > MAX_SVG_BYTES) return toast(TOO_BIG); // the core would refuse it after the copy
      try {
        const { id, report } = core.importSvg(svg, name, at);
        ui.set({ selection: [id] });
        toast(importMessage(report));
      } catch (e) {
        if (!(e instanceof EditorError)) throw e;
        toast(e.message);
      }
    });
  }, [core, ui, edit, toast]);
  const importFigmaText = useMemo(() => {
    return (json: string, name: string, at?: Pt2) => edit(() => {
      if (json.length > MAX_FIGMA_BYTES) return toast(FIGMA_TOO_BIG);
      try {
        const { id, report } = core.importFigma(json, name, at);
        ui.set({ selection: [id] });
        toast(figmaImportMessage(report));
      } catch (e) {
        if (!(e instanceof EditorError)) throw e;
        toast(e.message);
      }
    });
  }, [core, ui, edit, toast]);
  const files = useMemo<FileActions>(() => {
    // A cancelled picker is silent; any other failure goes to the status line.
    const guard = (f: () => Promise<void>) => () => edit(() => {
      void f().catch((e: unknown) => isAbort(e) || ui.set({ status: e instanceof Error ? e.message : String(e) }));
    });
    const save = async (choose = false) => {
      pruneSelection(ui, core);
      const s = ui.get();
      const name = saveName(s.fileName);
      const locked = s.locked ?? [];
      const json = core.saveJson({
        version: 1,
        selection: s.selection,
        view: s.camera,
        ...(locked.length > 0 ? { locked } : {}),
      });
      const h = await saveFile(json, name, choose ? undefined : s.fileHandle, undefined, SOURCE_TYPES);
      // As on open: ⌘S only rewrites a source file.
      ui.set({ fileHandle: h?.name.endsWith('.vbie.json') ? h : undefined });
      const saved = h?.name ?? name;
      setSavedDocRevision(core.docRevision);
      ui.set({ fileName: saved, status: `Saved ${saved}` });
    };
    return {
      open: guard(async () => {
        if (openingRef.current) return;
        if (core.docRevision !== savedDocRevision && typeof window.confirm === 'function') {
          let confirmed: boolean | undefined = true;
          try {
            confirmed = window.confirm('You have unsaved changes. Discard them and open another file?');
          } catch {
            confirmed = true;
          }
          if (confirmed === false) return;
        }
        openingRef.current = true;
        try {
          const f = await openFile();
          if (!f) return;
          cancelDraft(); // another draft may have started while the picker was open
          try {
            core.open(f.bytes);
          } catch (e) {
            if (e instanceof EditorError) return ui.set({ status: e.message }); // the document is untouched
            throw e;
          }
          setSavedDocRevision(core.docRevision);
          core.setClipSource(crypto.randomUUID());
          ui.set({ fileHandle: f.name.endsWith('.vbie.json') ? f.handle : undefined }); // ⌘S never writes JSON into a .vbie
          // Without a restored view the viewport zooms to fit (new core generation). The camera must be set
          // synchronously right after core.open: setting it is what cancels the viewport's pending fit.
          const view = restoreView(core.editorBlock(), selectable(core));
          // Ids restart per document: an old key or animation id may name something else now.
          ui.set({
            fileName: f.name, status: '', selection: view?.selection ?? [], locked: view?.locked ?? [], editing: null, keys: [], animation: null,
            machine: null, layer: null, graphSel: null, ...(view && { camera: view.camera }),
          });
          pruneAnimation(ui, core.animations()); // the first animation, or Design mode
          pruneMachine(ui, core.stateMachines());
        } finally {
          openingRef.current = false;
        }
      }),
      save: guard(() => save()),
      saveAs: guard(() => save(true)),
      importSvg: guard(async () => {
        let f;
        try {
          f = await openFile(undefined, 'svg', MAX_SVG_BYTES); // checked before the file is read
        } catch (e) {
          if (e instanceof FileTooLarge) return toast(TOO_BIG);
          throw e;
        }
        if (f) importText(new TextDecoder().decode(f.bytes), f.name.replace(/\.svg$/i, ''));
      }),
      importFigma: guard(async () => {
        let f;
        try {
          f = await openFile(undefined, 'figma', MAX_FIGMA_BYTES);
        } catch (e) {
          if (e instanceof FileTooLarge) return toast(FIGMA_TOO_BIG);
          throw e;
        }
        if (f) importFigmaText(new TextDecoder().decode(f.bytes), f.name.replace(/\.json$/i, ''));
      }),
      importArtwork: (kind) => guard(async () => {
        const generation = core.generation;
        const file = await openFile(undefined, 'raster', 4 * 1024 * 1024);
        if (!file || core.generation !== generation) return;
        edit(() => {
          const name = file.name.replace(/\.(png|jpe?g)$/i, '');
          const result = kind === 'trace'
            ? core.referenceTool('trace_reference', { name }, file.bytes)
            : core.referenceTool('import_reference_parts', { name, regions: [] }, file.bytes);
          if (result.kind !== 'json') return;
          const report = result.value as { id: number; parts?: Array<{ imageId: number }> };
          ui.set({ selection: [report.id] });
          toast(report.parts ? `Imported ${report.parts.length} rigged part(s)` : 'Imported editable paths');
        });
      })(),
      export: guard(async () => {
        const name = exportName(ui.get().fileName);
        const bytes = core.exportBinary() as Uint8Array<ArrayBuffer>; // wasm-bindgen copies into a fresh ArrayBuffer
        const h = await saveFile(bytes, name, undefined);
        ui.set({ status: `Exported ${h?.name ?? name}` });
      }),
    };
  }, [core, ui, edit, importText, importFigmaText, toast, cancelDraft, savedDocRevision, setSavedDocRevision]);
  const actions = useMemo<Actions>(() => {
    // An open LiveEdit (a key drag, a field scrub) is committed first: undo inside its transaction would fail.
    const history = (step: () => boolean) => () => {
      if (ui.get().preview) return;
      try {
        cancelDraft();
        commitOpen();
        step();
      } catch (e) {
        report(e);
      }
      pruneSelection(ui, core);
    };
    const playback = playbackActions(ui, selected);
    return {
      undo: history(() => core.undo()), redo: history(() => core.redo()), ...files,
      toolRect: () => ui.set({ tool: 'rect' }), toolEllipse: () => ui.set({ tool: 'ellipse' }),
      toolPen: () => ui.set({ tool: 'pen' }), toolText: () => ui.set({ tool: 'text' }), toolBone: () => ui.set({ tool: 'bone' }),
      ...structuralActions(core, ui, edit),
      ...playback,
      commandPalette: () => setPaletteOpen((v) => !v),
      play: () => { if (!agent.locked()) playback.play?.(); },
    };
  }, [core, ui, files, edit, selected, report, cancelDraft, agent.locked]);
  /**
   * Entering Animate on a document without animations creates "Animation 1" first, as one undo step (Call 8).
   * A rejected create (its message on the status line) leaves the mode as it was.
   */
  const onMode = (next: Mode) => {
    if (ui.get().preview) exitPreview(); // Design and Animate sit beside Preview: picking one leaves it
    pause(ui, () => core.animations());
    if (next === 'animate' && core.animations().length === 0 && !agent.locked()) {
      edit(() => {
        const [id] = core.apply([{ op: 'addAnimation', duration: 1 }]);
        ui.set({ animation: id });
      });
      if (core.animations().length === 0) return;
    }
    ui.set({ mode: next });
  };

  // ⌘C/⌘V through the DOM clipboard events (Call 22); a focused field keeps the browser's own text copy/paste.
  useEffect(() => {
    const ac = new AbortController();
    window.addEventListener('copy', (e) => {
      // `edit` would discard an open draft, and the text copied then is the chat's.
      if (ui.get().preview || agentLocked() || editable(e.target) || !e.clipboardData) return;
      try {
        edit(() => {
          const s = ui.get();
          const inTimeline = document.activeElement?.closest('.timeline') !== null;
          if (inTimeline && s.mode === 'animate' && s.keys.length > 0) {
            e.clipboardData?.setData('text/plain', clipText(core.copyKeyframes(s.keys)));
            e.preventDefault();
            return;
          }
          pruneSelection(ui, core); // an undo may have removed some
          const ids = topmost(core.tree(), ui.get().selection);
          if (ids.length === 0) return;
          e.clipboardData?.setData('text/plain', clipText(core.copy(ids, s.mode === 'animate')));
          e.preventDefault();
        });
      } catch (err) {
        report(err);
      }
    }, { signal: ac.signal });
    window.addEventListener('paste', (e) => {
      if (ui.get().preview || editable(e.target) || !e.clipboardData) return;
      const clip = readClip(e.clipboardData.getData('text/plain'));
      if (!clip) return; // not ours: ignored
      e.preventDefault();
      try {
        if (clip.kind === 'svg') return importText(clip.svg, 'SVG');
        if (clip.kind === 'keyframes') {
          edit(() => {
            const s = ui.get();
            if (s.mode !== 'animate' || s.animation === null || clip.keyframes.length === 0) return;
            const created = core.apply([{
              op: 'pasteKeyframes',
              animationId: s.animation,
              time: s.time,
              keyframes: clip.keyframes,
            }]);
            if (created.length > 0) ui.set({ keys: created });
          });
          return;
        }
        edit(() => {
          const board = core.artboard();
          if (board) {
            ui.set({
              selection: core.apply([{
                op: 'paste',
                parentId: board.id,
                objects: clip.objects,
                source: clip.source,
                ...(clip.keyframes && { preserveKeyframes: true, keyframes: clip.keyframes }),
              }]),
            });
          }
        });
      } catch (err) {
        report(err);
      }
    }, { signal: ac.signal });
    return () => ac.abort();
  }, [core, ui, edit, importText, report, agentLocked]);
  const drop = (files: File[], at: Pt2) => {
    for (const f of files) {
      if (f.size > MAX_SVG_BYTES) toast(TOO_BIG); // checked before the file is read
      else void f.text().then((svg) => importText(svg, f.name.replace(/\.svg$/i, ''), at)).catch(report);
    }
  };

  const smCtx = useMemo(() => {
    if (mode !== 'animate' || tab !== 'stateMachine' || !graphSel) return null;
    const machine = machines.find((m) => m.id === machineId) ?? machines[0];
    if (!machine) return null;
    const layer = machine.layers.find((l) => l.id === layerId) ?? machine.layers[0];
    if (!layer) return null;
    const ok = graphSel.kind === 'state'
      ? layer.states.some((s) => s.id === graphSel.id)
      : layer.transitions.some((t) => t.id === graphSel.id);
    return ok ? { machine, layer, sel: graphSel } : null;
  }, [mode, tab, machines, machineId, layerId, graphSel]);

  const locked = useStore(ui, (s) => s.locked ?? []);
  const savedOpacity = useRef<Map<number, number>>(new Map());
  const onToggleHidden = (id: number, hidden: boolean) => {
    edit(() => {
      if (hidden) {
        const cur = core.props([id]).opacity?.value;
        if (typeof cur === 'number' && cur > 0) savedOpacity.current.set(id, cur);
        core.apply([{ op: 'set', id, key: 'opacity', value: 0 }]);
      } else {
        const restore = savedOpacity.current.get(id) ?? 1;
        core.apply([{ op: 'set', id, key: 'opacity', value: restore }]);
      }
    });
  };
  const onToggleLock = (id: number, nextLocked: boolean) => {
    const cur = ui.get().locked ?? [];
    const next = nextLocked ? (cur.includes(id) ? cur : [...cur, id]) : cur.filter((x) => x !== id);
    ui.set({ locked: next });
  };
  const onLayerDuplicate = (ids: number[]) => edit(() => {
    const top = topmost(core.tree(), ids);
    if (top.length > 0) ui.set({ selection: core.apply([{ op: 'duplicate', ids: top }]) });
  });
  const onLayerDelete = (ids: number[]) => edit(() => {
    const top = topmost(core.tree(), ids);
    if (top.length === 0) return;
    core.apply(top.map((id) => ({ op: 'delete' as const, id })));
    pruneSelection(ui, core);
  });
  const onLayerGroup = (ids: number[]) => edit(() => {
    const top = topmost(core.tree(), ids);
    if (top.length > 0) ui.set({ selection: core.apply([{ op: 'group', ids: top }]) });
  });
  const onLayerUngroup = (ids: number[]) => edit(() => {
    const top = topmost(core.tree(), ids);
    if (top.length === 0) return;
    core.apply([{ op: 'ungroup', ids: top }]);
    pruneSelection(ui, core);
  });
  const referenceOverlay = useStore(ui, (s) => s.referenceOverlay ?? null);
  const selectedLabels = useMemo(() => {
    if (!tree || selection.length === 0) return [];
    const byId = new Map<number, string>();
    const walk = (n: TreeNode) => {
      byId.set(n.id, n.name || n.type);
      for (const c of n.children) walk(c);
    };
    walk(tree);
    return selection
      .filter((id) => byId.has(id))
      .map((id) => ({ id, name: byId.get(id)! }));
  }, [tree, selection]);
  const onUndoSteps = (steps: number) => {
    edit(() => {
      for (let i = 0; i < steps && core.canUndo; i++) core.undo();
      pruneSelection(ui, core);
    });
  };
  const showBottom = mode === 'animate' || preview;
  const [leftTab, setLeftTab] = useState<'layers' | 'assets'>('layers');
  const [inspectorTab, setInspectorTab] = useState(0);
  const codeTabOpen = inspectorTab === 2;
  const handoffSpec = useMemo(() => {
    if (!codeTabOpen) return null;
    const textRunSet = new Set<string>();
    try {
      for (const node of core.queryNodes({ typeName: 'Text' })) {
        try {
          for (const run of core.text(node.id).runs) {
            if (run.name) textRunSet.add(run.name);
          }
        } catch { /* ignore unreadable text node */ }
      }
    } catch { /* ignore query errors */ }
    const vms = typeof core.viewModels === 'function' ? core.viewModels() : { viewModels: [], bindings: [] };
    return {
      fileName,
      artboardName: tree?.name ?? '',
      machineId,
      machines,
      events,
      textRuns: [...textRunSet].sort(),
      viewModels: vms,
    };
  }, [codeTabOpen, core, docRevision, fileName, tree?.name, machineId, machines, events]);
  const [agentWidth, setAgentWidth] = useState(loadAgentWidth);
  const [agentSettings, setAgentSettings] = useState<AgentSettings>(loadAgentSettings);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [scopedPromptRequested, setScopedPromptRequested] = useState(false);
  const acknowledgeScopedPrompt = useCallback(() => setScopedPromptRequested(false), []);
  const viewOptions = useStore(ui, (s) => s.viewOptions ?? defaultViewOptions);
  const fpsMeter = useMemo(() => new FpsMeter(), []);
  const recordFrame = useMemo(() => fpsMeter.record.bind(fpsMeter), [fpsMeter]);
  useEffect(() => {
    if (!viewOptions.showPerfHud) fpsMeter.reset();
  }, [viewOptions.showPerfHud, fpsMeter]);

  const onModelChange = (model: AgentModel) => {
    saveModel(model);
    setAgentSettings((current) => ({ ...current, model }));
  };
  const onApiKeyDraft = (apiKey: string) => {
    setAgentSettings((current) => ({ ...current, apiKey }));
  };
  const onSaveApiKey = (rawKey: string) => {
    const apiKey = saveApiKey(rawKey);
    setAgentSettings((current) => {
      const nextModel = apiKey && current.model === 'mock' ? 'deepseek-flash' : current.model;
      if (nextModel !== current.model) saveModel(nextModel);
      return { ...current, apiKey, model: nextModel };
    });
    return apiKey;
  };
  const onReasoningChange = (reasoningEffort: ReasoningEffort) => {
    saveReasoningEffort(reasoningEffort);
    setAgentSettings((current) => ({ ...current, reasoningEffort }));
  };
  const onRenderReviewChange = (renderReview: boolean) => {
    saveRenderReview(renderReview);
    setAgentSettings((current) => ({ ...current, renderReview }));
  };
  const onQualityModeChange = (qualityMode: boolean) => {
    saveQualityMode(qualityMode);
    setAgentSettings((current) => ({ ...current, qualityMode }));
  };
  const onAutoApplyChange = (autoApply: boolean) => {
    saveAutoApply(autoApply);
    setAgentSettings((current) => ({ ...current, autoApply }));
  };
  const onGatewayUrlChange = (url: string) => {
    const gatewayUrl = saveGatewayUrl(url);
    setAgentSettings((current) => ({ ...current, gatewayUrl }));
  };
  const onResizeStart = (event: ReactPointerEvent<HTMLDivElement>) => {
    event.preventDefault();
    const handle = event.currentTarget;
    handle.setPointerCapture?.(event.pointerId);
    const move = (e: globalThis.PointerEvent) => setAgentWidth(clampAgentWidth(window.innerWidth - e.clientX));
    const stop = (e: globalThis.PointerEvent) => {
      const next = clampAgentWidth(window.innerWidth - e.clientX);
      setAgentWidth(next);
      saveAgentWidth(next);
      handle.releasePointerCapture?.(e.pointerId);
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', stop);
      handle.removeEventListener('pointercancel', stop);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', stop);
    handle.addEventListener('pointercancel', stop);
  };
  const onResizeReset = () => { setAgentWidth(DEFAULT_AGENT_W); saveAgentWidth(DEFAULT_AGENT_W); };
  const onResetSettings = () => {
    setAgentSettings((current) => resetAgentPreferences(current.apiKey));
    onResizeReset();
  };
  const paletteActions = useMemo(() => {
    const dispatchKey = (code: string, key: string) => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key, code, shiftKey: true, bubbles: true }));
    };
    const effectDefaults: Record<'DropShadow' | 'OuterGlow' | 'LayerBlur', Record<string, number | string | boolean>> = {
      DropShadow: { blurRadius: 8, offsetX: 0, offsetY: 4, spread: 0, effectTint: '#80000000', enabled: true },
      OuterGlow: { blurRadius: 12, spread: 0, effectTint: '#FF00DFFF', enabled: true },
      LayerBlur: { blurRadius: 6, enabled: true },
    };
    return buildEditorActions({
      preview,
      canUndo: core.canUndo,
      canRedo: core.canRedo,
      selection: live,
      hasMachines: machines.length > 0,
      viewOptions,
      onTool: (nextTool) => ui.set({ tool: nextTool }),
      onMode,
      onPreview: togglePreview,
      onUndo: () => actions.undo?.(),
      onRedo: () => actions.redo?.(),
      onOpen: () => files.open(),
      onSave: () => files.save(),
      onExport: () => files.export(),
      onImportSvg: () => files.importSvg(),
      onImportFigma: () => files.importFigma?.(),
      onGroup: () => onLayerGroup(live),
      onUngroup: () => onLayerUngroup(live),
      onDuplicate: () => onLayerDuplicate(live),
      onDelete: () => onLayerDelete(live),
      onAlign: (op) => edit(() => {
        const board = core.artboard();
        const ref: [number, number, number, number] | null = board ? [0, 0, board.width, board.height] : null;
        const cmds = buildAlignBatch(live, (id) => core.bounds([id])?.aabb ?? null, ref, op);
        if (cmds.length > 0) core.apply(cmds);
      }),
      onToggleMask: () => {
        if (live.length !== 1) return;
        const id = live[0];
        edit(() => {
          const cur = core.props([id]).maskMode?.value;
          if (cur && cur !== 'none') {
            core.apply([{ op: 'unset', id, key: 'maskMode' }, { op: 'unset', id, key: 'invert' }]);
          } else {
            core.apply([{ op: 'set', id, key: 'maskMode', value: 'alpha' }]);
          }
        });
      },
      onBooleanOp: (kind) => edit(() => {
        if (live.length < 2) return;
        const created = core.apply([{ op: 'booleanOp', ids: live, kind }]);
        if (created.length > 0) ui.set({ selection: created });
      }),
      onAddEffect: (type) => edit(() => {
        if (live.length !== 1) return;
        core.apply([{ op: 'create', object: { type, parentId: live[0], props: effectDefaults[type] } }]);
      }),
      onToggleView: (key) => {
        const cur = ui.get().viewOptions ?? defaultViewOptions;
        ui.set({ viewOptions: { ...cur, [key]: !cur[key] } });
      },
      onZoom: (preset) => {
        if (preset === 'fit') dispatchKey('Digit1', '1');
        else if (preset === 'selection') dispatchKey('Digit2', '2');
        else dispatchKey('Digit0', '0');
      },
      onOpenAgent: () => setInspectorTab(1),
      onAskAiToEditSelection: agent.active ? undefined : () => {
        setScopedPromptRequested(true);
        setInspectorTab(1);
      },
      onOpenSettings: () => setSettingsOpen(true),
    });
  }, [
    preview,
    agent.active,
    revision,
    core,
    live,
    machines.length,
    viewOptions,
    ui,
    actions,
    files,
    edit,
  ]);

  return (
    <div
      className={showBottom ? 'app animate' : 'app'}
      style={inspectorTab === 1 && (!preview || agent.draft.phase === 'running') ? ({ '--inspector-w': `${agentWidth}px` } as CSSProperties) : undefined}
    >
      <Toolbar
        ui={ui}
        files={files}
        onMode={onMode}
        hasMachines={machines.length > 0}
        onPreview={togglePreview}
        onOpenSettings={() => setSettingsOpen(true)}
        canUndo={core.canUndo}
        canRedo={core.canRedo}
        onUndo={actions.undo}
        onRedo={actions.redo}
        dirty={dirty}
        projectTabs={project?.tabs}
        onNewProject={project?.onNew}
        onCloseProject={project?.onClose}
        onOpenPalette={() => setPaletteOpen(true)}
        onOpenAgent={() => setInspectorTab(1)}
        onZoomPreset={(preset) => {
          if (preset === 'fit') {
            window.dispatchEvent(new KeyboardEvent('keydown', { key: '1', code: 'Digit1', shiftKey: true, bubbles: true }));
          } else {
            ui.set((s) => ({ camera: { ...s.camera, zoom: preset } }));
          }
        }}
      />
      <div className="layers" inert={preview || agent.active || undefined}>
        <div className="sidebar-tabs" role="tablist" aria-label="Sidebar panel">
          <button type="button" role="tab" aria-selected={leftTab === 'layers'} onClick={() => setLeftTab('layers')}>Layers</button>
          <button type="button" role="tab" aria-selected={leftTab === 'assets'} onClick={() => setLeftTab('assets')}>Assets</button>
        </div>
        {artboards.length > 0 && (
          <ArtboardBar
            artboards={artboards}
            onSelectArtboard={(id) => {
              edit(() => {
                core.setActiveArtboard(id);
                ui.set({ selection: [], editing: null, keys: [], graphSel: null });
              });
            }}
            onAddArtboard={(width, height, name) => {
              edit(() => {
                const [id] = core.apply([{ op: 'addArtboard', ...(name ? { name } : {}), width, height }]);
                if (id !== undefined) {
                  core.setActiveArtboard(id);
                  ui.set({ selection: [], editing: null, keys: [], graphSel: null });
                }
              });
            }}
          />
        )}
        {leftTab === 'layers' ? (
          <LayersPanel
            key={core.generation} // a new document starts fully expanded
            tree={tree}
            selection={selection}
            locked={locked}
            onSelect={(ids) => ui.set({ selection: ids.filter((id) => id !== tree?.id), graphSel: null })}
            onRename={(id, value) => edit(() => core.apply([{ op: 'set', id, key: 'name', value }]))}
            onPlace={(ids, target) => edit(() => core.apply([{ op: 'place', ids, ...target }]))}
            onMask={(id, masked) => edit(() => core.apply(masked
              ? [{ op: 'set', id, key: 'maskMode', value: 'alpha' }]
              : [{ op: 'unset', id, key: 'maskMode' }, { op: 'unset', id, key: 'invert' }]))}
            onToggleHidden={onToggleHidden}
            onToggleLock={onToggleLock}
            onDuplicate={onLayerDuplicate}
            onDelete={onLayerDelete}
            onGroup={onLayerGroup}
            onUngroup={onLayerUngroup}
          />
        ) : (
          <AssetsPanel
            assets={assets}
            hasSelection={live.length > 0}
            onUpdateSwatch={(objectIds, nextColor) => {
              edit(() => {
                if (objectIds.length > 0) {
                  core.apply(objectIds.map((id) => ({ op: 'set' as const, id, key: 'color', value: nextColor })));
                }
              });
            }}
            onApplySwatch={(color) => {
              edit(() => {
                const cmds: { op: 'set'; id: number; key: string; value: string }[] = [];
                for (const id of live) {
                  try {
                    const shape = core.shape(id);
                    const solid = shape.fills.find((f) => f.paint?.type === 'SolidColor')?.paint;
                    if (solid) cmds.push({ op: 'set', id: solid.id, key: 'color', value: color });
                  } catch { /* ignore non-shapes */ }
                }
                if (cmds.length > 0) core.apply(cmds);
              });
            }}
            onDeleteAsset={(id) => edit(() => core.apply([{ op: 'delete', id }]))}
          />
        )}
      </div>
      <div
        className={mode === 'animate' ? 'canvas animate' : 'canvas'}
        onPointerDownCapture={() => !ui.get().preview && ui.get().graphSel && ui.set({ graphSel: null })}
      >
        <Viewport
          core={core}
          ui={ui}
          tool={tool === 'select' && editing !== null ? vertex : tools[tool] ?? null}
          actions={{ ...actions, preview: togglePreview, exitPreview: () => exitPreview() }}
          onDropFiles={drop}
          draftLocked={agent.locked}
          preview={preview ? onPreviewPointer : undefined}
          onFrame={viewOptions.showPerfHud ? recordFrame : undefined}
        />
        <PerfHud core={core} docRevision={docRevision} visible={Boolean(viewOptions.showPerfHud)} frameSource={fpsMeter} />
        <Toast ui={ui} />
      </div>
      <InspectorTabs
        preview={preview}
        agent={agent}
        tab={inspectorTab}
        onTabChange={setInspectorTab}
        onResizeStart={onResizeStart}
        onResizeReset={onResizeReset}
        settings={agentSettings}
        settingsOpen={settingsOpen}
        onOpenSettings={() => setSettingsOpen(true)}
        onModelChange={onModelChange}
        onApiKeyDraft={onApiKeyDraft}
        onApiKeyCommit={onSaveApiKey}
        onAutoApplyChange={onAutoApplyChange}
        selectedNodes={selectedLabels}
        describeDocument={() => {
          try {
            const boards = core.artboards();
            const board = boards.find(({ active }) => active) ?? boards[0];
            const layers = (core.tree()?.children ?? []).slice(0, 20).map(({ name }) => name);
            return [board ? `Artboard ${board.width}×${board.height}.` : '',
              layers.length ? `Existing top layers: ${layers.join(', ')}.` : 'The artboard is empty.'].filter(Boolean).join(' ');
          } catch {
            return '';
          }
        }}
        onScopedPrompt={scopedPromptRequested ? acknowledgeScopedPrompt : undefined}
        analyzeReference={(source) => analyzeReferenceFrame(core, { image: '', source })}
        referenceOverlay={referenceOverlay}
        onReferenceOverlayChange={(next) => ui.set({ referenceOverlay: next })}
        onUndoSteps={onUndoSteps}
        chatKey={project?.chatKey}
        inspector={smCtx
          ? <div inert={preview || undefined}><SmInspector core={core} machine={smCtx.machine} layer={smCtx.layer} sel={smCtx.sel} anims={anims} events={events} edit={edit} /></div>
          : (
            <>
              <div inert={preview || undefined}>
                <DesignPanel core={core} selection={live} revision={playing ? docRevision : revision} edit={edit} keys={keys} onError={report} onSelect={(next) => ui.set({ selection: next })} />
              </div>
              {!preview && <ComponentsPanel core={core} artboardId={tree?.id ?? null} selection={live} revision={revision} edit={edit} onSelect={(next) => ui.set({ selection: next })} />}
              <ViewModelPanel core={core} artboardId={tree?.id ?? null} selection={live} revision={playing ? docRevision : revision} edit={edit} preview={preview} />
            </>
          )}
        handoff={handoffSpec ? <CodeHandoffPanel spec={handoffSpec} /> : <CodeHandoffPanel spec={{ fileName, artboardName: tree?.name ?? '', machines, events, textRuns: [], viewModels: { viewModels: [], bindings: [] } }} />}
      />
      <AgentSettingsDialog
        open={settingsOpen}
        disabled={agent.active || preview}
        settings={agentSettings}
        onClose={() => setSettingsOpen(false)}
        onSaveApiKey={onSaveApiKey}
        onModelChange={onModelChange}
        onReasoningChange={onReasoningChange}
        onRenderReviewChange={onRenderReviewChange}
        onQualityModeChange={onQualityModeChange}
        onAutoApplyChange={onAutoApplyChange}
        onGatewayUrlChange={onGatewayUrlChange}
        onReset={onResetSettings}
      />
      {showBottom && (
        <BottomPanel
          core={core}
          ui={ui}
          edit={edit}
          anims={anims}
          machines={machines}
          nodes={agent.active ? undefined : nodes}
          events={events}
          tree={tree}
          preview={preview}
          draftLocked={agent.draft.phase === 'running' && !preview}
          liveInputs={liveInputs}
          activeStates={activeStates}
          layerDebugStates={layerDebugStates}
          onForceState={onForceState}
        />
      )}
      <CommandPalette open={paletteOpen} actions={paletteActions} onClose={() => setPaletteOpen(false)} />
    </div>
  );
}
