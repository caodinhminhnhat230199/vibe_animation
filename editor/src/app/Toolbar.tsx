import { useEffect, useRef, useState } from 'react';
import { displayName } from '../io/files';
import type { Store } from '../store/store';
import { useStore } from '../store/store';
import { defaultViewOptions, type Mode, type ToolName, type UiState, type ViewOptions } from '../store/ui';
import { RedoIcon, ToolIcon, UndoIcon, ViewIcon } from './icons';

type Button = { name: ToolName; label: string; key: string };
const button = (name: ToolName, label: string, key: string): Button => ({ name, label, key });
const SHAPES = [button('select', 'Move', 'V'), button('rect', 'Rectangle', 'R'), button('ellipse', 'Ellipse', 'O')];
const PEN = button('pen', 'Pen', 'P');
const TEXT = button('text', 'Text', 'T');
const BONE = button('bone', 'Bone', 'B');
const HAND = button('hand', 'Hand', 'H');

function ToolButton({ ui, tool, b }: { ui: Store<UiState>; tool: ToolName; b: Button }) {
  const name = `${b.label} (${b.key})`;
  return (
    <button
      type="button"
      className="tb-icon"
      aria-pressed={tool === b.name}
      aria-label={name}
      title={name}
      onClick={() => ui.set({ tool: b.name })}
    >
      <ToolIcon name={b.name} />
    </button>
  );
}

export interface FileActions {
  open(): void; save(): void; export(): void; importSvg(): void;
  importFigma?(): void;
  importArtwork?(kind: 'trace' | 'parts'): void;
}

/** Design | Animate (Call 8, no key). App switches the mode: entering Animate may first create an animation. */
function ModeSwitch({ ui, onMode }: { ui: Store<UiState>; onMode: (mode: Mode) => void }) {
  const mode = useStore(ui, (s) => s.mode);
  return (
    <div role="group" aria-label="Mode" className="mode">
      {(['design', 'animate'] as const).map((m) => (
        <button key={m} type="button" aria-pressed={mode === m} onClick={(e) => {
          e.currentTarget.blur(); // Enter plays afterwards instead of clicking the button again
          onMode(m);
        }}>{m === 'design' ? 'Design' : 'Animate'}</button>
      ))}
    </div>
  );
}

function ViewMenu({ ui }: { ui: Store<UiState> }) {
  const opts = useStore(ui, (s) => s.viewOptions ?? defaultViewOptions);
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: PointerEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node | null)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') setOpen(false); };
    window.addEventListener('pointerdown', onDown, true);
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('pointerdown', onDown, true);
      window.removeEventListener('keydown', onKey, true);
    };
  }, [open]);

  const toggle = (key: keyof ViewOptions) => {
    ui.set({ viewOptions: { ...opts, [key]: !opts[key] } });
  };

  const items: [keyof ViewOptions, string][] = [
    ['rulers', 'Rulers'],
    ['pixelGrid', 'Pixel Grid'],
    ['showBones', 'Show Bones'],
    ['showConstraints', 'Show Constraints'],
    ['onionSkin', 'Onion Skin'],
    ['showPerfHud', 'Performance HUD'],
  ];

  return (
    <div className="tb-popover-wrap" ref={ref}>
      <button
        type="button"
        className="tb-icon"
        aria-label="View options"
        aria-expanded={open}
        title="View options"
        onClick={() => setOpen((v) => !v)}
      >
        <ViewIcon />
      </button>
      {open && (
        <div role="menu" aria-label="View options" className="tb-popover">
          {items.map(([key, label]) => (
            <label key={key} className="tb-check">
              <input type="checkbox" checked={Boolean(opts[key])} onChange={() => toggle(key)} />
              <span>{label}</span>
            </label>
          ))}
        </div>
      )}
    </div>
  );
}

export function Toolbar({
  ui,
  files,
  onMode,
  hasMachines = false,
  onPreview,
  onOpenSettings,
  canUndo = false,
  canRedo = false,
  onUndo,
  onRedo,
  onZoomPreset,
  dirty = false,
}: {
  ui: Store<UiState>;
  files: FileActions;
  onMode: (mode: Mode) => void;
  hasMachines?: boolean;
  onPreview?: () => void;
  onOpenSettings?: () => void;
  canUndo?: boolean;
  canRedo?: boolean;
  onUndo?: () => void;
  onRedo?: () => void;
  onZoomPreset?: (preset: 'fit' | number) => void;
  dirty?: boolean;
}) {
  const tool = useStore(ui, (s) => s.tool);
  const fileName = useStore(ui, (s) => s.fileName);
  const status = useStore(ui, (s) => s.status);
  const preview = useStore(ui, (s) => s.preview);
  const zoom = useStore(ui, (s) => s.camera.zoom);
  const shape = tool === 'polygon' || tool === 'star';
  const zoomPct = Math.round(zoom * 100);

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
        {(onUndo || onRedo) && (
          <div className="tb-sep" role="group" aria-label="History">
            <button type="button" className="tb-icon" aria-label="Undo" title="Undo (⌘Z)" disabled={!canUndo} onClick={onUndo}>
              <UndoIcon />
            </button>
            <button type="button" className="tb-icon" aria-label="Redo" title="Redo (⇧⌘Z)" disabled={!canRedo} onClick={onRedo}>
              <RedoIcon />
            </button>
          </div>
        )}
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
      <span className="file-name" data-dirty={dirty ? 'true' : undefined}>
        {displayName(fileName)}{dirty ? ' •' : ''}
      </span>
      <span className="status">{status}</span>
      <select
        aria-label="Zoom level"
        className="tb-zoom"
        value=""
        onChange={(e) => {
          const val = e.currentTarget.value;
          e.currentTarget.blur();
          if (val === 'fit') {
            onZoomPreset?.('fit');
          } else {
            const z = Number(val);
            if (Number.isFinite(z) && z > 0) {
              if (onZoomPreset) onZoomPreset(z);
              else ui.set((s) => ({ camera: { ...s.camera, zoom: z } }));
            }
          }
        }}
      >
        <option value="" hidden>{zoomPct}%</option>
        <option value="fit">Zoom to Fit</option>
        <option value="0.5">50%</option>
        <option value="1">100%</option>
        <option value="2">200%</option>
        <option value="4">400%</option>
      </select>
      <ViewMenu ui={ui} />
      <div className="toolbar-group" inert={preview || undefined}>
        <button type="button" title="Open (⌘O)" onClick={files.open}>Open</button>
        <button type="button" title="Save (⌘S)" onClick={files.save}>Save</button>
        <button type="button" title="Export .vbie (⇧⌘E)" onClick={files.export}>Export</button>
        <button type="button" title="Import SVG (⇧⌘K)" onClick={files.importSvg}>Import SVG</button>
        {files.importFigma && <button type="button" title="Import Figma JSON" onClick={files.importFigma}>Import Figma</button>}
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
