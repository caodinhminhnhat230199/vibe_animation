import { displayName } from '../io/files';
import type { Store } from '../store/store';
import { useStore } from '../store/store';
import type { ToolName, UiState } from '../store/ui';

const TOOLS: { name: ToolName; label: string; key: string }[] = [
  { name: 'select', label: '▸ Move', key: 'V' },
  { name: 'hand', label: '✋ Hand', key: 'H' },
];

export interface FileActions { open(): void; save(): void; export(): void }

export function Toolbar({ ui, files }: { ui: Store<UiState>; files: FileActions }) {
  const tool = useStore(ui, (s) => s.tool);
  const fileName = useStore(ui, (s) => s.fileName);
  const status = useStore(ui, (s) => s.status);
  return (
    <div className="toolbar">
      {TOOLS.map((t) => (
        <button key={t.name} aria-pressed={tool === t.name} title={`${t.label} (${t.key})`} onClick={() => ui.set({ tool: t.name })}>
          {t.label} ({t.key})
        </button>
      ))}
      <span className="file-name">{displayName(fileName)}</span>
      <span className="status">{status}</span>
      <button title="Open (⌘O)" onClick={files.open}>Open</button>
      <button title="Save (⌘S)" onClick={files.save}>Save</button>
      <button title="Export .vbie (⇧⌘E)" onClick={files.export}>Export</button>
    </div>
  );
}
