import './agent-settings.css';
import { useId, useState } from 'react';
import type { Action } from '../app/shortcuts';
import { useDialog } from './use-dialog';

/** `action`: the entry of `app/shortcuts.ts` these keys run; without one the canvas or a tool handles them. */
interface Row { label: string; keys: string[]; action?: Action }

export const SHORTCUTS: { title: string; rows: Row[] }[] = [
  { title: 'Tools', rows: [
    { label: 'Move', keys: ['V'], action: 'toolSelect' },
    { label: 'Rectangle', keys: ['R'], action: 'toolRect' },
    { label: 'Ellipse', keys: ['O'], action: 'toolEllipse' },
    { label: 'Line', keys: ['L'], action: 'toolLine' },
    { label: 'Arrow', keys: ['⇧L'], action: 'toolArrow' },
    { label: 'Pen', keys: ['P'], action: 'toolPen' },
    { label: 'Text', keys: ['T'], action: 'toolText' },
    { label: 'Brush', keys: ['⇧P'], action: 'toolBrush' },
    { label: 'Pick a color', keys: ['I'], action: 'toolEyedropper' },
    { label: 'Bone', keys: ['B'], action: 'toolBone' },
    { label: 'Paint weights', keys: ['⇧B'], action: 'toolWeights' },
    { label: 'Hand', keys: ['H'], action: 'toolHand' },
    { label: 'Hand while held', keys: ['Space'] },
  ] },
  { title: 'Edit', rows: [
    { label: 'Undo', keys: ['⌘Z'], action: 'undo' },
    { label: 'Redo', keys: ['⇧⌘Z'], action: 'redo' },
    { label: 'Duplicate', keys: ['⌘D'], action: 'duplicate' },
    { label: 'Copy, cut, paste', keys: ['⌘C', '⌘X', '⌘V'] },
    { label: 'Copy style', keys: ['⌥⌘C'], action: 'copyStyle' },
    { label: 'Paste style', keys: ['⌥⌘V'], action: 'pasteStyle' },
    { label: 'Delete', keys: ['⌫'], action: 'delete' },
    { label: 'Group', keys: ['⌘G'], action: 'group' },
    { label: 'Ungroup', keys: ['⇧⌘G'], action: 'ungroup' },
    { label: 'Select all', keys: ['⌘A'], action: 'selectAll' },
    { label: 'Nudge by 1 or 10', keys: ['Arrows', '⇧ Arrows'] },
    { label: 'Clear the selection', keys: ['Esc'] },
  ] },
  { title: 'Arrange', rows: [
    { label: 'Bring to front', keys: [']'], action: 'bringToFront' },
    { label: 'Bring forward', keys: ['⌘]'], action: 'bringForward' },
    { label: 'Send backward', keys: ['⌘['], action: 'sendBackward' },
    { label: 'Send to back', keys: ['['], action: 'sendToBack' },
    { label: 'Flip horizontal', keys: ['⇧H'], action: 'flipHorizontal' },
    { label: 'Flip vertical', keys: ['⇧V'], action: 'flipVertical' },
  ] },
  { title: 'With the mouse', rows: [
    { label: 'Add to the selection', keys: ['⇧ click'] },
    { label: 'Select the layer inside a group', keys: ['⌘ click'] },
    { label: 'Keep proportions, 45° lines, or one axis while moving', keys: ['⇧ drag'] },
    { label: 'Draw or resize from the center', keys: ['⌥ drag'] },
    { label: 'Move without snapping', keys: ['⌘ drag'] },
    { label: 'Edit the points of a path', keys: ['Double-click'] },
  ] },
  { title: 'Animate', rows: [
    { label: 'Play or pause', keys: ['K', '↵'], action: 'play' },
    { label: 'Previous frame', keys: [','], action: 'prevFrame' },
    { label: 'Next frame', keys: ['.'], action: 'nextFrame' },
    { label: 'Preview the state machine', keys: ['⇧Space'], action: 'preview' },
  ] },
  { title: 'View', rows: [
    { label: 'Zoom to fit', keys: ['⇧1'], action: 'zoomFit' },
    { label: 'Zoom to the selection', keys: ['⇧2'], action: 'zoomSelection' },
    { label: 'Zoom to 100%', keys: ['⇧0'], action: 'zoom100' },
    { label: 'Zoom', keys: ['⌘ scroll'] },
  ] },
  { title: 'File', rows: [
    { label: 'Open', keys: ['⌘O'], action: 'open' },
    { label: 'Save', keys: ['⌘S'], action: 'save' },
    { label: 'Export .vbie', keys: ['⇧⌘E'], action: 'export' },
    { label: 'Import SVG', keys: ['⇧⌘K'], action: 'importSvg' },
    { label: 'Command palette', keys: ['⌘K'], action: 'commandPalette' },
    { label: 'This list', keys: ['?'], action: 'shortcuts' },
  ] },
];

/** Every keyboard shortcut and mouse modifier, with a filter. */
export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  const id = useId();
  const dialog = useDialog(onClose);
  const [query, setQuery] = useState('');
  const q = query.trim().toLowerCase();
  const groups = SHORTCUTS
    .map((g) => ({ ...g, rows: g.rows.filter((r) => `${g.title} ${r.label} ${r.keys.join(' ')}`.toLowerCase().includes(q)) }))
    .filter((g) => g.rows.length > 0);
  return (
    <div className="ai-settings-backdrop" onPointerDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={dialog} className="ai-settings-dialog shortcuts-dialog" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`}>
        <div className="ai-settings-head">
          <h2 id={`${id}-title`}>Keyboard shortcuts</h2>
          <button type="button" className="ai-settings-close" aria-label="Close" onClick={onClose}>×</button>
        </div>
        <div className="ai-settings-body">
          <input type="search" aria-label="Find a shortcut" placeholder="Find a shortcut" autoFocus value={query} onChange={(e) => setQuery(e.target.value)} />
          {groups.length === 0 && <p>No shortcut matches “{query}”.</p>}
          <div className="shortcuts-groups">
            {groups.map((g) => (
              <section key={g.title} aria-label={g.title}>
                <h3>{g.title}</h3>
                <dl>
                  {g.rows.map((r) => (
                    <div key={r.label}>
                      <dt>{r.label}</dt>
                      <dd>{r.keys.map((k) => <kbd key={k}>{k}</kbd>)}</dd>
                    </div>
                  ))}
                </dl>
              </section>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
