import { useMemo, useState } from 'react';
import type { EditorCore } from '../core/editor-core';
import { treeIds, type TreeNode } from '../core/types';
import { ArtboardBar, AssetsPanel } from '../panels/AssetsPanel';
import { LayersPanel } from '../panels/LayersPanel';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import type { Edit } from './edit';
import type { layerActions } from './layer-actions';

/** The left column: artboard picker, then the Layers or the Assets tab. `live`: the selected ids still in the document. */
export function LeftSidebar({ core, ui, edit, layers, tree, live, docRevision, inert }: {
  core: EditorCore; ui: Store<UiState>; edit: Edit; layers: ReturnType<typeof layerActions>;
  tree: TreeNode | null; live: number[]; docRevision: number; inert: boolean;
}) {
  const [leftTab, setLeftTab] = useState<'layers' | 'assets'>('layers');
  const selection = useStore(ui, (s) => s.selection);
  const locked = useStore(ui, (s) => s.locked);
  const artboards = useMemo(() => (typeof core.artboards === 'function' ? core.artboards() : []), [core, docRevision]);
  const assets = useMemo(
    () => (typeof core.assets === 'function' ? core.assets() : { swatches: [], fonts: [], images: [] }),
    [core, docRevision],
  );
  return (
    <div className="layers" inert={inert || undefined}>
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
          onDeleteArtboard={(id) => {
            edit(() => {
              const gone = treeIds(core.tree()); // the bar deletes the open artboard
              core.apply([{ op: 'deleteArtboard', id }]); // the core falls back to the first artboard
              // New layers may take the deleted ids, so no lock stays behind.
              const kept = (ui.get().locked ?? []).filter((layer) => !gone.has(layer));
              ui.set({ selection: [], editing: null, keys: [], graphSel: null, locked: kept });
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
          {...layers}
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
  );
}
