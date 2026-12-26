import './agent-settings.css';
import './drawing-dialogs.css';
import { useId, useState } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { myStyle } from '../core/my-style';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { findIcons, type Icon } from './icon-library';
import { useDialog } from './use-dialog';

/** Ready-made icons and shapes; one press places one in the middle of the artboard as editable paths. */
export function IconDialog({ core, ui, edit, onClose }: { core: EditorCore; ui: Store<UiState>; edit: Edit; onClose: () => void }) {
  const id = useId();
  const dialog = useDialog(onClose);
  const brand = useStore(myStyle, (s) => s.colors[0]);
  const [query, setQuery] = useState('');
  const [color, setColor] = useState(brand ?? '#1a1a1a');
  const [error, setError] = useState('');
  const found = findIcons(query);
  const insert = (icon: Icon) => edit(() => {
    const board = core.artboard();
    if (!board) return;
    const size = Math.min(10_000, Math.max(1, Math.round(Math.min(board.width, board.height) / 4)));
    try {
      const made = core.callTool('place_icon', { name: icon.name, at: [board.width / 2, board.height / 2], size, color });
      if (made.kind !== 'json') return;
      ui.set({ selection: [(made.value as { id: number }).id], tool: 'select' });
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  });
  return (
    <div className="ai-settings-backdrop" onPointerDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={dialog} className="ai-settings-dialog icon-dialog" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`}>
        <div className="ai-settings-head">
          <h2 id={`${id}-title`}>Icons and shapes</h2>
          <button type="button" className="ai-settings-close" aria-label="Close" onClick={onClose}>×</button>
        </div>
        <div className="ai-settings-body">
          <div className="draw-row">
            <input autoFocus type="text" className="icon-search" aria-label="Search icons" placeholder="Search" value={query} onChange={(e) => setQuery(e.currentTarget.value)} />
            <label>Color <input type="color" aria-label="Icon color" value={color} onChange={(e) => setColor(e.currentTarget.value)} /></label>
          </div>
          {[...new Set(found.map((i) => i.group))].map((group) => (
            <section key={group} aria-label={group}>
              <h3 className="template-group">{group}</h3>
              <div className="icon-grid">
                {found.filter((i) => i.group === group).map((icon) => (
                  <button key={icon.name} type="button" title={icon.name} aria-label={icon.name} onClick={() => insert(icon)}>
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d={icon.d} {...(icon.kind === 'solid' ? { fill: 'currentColor' } : { fill: 'none', stroke: 'currentColor', strokeWidth: 1.75, strokeLinecap: 'round', strokeLinejoin: 'round' })} />
                    </svg>
                  </button>
                ))}
              </div>
            </section>
          ))}
          {found.length === 0 && <p className="ai-settings-help">No icon matches “{query}”.</p>}
          {error && <p className="share-notice" role="alert" data-bad>{error}</p>}
        </div>
      </div>
    </div>
  );
}
