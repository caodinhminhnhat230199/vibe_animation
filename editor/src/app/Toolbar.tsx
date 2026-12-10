import { displayName } from '../io/files';
import type { Store } from '../store/store';
import { useStore } from '../store/store';
import type { ToolName, UiState } from '../store/ui';

type Button = { name: ToolName; icon: string; label: string; key: string };
const button = (name: ToolName, icon: string, label: string, key: string): Button => ({ name, icon, label, key });
const SHAPES = [button('select', '▸', 'Move', 'V'), button('rect', '▭', 'Rectangle', 'R'), button('ellipse', '◯', 'Ellipse', 'O')];
const PEN = button('pen', '✒', 'Pen', 'P');
const HAND = button('hand', '✋', 'Hand', 'H');

function ToolButton({ ui, tool, b }: { ui: Store<UiState>; tool: ToolName; b: Button }) {
  const name = `${b.label} (${b.key})`;
  return (
    <button aria-pressed={tool === b.name} aria-label={name} title={name} onClick={() => ui.set({ tool: b.name })}>
      {b.icon} {name}
    </button>
  );
}

export interface FileActions { open(): void; save(): void; export(): void; importSvg(): void }

export function Toolbar({ ui, files }: { ui: Store<UiState>; files: FileActions }) {
  const tool = useStore(ui, (s) => s.tool);
  const fileName = useStore(ui, (s) => s.fileName);
  const status = useStore(ui, (s) => s.status);
  const shape = tool === 'polygon' || tool === 'star';
  return (
    <div className="toolbar">
      {SHAPES.map((b) => <ToolButton key={b.name} ui={ui} tool={tool} b={b} />)}
      {/* No key, as in Figma. Another tool shows Polygon through a hidden option, so picking Polygon is still a change. */}
      <select aria-label="Polygon or star" className={shape ? 'active' : undefined}
        value={shape ? tool : ''} onChange={(e) => {
          ui.set({ tool: e.target.value as ToolName });
          e.currentTarget.blur(); // keys go back to the canvas: shortcuts ignore a focused select
        }}>
        <option value="" hidden>⬠ Polygon</option>
        <option value="polygon">⬠ Polygon</option>
        <option value="star">☆ Star</option>
      </select>
      <ToolButton ui={ui} tool={tool} b={PEN} />
      <ToolButton ui={ui} tool={tool} b={HAND} />
      <span className="file-name">{displayName(fileName)}</span>
      <span className="status">{status}</span>
      <button title="Open (⌘O)" onClick={files.open}>Open</button>
      <button title="Save (⌘S)" onClick={files.save}>Save</button>
      <button title="Export .vbie (⇧⌘E)" onClick={files.export}>Export</button>
      <button title="Import SVG (⇧⌘K)" onClick={files.importSvg}>Import SVG</button>
    </div>
  );
}
