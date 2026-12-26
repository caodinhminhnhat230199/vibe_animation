import type { BooleanKind, Command, Rect } from '../core/types';
import { alignCommands, type AlignOp } from '../panels/align';
import type { InsertDialog, Mode, ToolName, ViewOptions } from '../store/ui';
import type { Action } from './shortcuts';

/** The dialogs of the Insert menu, also in the palette. */
export const INSERT: { dialog: InsertDialog; label: string; keywords: string[] }[] = [
  { dialog: 'icons', label: 'Icons and shapes…', keywords: ['library', 'symbol', 'heart', 'arrow', 'star'] },
  { dialog: 'pixels', label: 'Pixel art…', keywords: ['sprite', 'grid', '8-bit'] },
  { dialog: 'rig', label: 'Rig a picture…', keywords: ['character', 'bones', 'puppet', 'cut out', 'parts'] },
];

/** The Arrange menu, also in the palette: each acts on the selection. */
export const ARRANGE: { action: Action; label: string; shortcut: string }[] = [
  { action: 'bringToFront', label: 'Bring to front', shortcut: ']' },
  { action: 'bringForward', label: 'Bring forward', shortcut: '⌘]' },
  { action: 'sendBackward', label: 'Send backward', shortcut: '⌘[' },
  { action: 'sendToBack', label: 'Send to back', shortcut: '[' },
  { action: 'flipHorizontal', label: 'Flip horizontal', shortcut: '⇧H' },
  { action: 'flipVertical', label: 'Flip vertical', shortcut: '⇧V' },
];

export interface EditorAction {
  id: string;
  label: string;
  category: string;
  shortcut?: string;
  keywords?: string[];
  enabled: boolean;
  run: () => void;
}

export interface CommandContext {
  preview: boolean;
  canUndo: boolean;
  canRedo: boolean;
  selection: number[];
  hasMachines: boolean;
  viewOptions: ViewOptions;
  onTool: (tool: ToolName) => void;
  onMode: (mode: Mode) => void;
  onPreview: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onOpen: () => void;
  onSave: () => void;
  onExport: () => void;
  onShare?: () => void;
  onTemplates?: () => void;
  onImportSvg: () => void;
  onImportFigma?: () => void;
  onImportImage?: () => void;
  onImportPsd?: () => void;
  onGroup: () => void;
  onUngroup: () => void;
  onDuplicate: () => void;
  onDelete: () => void;
  /** Runs the shortcut action of an entry that has no callback of its own. */
  onAction: (action: Action) => void;
  onAlign: (op: AlignOp) => void;
  onToggleMask: () => void;
  onBooleanOp: (kind: BooleanKind) => void;
  onAddEffect: (type: 'DropShadow' | 'OuterGlow' | 'LayerBlur') => void;
  onToggleView: (key: keyof ViewOptions) => void;
  onZoom: (preset: 'fit' | 1 | 'selection') => void;
  onOpenAgent: () => void;
  onAskAiToEditSelection?: () => void;
  onOpenSettings: () => void;
  onStyle?: () => void;
  onInsert?: (dialog: InsertDialog) => void;
}

function scoreText(q: string, text: string): number {
  const hay = text.toLowerCase();
  if (!hay) return -1;
  if (hay === q) return 120;
  if (hay.startsWith(q)) return 100 - Math.min(20, hay.length - q.length);
  const idx = hay.indexOf(q);
  if (idx >= 0) return 80 - Math.min(20, idx);
  let qi = 0;
  let streak = 0;
  let maxStreak = 0;
  let span = 0;
  let first = -1;
  for (let i = 0; i < hay.length && qi < q.length; i++) {
    if (hay[i] === q[qi]) {
      if (first === -1) first = i;
      span = i - first + 1;
      streak++;
      if (streak > maxStreak) maxStreak = streak;
      qi++;
    } else {
      streak = 0;
    }
  }
  if (qi < q.length) return -1;
  return 20 + maxStreak * 5 - Math.min(18, span - q.length);
}

/** Case-insensitive fuzzy match: exact/prefix > substring > ordered subsequence. */
export function fuzzyMatch(query: string, action: EditorAction): { matched: boolean; score: number } {
  const q = query.trim().toLowerCase();
  if (!q) return { matched: true, score: 0 };
  let best = scoreText(q, action.label);
  const catScore = scoreText(q, action.category);
  if (catScore >= 0) best = Math.max(best, catScore - 15);
  const combined = `${action.category} ${action.label}`;
  const combScore = scoreText(q, combined);
  if (combScore >= 0) best = Math.max(best, combScore - 10);
  if (action.keywords) {
    for (const kw of action.keywords) {
      const kwScore = scoreText(q, kw);
      if (kwScore >= 0) best = Math.max(best, kwScore - 8);
    }
  }
  return { matched: best >= 0, score: best >= 0 ? best : 0 };
}

/** Filters and ranks actions by fuzzy score, then enabled before disabled, keeping original order on ties. */
export function filterActions(actions: readonly EditorAction[], query: string): EditorAction[] {
  const ranked: { action: EditorAction; score: number; index: number }[] = [];
  for (let i = 0; i < actions.length; i++) {
    const action = actions[i];
    const m = fuzzyMatch(query, action);
    if (m.matched) ranked.push({ action, score: m.score, index: i });
  }
  ranked.sort((a, b) => {
    if (b.score !== a.score) return b.score - a.score;
    if (a.action.enabled !== b.action.enabled) return a.action.enabled ? -1 : 1;
    return a.index - b.index;
  });
  return ranked.map((r) => r.action);
}

/** Helper used by App to compute alignment/distribution commands for current selection boxes. */
export function buildAlignBatch(
  ids: readonly number[],
  boundsOf: (id: number) => Rect | null,
  artboardRect: Rect | null,
  op: AlignOp,
): Command[] {
  const boxes = ids.flatMap((id) => {
    const aabb = boundsOf(id);
    return aabb ? [{ id, aabb }] : [];
  });
  return alignCommands(boxes, artboardRect, op);
}

/** Builds the contextual action list shown in the Command Palette (⌘K). */
export function buildEditorActions(ctx: CommandContext): EditorAction[] {
  const canEdit = !ctx.preview;
  const hasSel = ctx.selection.length > 0;
  const hasOne = ctx.selection.length === 1;
  const hasTwo = ctx.selection.length >= 2;
  const hasThree = ctx.selection.length >= 3;

  const tools: [ToolName, string, string?][] = [
    ['select', 'Move', 'V'],
    ['rect', 'Rectangle', 'R'],
    ['ellipse', 'Ellipse', 'O'],
    ['polygon', 'Polygon'],
    ['star', 'Star'],
    ['line', 'Line', 'L'],
    ['arrow', 'Arrow', '⇧L'],
    ['pen', 'Pen', 'P'],
    ['brush', 'Brush', '⇧P'],
    ['text', 'Text', 'T'],
    ['eyedropper', 'Pick a Color', 'I'],
    ['bone', 'Bone', 'B'],
    ['weights', 'Paint weights', '⇧B'],
    ['hand', 'Hand', 'H'],
  ];

  const alignments: [AlignOp, string][] = [
    ['left', 'Align Left'],
    ['centerH', 'Align Horizontal Center'],
    ['right', 'Align Right'],
    ['top', 'Align Top'],
    ['centerV', 'Align Vertical Center'],
    ['bottom', 'Align Bottom'],
  ];

  const booleans: [BooleanKind, string][] = [
    ['union', 'Boolean Union'],
    ['subtract', 'Boolean Subtract'],
    ['intersect', 'Boolean Intersect'],
    ['exclude', 'Boolean Exclude'],
  ];

  const effects: ['DropShadow' | 'OuterGlow' | 'LayerBlur', string][] = [
    ['DropShadow', 'Add Drop Shadow'],
    ['OuterGlow', 'Add Outer Glow'],
    ['LayerBlur', 'Add Layer Blur'],
  ];

  const actions: EditorAction[] = [
    ...tools.map(([tool, label, shortcut]) => ({
      id: `tool.${tool}`,
      label: `Tool: ${label}`,
      category: 'Tools',
      shortcut,
      keywords: [tool, label.toLowerCase()],
      enabled: canEdit,
      run: () => ctx.onTool(tool),
    })),
    { id: 'history.undo', label: 'Undo', category: 'History', shortcut: '⌘Z', enabled: canEdit && ctx.canUndo, run: ctx.onUndo },
    { id: 'history.redo', label: 'Redo', category: 'History', shortcut: '⇧⌘Z', enabled: canEdit && ctx.canRedo, run: ctx.onRedo },
    ...(ctx.onTemplates
      ? [{ id: 'file.templates', label: 'New from Template', category: 'File', keywords: ['start', 'example', 'gallery', 'button', 'loading', 'mascot'], enabled: canEdit, run: ctx.onTemplates }]
      : []),
    { id: 'file.open', label: 'Open File', category: 'File', shortcut: '⌘O', enabled: canEdit, run: ctx.onOpen },
    { id: 'file.save', label: 'Save File', category: 'File', shortcut: '⌘S', enabled: canEdit, run: ctx.onSave },
    { id: 'file.export', label: 'Export .vbie', category: 'File', shortcut: '⇧⌘E', enabled: canEdit, run: ctx.onExport },
    ...(ctx.onShare
      ? [{ id: 'file.share', label: 'Share as Video, GIF or Link', category: 'File', keywords: ['mp4', 'gif', 'link', 'preview', 'export'], enabled: canEdit, run: ctx.onShare }]
      : []),
    { id: 'file.importSvg', label: 'Import SVG', category: 'File', shortcut: '⇧⌘K', enabled: canEdit, run: ctx.onImportSvg },
    ...(ctx.onImportImage
      ? [{ id: 'file.importImage', label: 'Import Image', category: 'File', keywords: ['png', 'jpg', 'photo', 'picture'], enabled: canEdit, run: ctx.onImportImage }]
      : []),
    ...(ctx.onInsert ? INSERT.map(({ dialog, label, keywords }) => ({
      id: `insert.${dialog}`, label, category: 'Insert', keywords, enabled: canEdit, run: () => ctx.onInsert?.(dialog),
    })) : []),
    ...(ctx.onImportFigma
      ? [{ id: 'file.importFigma', label: 'Import Figma JSON', category: 'File', keywords: ['figma', 'json', 'import'], enabled: canEdit, run: ctx.onImportFigma }]
      : []),
    ...(ctx.onImportPsd
      ? [{ id: 'file.importPsd', label: 'Import PSD Layers', category: 'File', keywords: ['psd', 'photoshop', 'layers', 'import'], enabled: canEdit, run: ctx.onImportPsd }]
      : []),
    { id: 'struct.group', label: 'Group Selection', category: 'Structure', shortcut: '⌘G', enabled: canEdit && hasSel, run: ctx.onGroup },
    { id: 'struct.ungroup', label: 'Ungroup Selection', category: 'Structure', shortcut: '⇧⌘G', enabled: canEdit && hasSel, run: ctx.onUngroup },
    { id: 'struct.duplicate', label: 'Duplicate Selection', category: 'Structure', shortcut: '⌘D', enabled: canEdit && hasSel, run: ctx.onDuplicate },
    { id: 'struct.delete', label: 'Delete Selection', category: 'Structure', shortcut: '⌫', enabled: canEdit && hasSel, run: ctx.onDelete },
    { id: 'edit.selectAll', label: 'Select All', category: 'Edit', shortcut: '⌘A', enabled: canEdit, run: () => ctx.onAction('selectAll') },
    { id: 'edit.copyStyle', label: 'Copy Style', category: 'Edit', shortcut: '⌥⌘C', keywords: ['fill', 'stroke', 'effects'], enabled: canEdit && hasSel, run: () => ctx.onAction('copyStyle') },
    { id: 'edit.pasteStyle', label: 'Paste Style', category: 'Edit', shortcut: '⌥⌘V', keywords: ['fill', 'stroke', 'effects'], enabled: canEdit && hasSel, run: () => ctx.onAction('pasteStyle') },
    ...ARRANGE.map(({ action, label, shortcut }) => ({
      id: `arrange.${action}`, label, category: 'Arrange', shortcut, keywords: ['order', 'layer', 'mirror'],
      enabled: canEdit && hasSel, run: () => ctx.onAction(action),
    })),
    ...alignments.map(([op, label]) => ({
      id: `align.${op}`,
      label,
      category: 'Align',
      enabled: canEdit && hasTwo,
      run: () => ctx.onAlign(op),
    })),
    { id: 'align.distributeH', label: 'Distribute Horizontally', category: 'Align', enabled: canEdit && hasThree, run: () => ctx.onAlign('distributeH') },
    { id: 'align.distributeV', label: 'Distribute Vertically', category: 'Align', enabled: canEdit && hasThree, run: () => ctx.onAlign('distributeV') },
    { id: 'mask.toggle', label: 'Toggle Alpha Mask', category: 'Mask', keywords: ['clip', 'alpha'], enabled: canEdit && hasOne, run: ctx.onToggleMask },
    ...booleans.map(([kind, label]) => ({
      id: `bool.${kind}`,
      label,
      category: 'Boolean',
      keywords: ['path', 'boolean', kind],
      enabled: canEdit && hasTwo,
      run: () => ctx.onBooleanOp(kind),
    })),
    ...effects.map(([type, label]) => ({
      id: `effect.${type}`,
      label,
      category: 'Effects',
      keywords: ['effect', type.toLowerCase()],
      enabled: canEdit && hasOne,
      run: () => ctx.onAddEffect(type),
    })),
    { id: 'view.rulers', label: `${ctx.viewOptions.rulers ? 'Hide' : 'Show'} Rulers`, category: 'View', enabled: true, run: () => ctx.onToggleView('rulers') },
    { id: 'view.pixelGrid', label: `${ctx.viewOptions.pixelGrid ? 'Hide' : 'Show'} Pixel Grid`, category: 'View', enabled: true, run: () => ctx.onToggleView('pixelGrid') },
    { id: 'view.bones', label: `${ctx.viewOptions.showBones ? 'Hide' : 'Show'} Bones`, category: 'View', enabled: true, run: () => ctx.onToggleView('showBones') },
    { id: 'view.constraints', label: `${ctx.viewOptions.showConstraints ? 'Hide' : 'Show'} Constraints`, category: 'View', enabled: true, run: () => ctx.onToggleView('showConstraints') },
    { id: 'view.onionSkin', label: `${ctx.viewOptions.onionSkin ? 'Hide' : 'Show'} Onion Skin`, category: 'View', enabled: true, run: () => ctx.onToggleView('onionSkin') },
    { id: 'view.perfHud', label: `${ctx.viewOptions.showPerfHud ? 'Hide' : 'Show'} Performance HUD`, category: 'View', keywords: ['fps', 'budget', 'metrics', 'perf'], enabled: true, run: () => ctx.onToggleView('showPerfHud') },
    { id: 'view.zoomFit', label: 'Zoom to Fit', category: 'View', shortcut: '⇧1', enabled: true, run: () => ctx.onZoom('fit') },
    { id: 'view.zoom100', label: 'Zoom 100%', category: 'View', shortcut: '⇧0', enabled: true, run: () => ctx.onZoom(1) },
    { id: 'view.zoomSelection', label: 'Zoom to Selection', category: 'View', shortcut: '⇧2', enabled: true, run: () => ctx.onZoom('selection') },
    { id: 'mode.design', label: 'Switch to Design Mode', category: 'Mode', enabled: canEdit, run: () => ctx.onMode('design') },
    { id: 'mode.animate', label: 'Switch to Animate Mode', category: 'Mode', enabled: canEdit, run: () => ctx.onMode('animate') },
    { id: 'mode.preview', label: ctx.preview ? 'Exit Preview' : 'Enter Preview', category: 'Mode', shortcut: '⇧Space', enabled: ctx.hasMachines || ctx.preview, run: ctx.onPreview },
    { id: 'ai.panel', label: 'Open AI Agent Panel', category: 'AI Agent', keywords: ['agent', 'prompt'], enabled: canEdit, run: ctx.onOpenAgent },
    ...(ctx.onAskAiToEditSelection ? [{
      id: 'ai.editSelection', label: 'Ask AI to edit selection', category: 'AI Agent',
      keywords: ['prompt', 'scope', 'selected layers'], enabled: canEdit && ctx.selection.length > 0,
      run: ctx.onAskAiToEditSelection,
    }] : []),
    ...(ctx.onStyle ? [{ id: 'edit.style', label: 'My Style', category: 'Edit', keywords: ['brand', 'colors', 'palette', 'font', 'theme'], enabled: canEdit, run: ctx.onStyle }] : []),
    { id: 'ai.settings', label: 'Open AI Settings', category: 'AI Agent', keywords: ['model', 'key', 'provider'], enabled: canEdit, run: ctx.onOpenSettings },
  ];

  return actions;
}
