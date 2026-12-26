import { useMemo } from 'react';
import type { EditorCore } from '../core/editor-core';
import type { Store } from '../store/store';
import { defaultViewOptions, type InsertDialog, type Mode, type UiState, type ViewOptions } from '../store/ui';
import type { Actions } from '../viewport/Viewport';
import { buildAlignBatch, buildEditorActions, type EditorAction } from './commands';
import type { Edit } from './edit';
import type { layerActions } from './layer-actions';
import type { FileActions } from './Toolbar';

const EFFECT_DEFAULTS: Record<'DropShadow' | 'OuterGlow' | 'LayerBlur', Record<string, number | string | boolean>> = {
  DropShadow: { blurRadius: 8, offsetX: 0, offsetY: 4, spread: 0, effectTint: '#80000000', enabled: true },
  OuterGlow: { blurRadius: 12, spread: 0, effectTint: '#FF00DFFF', enabled: true },
  LayerBlur: { blurRadius: 6, enabled: true },
};

interface PaletteContext {
  edit: Edit;
  files: FileActions;
  actions: Actions;
  layers: ReturnType<typeof layerActions>;
  live: number[];
  preview: boolean;
  hasMachines: boolean;
  viewOptions: ViewOptions;
  onMode: (mode: Mode) => void;
  onPreview: () => void;
  onOpenAgent: () => void;
  onAskAiToEditSelection?: () => void;
  onOpenSettings: () => void;
  onStyle?: () => void;
  onShare?: () => void;
  onTemplates?: () => void;
  onInsert?: (dialog: InsertDialog) => void;
}

/** The command palette's entries for the current selection and document. */
export function usePalette(core: EditorCore, ui: Store<UiState>, {
  edit, files, actions, layers, live, preview, hasMachines, viewOptions,
  onMode, onPreview, onOpenAgent, onAskAiToEditSelection, onOpenSettings, onShare, onTemplates, onStyle, onInsert,
}: PaletteContext): EditorAction[] {
  const { canUndo, canRedo } = core; // a commit changes these without a new revision
  return useMemo(() => {
    const dispatchKey = (code: string, key: string) => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key, code, shiftKey: true, bubbles: true }));
    };
    return buildEditorActions({
      preview,
      canUndo,
      canRedo,
      selection: live,
      hasMachines,
      viewOptions,
      onTool: (nextTool) => ui.set({ tool: nextTool }),
      onMode,
      onPreview,
      onUndo: () => actions.undo?.(),
      onRedo: () => actions.redo?.(),
      onOpen: () => files.open(),
      onSave: () => files.save(),
      onExport: () => files.export(),
      onShare,
      onTemplates,
      onImportSvg: () => files.importSvg(),
      onImportFigma: () => files.importFigma?.(),
      onImportImage: () => files.importImage?.(),
      onImportPsd: () => files.importPsd?.(),
      onGroup: () => layers.onGroup(live),
      onUngroup: () => layers.onUngroup(live),
      onDuplicate: () => layers.onDuplicate(live),
      onDelete: () => layers.onDelete(live),
      onAction: (action) => actions[action]?.(),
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
        core.apply([{ op: 'create', object: { type, parentId: live[0], props: EFFECT_DEFAULTS[type] } }]);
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
      onOpenAgent,
      onAskAiToEditSelection,
      onOpenSettings,
      onStyle,
      onInsert,
    });
  }, [
    core, ui, edit, files, actions, layers, live, canUndo, canRedo, preview, hasMachines, viewOptions,
    onMode, onPreview, onOpenAgent, onAskAiToEditSelection, onOpenSettings, onShare, onTemplates, onStyle, onInsert,
  ]);
}
