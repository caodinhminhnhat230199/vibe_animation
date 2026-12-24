import { useEffect, useRef, useState } from 'react';
import type { Phase } from '../core/live';
import { myStyle } from '../core/my-style';
import { useStore } from '../store/store';
import { NumberField } from './NumberField';
import { alphaOf, hexOf, parseHex, toArgb, withHex } from './paint';

/** The id of the `<datalist>` with the colors of the user's style; App renders it. */
export const STYLE_COLORS = 'my-style-colors';

type OnChange = (argb: string, phase: Phase) => void;

/**
 * A '#AARRGGBB' color: a native swatch (picker moves preview, the drag ends on `change`, a blur, or the next press
 * or key anywhere: it commits, or cancels when back at the start color), a hex input (Enter or blur commits, bad
 * text or Esc reverts; `#RRGGBBAA` also sets the alpha) and an alpha field in percent. Hex and swatch edits keep
 * the alpha byte.
 */
export function ColorField({ color, onChange, onCancel }: { color: string; onChange: OnChange; onCancel(): void }) {
  const swatch = useRef<HTMLInputElement>(null);
  const swatches = useStore(myStyle, (s) => s.colors.length > 0);
  // The native listeners outlive renders: read the latest props through a ref.
  const props = useRef({ color, onChange, onCancel });
  props.current = { color, onChange, onCancel };
  const start = useRef<string | null>(null); // the color when the picker drag began

  useEffect(() => {
    if (swatch.current && start.current === null) swatch.current.value = hexOf(color);
  }, [color]);
  useEffect(() => {
    const el = swatch.current;
    if (!el) return;
    // Chromium sends no `change` when the picker is dismissed with Esc or the color ends back at the start, and
    // Safari's color panel is non-modal: any later press or key (seen first, in the capture phase) ends the drag.
    const outside = (on: boolean) => {
      const add = on ? window.addEventListener : window.removeEventListener;
      add('pointerdown', finish, true);
      add('keydown', finish, true);
    };
    const finish = () => {
      const from = start.current;
      if (from === null) return;
      start.current = null;
      outside(false);
      const p = props.current;
      if (el.value === hexOf(from)) p.onCancel(); // no undo step for a round trip
      else p.onChange(withHex(from, el.value), 'commit');
      el.blur(); // as selects do: a focused swatch would keep the shortcuts from the canvas
    };
    // React's onChange fires on `input` for color inputs; the picker's final `change` needs a native listener.
    const input = () => {
      const p = props.current;
      if (start.current === null) {
        start.current = p.color;
        outside(true);
      }
      p.onChange(withHex(start.current, el.value), 'preview');
    };
    const change = () => {
      start.current ??= props.current.color; // a `change` without `input`: compare with the shown color
      finish();
    };
    el.addEventListener('input', input);
    el.addEventListener('change', change);
    el.addEventListener('blur', finish);
    return () => {
      el.removeEventListener('input', input);
      el.removeEventListener('change', change);
      el.removeEventListener('blur', finish);
      if (start.current === null) return;
      start.current = null; // unmounted mid-drag: drop the previews
      outside(false);
      props.current.onCancel();
    };
  }, []);

  return (
    <div className="color-field">
      <input ref={swatch} type="color" list={swatches ? STYLE_COLORS : undefined} aria-label="Color" defaultValue={hexOf(color)} />
      <HexInput color={color} onCommit={(argb) => onChange(argb, 'commit')} />
      <NumberField
        label="Alpha" value={alphaOf(color)} min={0} max={100} suffix="%" onCancel={onCancel}
        onChange={(v, phase) => onChange(toArgb(hexOf(color), v), phase)}
      />
    </div>
  );
}

function HexInput({ color, onCommit }: { color: string; onCommit(argb: string): void }) {
  const [draft, setDraft] = useState<string | null>(null);
  const reverted = useRef(false);
  // As in NumberField: a blur commit targets what the field showed when typing began, not a newly clicked object.
  const latched = useRef<{ color: string; onCommit(argb: string): void } | null>(null);
  const commit = () => {
    const target = latched.current ?? { color, onCommit };
    latched.current = null;
    const hex = draft === null ? null : parseHex(draft);
    setDraft(null);
    const argb = hex && withHex(target.color, hex);
    if (argb && argb !== target.color.toUpperCase()) target.onCommit(argb);
  };
  return (
    <input
      aria-label="Hex"
      value={draft ?? hexOf(color).slice(1).toUpperCase()}
      onFocus={() => {
        reverted.current = false;
        latched.current = { color, onCommit };
      }}
      onChange={(e) => {
        latched.current ??= { color, onCommit };
        setDraft(e.target.value);
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter') commit();
        if (e.key === 'Escape') {
          latched.current = null;
          setDraft(null);
          reverted.current = true;
          e.currentTarget.blur();
        }
      }}
      onBlur={() => (reverted.current ? setDraft(null) : commit())}
    />
  );
}
