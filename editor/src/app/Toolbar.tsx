import { displayName } from '../io/files';
import type { Store } from '../store/store';
import { useStore } from '../store/store';
import type { Mode, ToolName, UiState } from '../store/ui';

type Button = { name: ToolName; icon: string; label: string; key: string };
const button = (name: ToolName, icon: string, label: string, key: string): Button => ({ name, icon, label, key });
const SHAPES = [button('select', '▸', 'Move', 'V'), button('rect', '▭', 'Rectangle', 'R'), button('ellipse', '◯', 'Ellipse', 'O')];
const PEN = button('pen', '✒', 'Pen', 'P');
const TEXT = button('text', 'T', 'Text', 'T');
const BONE = button('bone', '🦴', 'Bone', 'B');
const HAND = button('hand', '✋', 'Hand', 'H');

function ToolButton({ ui, tool, b }: { ui: Store<UiState>; tool: ToolName; b: Button }) {
  const name = `${b.label} (${b.key})`;
  return (
    <button aria-pressed={tool === b.name} aria-label={name} title={name} onClick={() => ui.set({ tool: b.name })}>
      {b.icon} {name}
    </button>
  );
}

export interface FileActions {
  open(): void; save(): void; export(): void; importSvg(): void;
  importArtwork?(kind: 'trace' | 'parts'): void;
}

/** Design | Animate (Call 8, no key). App switches the mode: entering Animate may first create an animation. */
function ModeSwitch({ ui, onMode }: { ui: Store<UiState>; onMode: (mode: Mode) => void }) {
  const mode = useStore(ui, (s) => s.mode);
  return (
    <div role="group" aria-label="Mode" className="mode">
      {(['design', 'animate'] as const).map((m) => (
        <button key={m} aria-pressed={mode === m} onClick={(e) => {
          e.currentTarget.blur(); // Enter plays afterwards instead of clicking the button again
          onMode(m);
        }}>{m === 'design' ? 'Design' : 'Animate'}</button>
      ))}
    </div>
  );
}

export function Toolbar({ ui, files, onMode, hasMachines = false, onPreview, onOpenSettings }: {
  ui: Store<UiState>; files: FileActions; onMode: (mode: Mode) => void; hasMachines?: boolean; onPreview?: () => void; onOpenSettings?: () => void;
}) {
  const tool = useStore(ui, (s) => s.tool);
  const fileName = useStore(ui, (s) => s.fileName);
  const status = useStore(ui, (s) => s.status);
  const preview = useStore(ui, (s) => s.preview);
  const shape = tool === 'polygon' || tool === 'star';
  return (
    <div className="toolbar">
      <div className="toolbar-group" inert={preview || undefined}>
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
        <ToolButton ui={ui} tool={tool} b={TEXT} />
        <ToolButton ui={ui} tool={tool} b={BONE} />
        <ToolButton ui={ui} tool={tool} b={HAND} />
        <ModeSwitch ui={ui} onMode={onMode} />
      </div>
      <button
        type="button"
        aria-pressed={preview}
        title="Preview (⇧Space)"
        disabled={!hasMachines && !preview}
        onClick={(e) => {
          e.currentTarget.blur();
          onPreview?.();
        }}
      >Preview</button>
      <span className="file-name">{displayName(fileName)}</span>
      <span className="status">{status}</span>
      <div className="toolbar-group" inert={preview || undefined}>
        <button title="Open (⌘O)" onClick={files.open}>Open</button>
        <button title="Save (⌘S)" onClick={files.save}>Save</button>
        <button title="Export .vbie (⇧⌘E)" onClick={files.export}>Export</button>
        <button title="Import SVG (⇧⌘K)" onClick={files.importSvg}>Import SVG</button>
        {files.importArtwork && <select aria-label="Import artwork" value="" onChange={(event) => {
          const kind = event.currentTarget.value;
          event.currentTarget.blur();
          if (kind === 'trace' || kind === 'parts') files.importArtwork?.(kind);
        }}>
          <option value="">Import artwork</option>
          <option value="trace">Trace image to vectors</option>
          <option value="parts">Import rigged image parts</option>
        </select>}
        {onOpenSettings && <button type="button" title="AI Settings" onClick={onOpenSettings}>AI Settings</button>}
      </div>
    </div>
  );
}
