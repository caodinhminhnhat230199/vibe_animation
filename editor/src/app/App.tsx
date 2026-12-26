import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type CSSProperties, type ReactNode } from 'react';
import { analyzeReferenceFrame } from '../core/reference-analysis';
import { EditorCore } from '../core/editor-core';
import { commitOpen } from '../core/live';
import { treeIds, type AnimationInfo, type TreeNode } from '../core/types';
import { BottomPanel } from '../panels/BottomPanel';
import { InsertDialogs } from '../panels/InsertDialogs';
import { InspectorTabs } from '../panels/InspectorTabs';
import { AgentSettingsDialog } from '../panels/AgentSettingsDialog';
import { MotionPanel } from '../panels/MotionPanel';
import { RepeatPanel } from '../panels/RepeatPanel';
import { BrushOptions } from '../panels/BrushOptions';
import { WeightOptions } from '../panels/WeightOptions';
import { ShareDialog } from '../panels/ShareDialog';
import { StyleDialog } from '../panels/StyleDialog';
import { STYLE_COLORS } from '../panels/ColorField';
import { colorsOf, myStyle } from '../core/my-style';
import { ShortcutsDialog } from '../panels/ShortcutsDialog';
import { GuideCard, reopenGuide } from '../panels/GuideCard';
import { DesignPanel } from '../panels/DesignPanel';
import { ComponentsPanel } from '../panels/ComponentsPanel';
import { CodeHandoffPanel } from '../panels/CodeHandoffPanel';
import { SmInspector } from '../panels/SmInspector';
import { ViewModelPanel } from '../panels/ViewModelPanel';
import { useStore, type Store } from '../store/store';
import { defaultViewOptions, type InsertDialog, type Mode, type ToolName, type UiState } from '../store/ui';
import { SelectTool } from '../tools/select';
import { BoneTool } from '../tools/bone';
import { BrushTool } from '../tools/brush';
import { WeightTool } from '../tools/weights';
import { canvasColor, EyedropperTool } from '../tools/eyedropper';
import { PenTool } from '../tools/pen';
import { ShapeTool } from '../tools/shape';
import { TextTool } from '../tools/text';
import type { Tool } from '../tools/tool';
import { VertexTool } from '../tools/vertex';
import { Viewport, type Actions } from '../viewport/Viewport';
import { FpsMeter, PerfHud } from '../viewport/PerfHud';
import { pause, stepFrame, togglePlay } from './animate';
import { useAgentDraft } from './agent-draft';
import { arrangeActions } from './arrange';
import { styleActions } from './copy-style';
import { makeEdit, structuralActions, type Edit } from './edit';
import { readHandoff } from './read-handoff';
import { layerActions } from './layer-actions';
import { LeftSidebar } from './LeftSidebar';
import { startPlayback } from './playback';
import { usePreviewController } from './preview';
import { useAgentSettings } from './use-agent-settings';
import { useClipboard } from './use-clipboard';
import { useFiles, useSavedRevision } from './use-files';
import { usePalette } from './use-palette';
import { usePoseSync } from './use-pose-sync';
import { pruneSelection, topmost, watchEditing } from './selection';
import { Toast } from './Toast';
import { Toolbar } from './Toolbar';
import { CommandPalette } from './CommandPalette';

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
  onTemplates?: () => void;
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
  const saved = useSavedRevision(core, ui, docRevision);
  // Document structure queries only re-run on actual document edits (not 60fps pose ticks).
  const tree = useMemo(() => core.tree(), [core, docRevision]);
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
    line: new ShapeTool(core, ui, 'line'),
    arrow: new ShapeTool(core, ui, 'arrow'),
    pen: new PenTool(core, ui),
    brush: new BrushTool(core, ui),
    text: new TextTool(core, ui),
    bone: new BoneTool(core, ui),
    weights: new WeightTool(core, ui),
    eyedropper: new EyedropperTool(core, ui, (at) => canvasColor(document.querySelector<HTMLCanvasElement>('canvas.viewport'), at)),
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
  usePoseSync(core, ui, { exitPreview, restartPreview, agentLocked, agentActive: agent.active, preview });
  const selected = useMemo(() => () => core.animations().find((a) => a.id === ui.get().animation), [core, ui]);
  useEffect(() => (playing ? startPlayback(ui, selected) : undefined), [ui, playing, selected]);
  const toastTimer = useRef(0);
  useEffect(() => () => clearTimeout(toastTimer.current), []);
  const toast = useMemo(() => (text: string) => {
    clearTimeout(toastTimer.current); // a newer toast restarts the 4 s
    ui.set({ toast: text });
    toastTimer.current = window.setTimeout(() => ui.set({ toast: '' }), 4000);
  }, [ui]);
  const { files, importText, importImages, drop } = useFiles(core, ui, { edit, toast, report, cancelDraft, agentLocked, saved });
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
    const arrange = arrangeActions(core, ui, edit);
    return {
      undo: history(() => core.undo()), redo: history(() => core.redo()), ...files,
      toolRect: () => ui.set({ tool: 'rect' }), toolEllipse: () => ui.set({ tool: 'ellipse' }),
      toolLine: () => ui.set({ tool: 'line' }), toolArrow: () => ui.set({ tool: 'arrow' }),
      toolPen: () => ui.set({ tool: 'pen' }), toolText: () => ui.set({ tool: 'text' }), toolBone: () => ui.set({ tool: 'bone' }),
      toolWeights: () => ui.set({ tool: 'weights' }),
      toolBrush: () => ui.set({ tool: 'brush' }),
      toolEyedropper: () => ui.set({ tool: 'eyedropper' }),
      ...structuralActions(core, ui, edit),
      ...arrange,
      ...styleActions(core, ui, edit),
      selectAll: () => { if (!agent.locked()) arrange.selectAll(); },
      ...playback,
      commandPalette: () => setPaletteOpen((v) => !v),
      shortcuts: () => setShortcutsOpen(true),
      play: () => { if (!agent.locked()) playback.play?.(); },
    };
  }, [core, ui, files, edit, selected, report, cancelDraft, agent.locked]);
  /**
   * Entering Animate on a document without animations creates "Animation 1" first, as one undo step (Call 8).
   * A rejected create (its message on the status line) leaves the mode as it was.
   */
  const onMode = useCallback((next: Mode) => {
    if (ui.get().preview) exitPreview(); // Design and Animate sit beside Preview: picking one leaves it
    pause(ui, () => core.animations());
    if (next === 'animate' && core.animations().length === 0 && !agentLocked()) {
      edit(() => {
        const [id] = core.apply([{ op: 'addAnimation', duration: 1 }]);
        ui.set({ animation: id });
      });
      if (core.animations().length === 0) return;
    }
    ui.set({ mode: next });
  }, [core, ui, edit, exitPreview, agentLocked]);

  useClipboard(core, ui, { edit, importText, importImages, report, agentLocked });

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

  const layers = useMemo(() => layerActions(core, ui, edit), [core, ui, edit]);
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
  const [inspectorTab, setInspectorTab] = useState(0);
  const handoffSpec = useMemo(
    () => (inspectorTab === 2 ? readHandoff(core, { fileName, artboardName: tree?.name ?? '', machineId, machines, events }) : null),
    [inspectorTab, core, docRevision, fileName, tree?.name, machineId, machines, events],
  );
  const {
    agentWidth, agentSettings, onModelChange, onApiKeyDraft, onSaveApiKey, onReasoningChange, onRenderReviewChange,
    onQualityModeChange, onAutoApplyChange, onGatewayUrlChange, onResizeStart, onResizeReset, onResetSettings,
  } = useAgentSettings();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [guide, setGuide] = useState(0); // a new key shows a closed guide again
  const [scopedPromptRequested, setScopedPromptRequested] = useState(false);
  const acknowledgeScopedPrompt = useCallback(() => setScopedPromptRequested(false), []);
  const viewOptions = useStore(ui, (s) => s.viewOptions ?? defaultViewOptions);
  const fpsMeter = useMemo(() => new FpsMeter(), []);
  const recordFrame = useMemo(() => fpsMeter.record.bind(fpsMeter), [fpsMeter]);
  useEffect(() => {
    if (!viewOptions.showPerfHud) fpsMeter.reset();
  }, [viewOptions.showPerfHud, fpsMeter]);

  const openAgent = useCallback(() => setInspectorTab(1), []);
  const openSettings = useCallback(() => setSettingsOpen(true), []);
  const [sharing, setSharing] = useState(false);
  // Both would end an open agent draft, so neither is offered while there is one.
  const openShare = useCallback(() => edit(() => setSharing(true)), [edit]);
  const [styling, setStyling] = useState(false);
  const openStyle = useCallback(() => edit(() => setStyling(true)), [edit]);
  const openDialog = useCallback((dialog: InsertDialog) => edit(() => ui.set({ dialog })), [edit, ui]);
  const styleColors = useStore(myStyle, (s) => s.colors);
  const askAi = useCallback(() => {
    setScopedPromptRequested(true);
    setInspectorTab(1);
  }, []);
  const paletteActions = usePalette(core, ui, {
    edit, files, actions, layers, live, preview, hasMachines: machines.length > 0, viewOptions,
    onMode, onPreview: togglePreview, onOpenAgent: openAgent, onAskAiToEditSelection: agent.active ? undefined : askAi, onOpenSettings: openSettings, onShare: agent.active ? undefined : openShare, onTemplates: agent.active ? undefined : project?.onTemplates, onStyle: agent.active ? undefined : openStyle, onInsert: agent.active ? undefined : openDialog,
  });

  return (
    <div
      className={showBottom ? 'app animate' : 'app'}
      style={inspectorTab === 1 && (!preview || agent.draft.phase === 'running') ? ({ '--inspector-w': `${agentWidth}px` } as CSSProperties) : undefined}
    >
      <Toolbar
        ui={ui}
        files={files}
        actions={actions}
        hasSelection={live.length > 0}
        onMode={onMode}
        hasMachines={machines.length > 0}
        onPreview={togglePreview}
        onOpenSettings={() => setSettingsOpen(true)}
        canUndo={core.canUndo}
        canRedo={core.canRedo}
        onUndo={actions.undo}
        onRedo={actions.redo}
        dirty={saved.dirty}
        projectTabs={project?.tabs}
        onNewProject={project?.onNew}
        onCloseProject={project?.onClose}
        onTemplates={agent.active ? undefined : project?.onTemplates}
        onOpenPalette={() => setPaletteOpen(true)}
        onOpenAgent={() => setInspectorTab(1)}
        onShortcuts={() => setShortcutsOpen(true)}
        onStyle={agent.active ? undefined : openStyle}
        onGuide={() => { reopenGuide(); setGuide((n) => n + 1); }}
        onShare={agent.active ? undefined : openShare}
        onInsert={agent.active ? undefined : openDialog}
        onZoomPreset={(preset) => {
          if (preset === 'fit') {
            window.dispatchEvent(new KeyboardEvent('keydown', { key: '1', code: 'Digit1', shiftKey: true, bubbles: true }));
          } else {
            ui.set((s) => ({ camera: { ...s.camera, zoom: preset } }));
          }
        }}
      />
      <LeftSidebar
        core={core} ui={ui} edit={edit} layers={layers} tree={tree} live={live} docRevision={docRevision}
        inert={preview || agent.active}
      />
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
        {!agent.active && <BrushOptions ui={ui} />}
        {!agent.active && <WeightOptions core={core} ui={ui} />}
        <PerfHud core={core} docRevision={docRevision} visible={Boolean(viewOptions.showPerfHud)} frameSource={fpsMeter} />
        {project?.onTemplates && tree?.children.length === 0 && !preview && !agent.active && (
          <button type="button" className="canvas-start" onClick={project.onTemplates}>Start from a template</button>
        )}
        {!preview && (
          <GuideCard
            key={guide} drawn={(tree?.children.length ?? 0) > 0} animated={anims.some((a) => a.properties.length > 0)}
            playing={playing} onShortcuts={() => setShortcutsOpen(true)}
          />
        )}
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
                <DesignPanel core={core} selection={live} revision={playing ? docRevision : revision} edit={edit} keys={keys} onError={report} onSelect={(next) => ui.set({ selection: next })} onPaintWeights={() => edit(() => ui.set({ tool: 'weights' }))} />
              </div>
              {!preview && <MotionPanel core={core} ui={ui} selection={live} revision={docRevision} edit={edit} />}
              {!preview && <RepeatPanel core={core} ui={ui} selection={live} revision={docRevision} edit={edit} />}
              {!preview && <ComponentsPanel core={core} artboardId={tree?.id ?? null} selection={live} revision={docRevision} edit={edit} onSelect={(next) => ui.set({ selection: next })} />}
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
      <datalist id={STYLE_COLORS}>{styleColors.map((c) => <option key={c} value={c.toLowerCase()} />)}</datalist>
      {styling && (
        <StyleDialog
          fileColors={() => colorsOf(core.summary())}
          checkFont={async (font) => {
            const probe = await EditorCore.create(); // not the open file, which would count as changed
            try { probe.apply([{ op: 'addFont', ...font }]); } finally { probe.free(); }
          }}
          onClose={() => setStyling(false)}
        />
      )}
      {shortcutsOpen && <ShortcutsDialog onClose={() => setShortcutsOpen(false)} />}
      <InsertDialogs core={core} ui={ui} edit={edit} />
      {sharing && <ShareDialog core={core} fileName={fileName} onClose={() => setSharing(false)} />}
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
