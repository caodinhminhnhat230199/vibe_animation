import './agent-settings.css';
import { useId, useState } from 'react';
import { bytesToBase64 } from '../core/default-font';
import { MAX_COLORS, MAX_NOTES, myStyle, saveStyle, TEMPOS, type StyleFont, type Tempo } from '../core/my-style';
import { useStore } from '../store/store';
import { MAX_FONT_BYTES } from './TextSection';
import { useDialog } from './use-dialog';

/** Edits the user's style. `fileColors` reads the open file's colors; `checkFont` throws when the core refuses a font. */
export function StyleDialog({ fileColors, checkFont, onClose }: {
  fileColors: () => string[]; checkFont: (font: StyleFont) => void | Promise<void>; onClose: () => void;
}) {
  const id = useId();
  const dialog = useDialog(onClose);
  const { colors, font, tempo, notes, forAgent } = useStore(myStyle, (s) => s);
  const [error, setError] = useState('');
  const addFileColors = () => {
    const found = fileColors();
    setError(found.length === 0 ? 'This file has no colors yet.' : '');
    saveStyle({ colors: [...colors, ...found] });
  };
  const pickFont = async (file: File) => {
    try {
      if (file.size > MAX_FONT_BYTES) throw new Error('The font is over 16 MiB.');
      const next = { name: file.name.replace(/\.[^.]+$/, ''), bytes: bytesToBase64(new Uint8Array(await file.arrayBuffer())) };
      await checkFont(next);
      saveStyle({ font: next });
      setError('');
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <div className="ai-settings-backdrop" onPointerDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={dialog} className="ai-settings-dialog style-dialog" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`}>
        <div className="ai-settings-head">
          <div>
            <h2 id={`${id}-title`}>My style</h2>
            <p className="ai-settings-sub">Kept in this browser and used in every file.</p>
          </div>
          <button type="button" className="ai-settings-close" aria-label="Close" autoFocus onClick={onClose}>×</button>
        </div>
        <div className="ai-settings-body">
          {error && <p className="ai-settings-banner" role="alert">{error}</p>}
          <div className="ai-settings-field" role="group" aria-labelledby={`${id}-colors`}>
            <label id={`${id}-colors`}>Colors</label>
            <div className="style-colors">
              {colors.map((color, i) => (
                <span key={i}>
                  <input type="color" aria-label={`Color ${i + 1}`} value={color.toLowerCase()}
                    onChange={(e) => saveStyle({ colors: colors.map((c, at) => (at === i ? e.currentTarget.value : c)) })} />
                  <button type="button" aria-label={`Remove color ${i + 1}`} onClick={() => saveStyle({ colors: colors.filter((_, at) => at !== i) })}>×</button>
                </span>
              ))}
              <button type="button" disabled={colors.length >= MAX_COLORS}
                onClick={() => saveStyle({ colors: [...colors, ['#4C8DFF', '#FFB020', '#22C55E', '#EF4444'].find((c) => !colors.includes(c)) ?? '#808080'] })}>Add color</button>
              <button type="button" disabled={colors.length >= MAX_COLORS} onClick={addFileColors}>Add this file’s colors</button>
            </div>
            <p className="ai-settings-help">They show first in every color picker.</p>
          </div>
          <div className="ai-settings-field">
            <label htmlFor={`${id}-font`}>Font for new text</label>
            <div className="ai-settings-input-row">
              <span className="style-font">{font?.name ?? 'Roboto (default)'}</span>
              {font && <button type="button" onClick={() => saveStyle({ font: null })}>Use default</button>}
              <input id={`${id}-font`} type="file" accept=".ttf,.otf" onChange={(e) => {
                const file = e.currentTarget.files?.[0];
                e.currentTarget.value = '';
                if (file) void pickFont(file);
              }} />
            </div>
            <p className="ai-settings-help">A file that already has a font keeps using it.</p>
          </div>
          <div className="ai-settings-field">
            <label htmlFor={`${id}-tempo`}>Motion</label>
            <select id={`${id}-tempo`} value={tempo ?? ''} onChange={(e) => saveStyle({ tempo: (e.currentTarget.value || null) as Tempo | null })}>
              <option value="">No preference</option>
              {Object.entries(TEMPOS).map(([key, { label }]) => <option key={key} value={key}>{label}</option>)}
            </select>
          </div>
          <div className="ai-settings-field">
            <label htmlFor={`${id}-notes`}>Notes for the AI Agent</label>
            <textarea id={`${id}-notes`} rows={3} maxLength={MAX_NOTES} placeholder="Rounded corners, thick outlines, no gradients"
              value={notes} onChange={(e) => saveStyle({ notes: e.currentTarget.value })} />
          </div>
          <label className="style-agent">
            <input type="checkbox" checked={forAgent} onChange={(e) => saveStyle({ forAgent: e.currentTarget.checked })} />
            Tell the AI Agent about my style
          </label>
        </div>
      </div>
    </div>
  );
}
