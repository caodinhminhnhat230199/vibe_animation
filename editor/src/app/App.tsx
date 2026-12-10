import { useMemo } from 'react';
import type { EditorCore } from '../core/editor-core';
import { useStore, type Store } from '../store/store';
import type { ToolName, UiState } from '../store/ui';
import { SelectTool } from '../tools/select';
import { Viewport, type Actions } from '../viewport/Viewport';
import { pruneSelection } from './selection';

const TOOLS: { name: ToolName; label: string; key: string }[] = [
  { name: 'select', label: '▸ Move', key: 'V' },
  { name: 'hand', label: '✋ Hand', key: 'H' },
];

export function App({ core, ui }: { core: EditorCore; ui: Store<UiState> }) {
  const tool = useStore(ui, (s) => s.tool);
  const fileName = useStore(ui, (s) => s.fileName);
  const select = useMemo(() => new SelectTool(core, ui), [core, ui]);
  const actions = useMemo<Actions>(() => {
    const history = (step: () => boolean) => () => {
      step();
      pruneSelection(ui, core);
    };
    return { undo: history(() => core.undo()), redo: history(() => core.redo()) };
  }, [core, ui]);
  return (
    <div className="app">
      <div className="toolbar">
        {TOOLS.map((t) => (
          <button key={t.name} aria-pressed={tool === t.name} title={`${t.label} (${t.key})`} onClick={() => ui.set({ tool: t.name })}>
            {t.label} ({t.key})
          </button>
        ))}
        <span className="file-name">{fileName}</span>
      </div>
      <div className="layers" />
      <div className="canvas">
        <Viewport core={core} ui={ui} tool={tool === 'select' ? select : null} actions={actions} />
      </div>
      <div className="design" />
    </div>
  );
}
