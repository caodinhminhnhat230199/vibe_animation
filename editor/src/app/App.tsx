import { useEffect, useMemo, useRef, useSyncExternalStore } from 'react';
import type { EditorCore } from '../core/editor-core';
import { EditorError, treeIds, type Command, type TreeNode } from '../core/types';
import { exportName, isAbort, openFile, saveFile, saveName, SOURCE_TYPES } from '../io/files';
import { restoreView } from '../io/view';
import { DesignPanel } from '../panels/DesignPanel';
import { LayersPanel } from '../panels/LayersPanel';
import { useStore, type Store } from '../store/store';
import type { ToolName, UiState } from '../store/ui';
import { SelectTool } from '../tools/select';
import { PenTool } from '../tools/pen';
import { ShapeTool } from '../tools/shape';
import type { Tool } from '../tools/tool';
import { VertexTool } from '../tools/vertex';
import { Viewport, type Actions } from '../viewport/Viewport';
import { pruneSelection, topmost, watchEditing } from './selection';
import { Toolbar, type FileActions } from './Toolbar';

/** Selectable ids: the tree without its artboard (not transformable). */
/** The node `id` in `tree`, or null. */
function find(tree: TreeNode | null, id: number): TreeNode | null {
  if (!tree) return null;
  if (tree.id === id) return tree;
  for (const c of tree.children) {
    const hit = find(c, id);
    if (hit) return hit;
  }
  return null;
}

function selectable(core: EditorCore): Set<number> {
  const tree = core.tree();
  const ids = treeIds(tree);
  if (tree) ids.delete(tree.id);
  return ids;
}

export function App({ core, ui }: { core: EditorCore; ui: Store<UiState> }) {
  const tool = useStore(ui, (s) => s.tool);
  const selection = useStore(ui, (s) => s.selection);
  const editing = useStore(ui, (s) => s.editing);
  const subscribe = useMemo(() => (l: () => void) => core.subscribe(l), [core]);
  const revision = useSyncExternalStore(subscribe, () => core.revision);
  // ponytail: tree and bounds re-queried per revision (twice per drag move); cache in the core if large files lag.
  const tree = useMemo(() => core.tree(), [core, revision]); // revision: re-query on every document change
  const bounds = useMemo(() => {
    const ids = treeIds(tree);
    const live = selection.filter((id) => ids.has(id)); // undo may have removed some before the prune
    return live.length > 0 ? core.bounds(live) : null;
  }, [core, tree, selection]);

  // A fresh clip source per document: pastes bind outside references only within the copied document.
  useEffect(() => core.setClipSource(crypto.randomUUID()), [core]); // the core's initial new document
  useEffect(() => watchEditing(ui), [ui]); // a tool switch or another selection leaves path edit mode
  const handle = useRef<FileSystemFileHandle | undefined>(undefined);
  // The Viewport runs the hand itself (also under Space).
  const tools = useMemo<Partial<Record<ToolName, Tool>>>(() => ({
    select: new SelectTool(core, ui),
    rect: new ShapeTool(core, ui, 'rect'),
    ellipse: new ShapeTool(core, ui, 'ellipse'),
    polygon: new ShapeTool(core, ui, 'polygon'),
    star: new ShapeTool(core, ui, 'star'),
    pen: new PenTool(core, ui),
  }), [core, ui]);
  const vertex = useMemo(() => new VertexTool(core, ui), [core, ui]);
  const files = useMemo<FileActions>(() => {
    // A cancelled picker is silent; any other failure goes to the status line.
    const guard = (f: () => Promise<void>) => () => {
      tools[ui.get().tool]?.finish?.(); // toolbar buttons bypass the Viewport: close a pen session as a shortcut would
      void f().catch((e: unknown) => isAbort(e) || ui.set({ status: e instanceof Error ? e.message : String(e) }));
    };
    return {
      open: guard(async () => {
        const f = await openFile();
        if (!f) return;
        try {
          core.open(f.bytes);
        } catch (e) {
          if (e instanceof EditorError) return ui.set({ status: e.message }); // the document is untouched
          throw e;
        }
        core.setClipSource(crypto.randomUUID());
        handle.current = f.name.endsWith('.vbie.json') ? f.handle : undefined; // ⌘S never writes JSON into a .vbie
        // Without a restored view the viewport zooms to fit (new core generation). The camera must be set
        // synchronously right after core.open: setting it is what cancels the viewport's pending fit.
        const view = restoreView(core.editorBlock(), selectable(core));
        ui.set({ fileName: f.name, status: '', selection: view?.selection ?? [], editing: null, ...(view && { camera: view.camera }) });
      }),
      save: guard(async () => {
        pruneSelection(ui, core);
        const s = ui.get();
        const name = saveName(s.fileName);
        const json = core.saveJson({ version: 1, selection: s.selection, view: s.camera });
        const h = await saveFile(json, name, handle.current, undefined, SOURCE_TYPES);
        handle.current = h?.name.endsWith('.vbie.json') ? h : undefined; // as on open: ⌘S only rewrites a source file
        const saved = h?.name ?? name;
        ui.set({ fileName: saved, status: `Saved ${saved}` });
      }),
      export: guard(async () => {
        const name = exportName(ui.get().fileName);
        const bytes = core.exportBinary() as Uint8Array<ArrayBuffer>; // wasm-bindgen copies into a fresh ArrayBuffer
        const h = await saveFile(bytes, name, undefined);
        ui.set({ status: `Exported ${h?.name ?? name}` });
      }),
    };
  }, [core, ui, tools]);
  const actions = useMemo<Actions>(() => {
    const history = (step: () => boolean) => () => {
      step();
      pruneSelection(ui, core);
    };
    // Structural actions take the selection without ids nested under other selected ids; an empty one is a no-op.
    const structural = (f: (ids: number[], tree: TreeNode | null) => number[]) => () => {
      const tree = core.tree();
      const ids = topmost(tree, ui.get().selection);
      if (ids.length > 0) ui.set({ selection: f(ids, tree) });
    };
    return {
      undo: history(() => core.undo()), redo: history(() => core.redo()), ...files,
      toolRect: () => ui.set({ tool: 'rect' }), toolEllipse: () => ui.set({ tool: 'ellipse' }),
      toolPen: () => ui.set({ tool: 'pen' }),
      group: structural((ids) => core.apply([{ op: 'group', ids }])),
      ungroup: structural((ids, tree) => {
        // The groups' children (read before they move) replace the groups; other ids stay selected.
        const next = ids.flatMap((id) => {
          const n = find(tree, id);
          return n?.type === 'Group' ? n.children.map((c) => c.id) : [id];
        });
        core.apply([{ op: 'ungroup', ids }]);
        return next;
      }),
      duplicate: structural((ids) => core.apply([{ op: 'duplicate', ids }])),
      delete: structural((ids) => {
        core.apply(ids.map((id): Command => ({ op: 'delete', id })));
        return [];
      }),
    };
  }, [core, ui, files]);

  return (
    <div className="app">
      <Toolbar ui={ui} files={files} />
      <div className="layers">
        <LayersPanel
          tree={tree}
          selection={selection}
          onSelect={(ids) => ui.set({ selection: ids.filter((id) => id !== tree?.id) })}
          onRename={(id, value) => core.apply([{ op: 'set', id, key: 'name', value }])}
          onPlace={(ids, target) => core.apply([{ op: 'place', ids, ...target }])}
        />
      </div>
      <div className="canvas">
        <Viewport core={core} ui={ui} tool={tool === 'select' && editing !== null ? vertex : tools[tool] ?? null} actions={actions} />
      </div>
      <div className="design">
        <DesignPanel bounds={bounds} />
      </div>
    </div>
  );
}
