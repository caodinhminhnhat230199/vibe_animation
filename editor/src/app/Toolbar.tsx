import { useEffect, useRef, useState, type ReactNode } from 'react';
import { displayName } from '../io/files';
import type { Store } from '../store/store';
import { useStore } from '../store/store';
import { defaultViewOptions, type InsertDialog, type Mode, type ToolName, type UiState, type ViewOptions } from '../store/ui';
import { RedoIcon, ToolIcon, UndoIcon, ViewIcon } from './icons';
import { ARRANGE, INSERT } from './commands';
import { MenuBar, type Menu } from './MenuBar';
import type { Actions } from '../viewport/Viewport';

type Button = { name: ToolName; label: string; key: string };
const button = (name: ToolName, label: string, key: string): Button => ({ name, label, key });
const SHAPES = [button('select', 'Move', 'V'), button('rect', 'Rectangle', 'R'), button('ellipse', 'Ellipse', 'O')];
const LINE = button('line', 'Line', 'L');
const ARROW = button('arrow', 'Arrow', '⇧L');
const PEN = button('pen', 'Pen', 'P');
const BRUSH = button('brush', 'Brush', '⇧P');
const TEXT = button('text', 'Text', 'T');
const BONE = button('bone', 'Bone', 'B');
const EYEDROPPER = button('eyedropper', 'Pick a color', 'I');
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
  saveAs?(): void;
  importFigma?(): void;
  importImage?(): void;
  importPsd?(): void;
  importArtwork?(kind: 'trace' | 'parts'): void;
}

/** Design | Animate (Call 8, no key). App switches the mode: entering Animate may first create an animation. */
function ModeSwitch({ ui, onMode }: { ui: Store<UiState>; onMode: (mode: Mode) => void }) {
  const mode = useStore(ui, (s) => s.mode);
  const preview = useStore(ui, (s) => s.preview);
  return (
    <div role="group" aria-label="Mode" className="mode">
      {(['design', 'animate'] as const).map((m) => (
        <button key={m} type="button" aria-pressed={!preview && mode === m} onClick={(e) => {
          e.currentTarget.blur(); // Enter plays afterwards instead of clicking the button again
          onMode(m);
        }}>{m === 'design' ? 'Design' : 'Animate'}</button>
      ))}
    </div>
  );
}

const VIEW_ITEMS: [keyof ViewOptions, string][] = [
  ['rulers', 'Rulers'],
  ['pixelGrid', 'Pixel Grid'],
  ['showBones', 'Show Bones'],
  ['showConstraints', 'Show Constraints'],
  ['onionSkin', 'Onion Skin'],
  ['showPerfHud', 'Performance HUD'],
];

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

  const items = VIEW_ITEMS;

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
  actions,
  hasSelection = false,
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
  projectTabs,
  onNewProject,
  onCloseProject,
  onTemplates,
  onOpenPalette,
  onOpenAgent,
  onShortcuts,
  onStyle,
  onGuide,
  onShare,
  onInsert,
}: {
  ui: Store<UiState>;
  files: FileActions;
  /** The shortcut actions, for the entries of the Edit and Arrange menus. */
  actions?: Actions;
  hasSelection?: boolean;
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
  /** Open projects, shown in the menu row; without it the row shows this document's name. */
  projectTabs?: ReactNode;
  onNewProject?: () => void;
  onCloseProject?: () => void;
  onTemplates?: () => void;
  onOpenPalette?: () => void;
  onOpenAgent?: () => void;
  onShortcuts?: () => void;
  onStyle?: () => void;
  onGuide?: () => void;
  /** Opens the dialog that makes a video, GIF or link. */
  onShare?: () => void;
  onInsert?: (dialog: InsertDialog) => void;
}) {
  const tool = useStore(ui, (s) => s.tool);
  const fileName = useStore(ui, (s) => s.fileName);
  const status = useStore(ui, (s) => s.status);
  const preview = useStore(ui, (s) => s.preview);
  const zoom = useStore(ui, (s) => s.camera.zoom);
  const opts = useStore(ui, (s) => s.viewOptions ?? defaultViewOptions);
  const shape = tool === 'polygon' || tool === 'star';
  const zoomPct = Math.round(zoom * 100);
  const zoomTo = (preset: 'fit' | number) => {
    if (onZoomPreset) onZoomPreset(preset);
    else if (preset !== 'fit') ui.set((s) => ({ camera: { ...s.camera, zoom: preset } }));
  };
  const item = (label: string, onSelect: (() => void) | undefined, extra: { shortcut?: string; disabled?: boolean } = {}) =>
    onSelect ? [{ label, onSelect, ...extra }] : [];
  const menus: Menu[] = [
    { label: 'File', items: [
      ...item('New project', onNewProject, { disabled: preview }),
      ...item('New from template…', onTemplates, { disabled: preview }),
      { label: 'Open…', shortcut: '⌘O', onSelect: files.open, disabled: preview },
      'separator',
      { label: 'Save', shortcut: '⌘S', onSelect: files.save, disabled: preview },
      ...item('Save as…', files.saveAs, { disabled: preview }),
      { label: 'Export .vbie…', shortcut: '⇧⌘E', onSelect: files.export, disabled: preview },
      ...item('Share as video or GIF…', onShare, { disabled: preview }),
      ...(onCloseProject ? ['separator' as const, { label: 'Close project', onSelect: onCloseProject }] : []),
    ] },
    { label: 'Edit', items: [
      { label: 'Undo', shortcut: '⌘Z', onSelect: () => onUndo?.(), disabled: !canUndo || !onUndo },
      { label: 'Redo', shortcut: '⇧⌘Z', onSelect: () => onRedo?.(), disabled: !canRedo || !onRedo },
      ...item('Select all', actions?.selectAll, { shortcut: '⌘A', disabled: preview }),
      ...item('Copy style', actions?.copyStyle, { shortcut: '⌥⌘C', disabled: preview || !hasSelection }),
      ...item('Paste style', actions?.pasteStyle, { shortcut: '⌥⌘V', disabled: preview || !hasSelection }),
      ...(onOpenPalette ? ['separator' as const, { label: 'Command palette…', shortcut: '⌘K', onSelect: onOpenPalette }] : []),
      ...item('My style…', onStyle, { disabled: preview }),
    ] },
    ...(actions ? [{ label: 'Arrange', items: ARRANGE.flatMap(({ action, label, shortcut }) =>
      item(label, actions[action], { shortcut, disabled: preview || !hasSelection })) }] : []),
    { label: 'View', items: [
      { label: 'Zoom to fit', shortcut: '⇧1', onSelect: () => zoomTo('fit') },
      ...[0.5, 1, 2, 4].map((z) => ({ label: `Zoom ${z * 100}%`, onSelect: () => zoomTo(z) })),
      'separator',
      ...VIEW_ITEMS.map(([key, label]) => ({
        label, checked: Boolean(opts[key]), onSelect: () => ui.set({ viewOptions: { ...opts, [key]: !opts[key] } }),
      })),
    ] },
    { label: 'Insert', items: [
      ...(onInsert ? [...INSERT.map(({ dialog, label }) => ({ label, onSelect: () => onInsert(dialog), disabled: preview })), 'separator' as const] : []),
      ...item('Import image…', files.importImage, { disabled: preview }),
      { label: 'Import SVG…', shortcut: '⇧⌘K', onSelect: files.importSvg, disabled: preview },
      ...item('Import Figma JSON…', files.importFigma, { disabled: preview }),
      ...item('Import PSD layers…', files.importPsd, { disabled: preview }),
      ...(files.importArtwork ? [
        { label: 'Trace image to vectors…', onSelect: () => files.importArtwork?.('trace'), disabled: preview },
        { label: 'Import rigged image parts…', onSelect: () => files.importArtwork?.('parts'), disabled: preview },
      ] : []),
    ] },
    ...(onOpenAgent || onOpenSettings ? [{ label: 'AI', items: [
      ...item('Open AI Agent', onOpenAgent, { disabled: preview }),
      ...item('AI Settings…', onOpenSettings),
    ] }] : []),
    ...(onShortcuts || onGuide ? [{ label: 'Help', items: [
      ...item('Keyboard shortcuts…', onShortcuts, { shortcut: '?' }),
      ...item('Getting started', onGuide, { disabled: preview }),
    ] }] : []),
  ];

  return (
    <header className="topbar">
      <div className="menubar-row">
        <span className="app-mark" aria-hidden="true">vbie</span>
        <MenuBar menus={menus} />
        {projectTabs ?? (
          <span className="file-name" data-dirty={dirty ? 'true' : undefined}>
            {displayName(fileName)}{dirty ? ' •' : ''}
          </span>
        )}
        <span className="status">{status}</span>
      </div>
      <div className="toolbar">
        <div className="toolbar-group" role="group" aria-label="Tools" inert={preview || undefined}>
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
          <ToolButton ui={ui} tool={tool} b={LINE} />
          <ToolButton ui={ui} tool={tool} b={ARROW} />
          <ToolButton ui={ui} tool={tool} b={PEN} />
          <ToolButton ui={ui} tool={tool} b={BRUSH} />
          <ToolButton ui={ui} tool={tool} b={TEXT} />
          <ToolButton ui={ui} tool={tool} b={BONE} />
          <ToolButton ui={ui} tool={tool} b={EYEDROPPER} />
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
        </div>
        <div className="toolbar-center">
          <ModeSwitch ui={ui} onMode={onMode} />
          <button
            type="button"
            className="tb-preview"
            aria-pressed={preview}
            title="Preview (⇧Space)"
            disabled={!hasMachines && !preview}
            onClick={(e) => {
              e.currentTarget.blur();
              onPreview?.();
            }}
          >Preview</button>
        </div>
        <div className="toolbar-right">
          <select
            aria-label="Zoom level"
            className="tb-zoom"
            value=""
            onChange={(e) => {
              const val = e.currentTarget.value;
              e.currentTarget.blur();
              const z = Number(val);
              if (val === 'fit') zoomTo('fit');
              else if (Number.isFinite(z) && z > 0) zoomTo(z);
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
        </div>
      </div>
    </header>
  );
}
