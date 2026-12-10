import type { EditorCore } from '../core/editor-core';
import { useStore, type Store } from '../store/store';
import type { ToolName, UiState } from '../store/ui';
import { Viewport } from '../viewport/Viewport';

const TOOLS: { name: ToolName; label: string; key: string }[] = [
  { name: 'select', label: '▸ Move', key: 'V' },
  { name: 'hand', label: '✋ Hand', key: 'H' },
];

export function App({ core, ui }: { core: EditorCore; ui: Store<UiState> }) {
  const tool = useStore(ui, (s) => s.tool);
  const fileName = useStore(ui, (s) => s.fileName);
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
        <Viewport core={core} ui={ui} tool={null} />
      </div>
      <div className="design" />
    </div>
  );
}
