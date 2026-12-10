import { useEffect, useRef, useState } from 'react';
import type { Phase } from './live';
import { NumberField } from './NumberField';
import { alphaOf, hexOf, parseHex, toArgb } from './paint';

type OnChange = (argb: string, phase: Phase) => void;

/**
 * A '#AARRGGBB' color: a native swatch (dragging in the picker previews, closing it commits; back at the start
 * color cancels), a hex input (Enter or blur commits, bad text or Esc reverts) and an alpha field in percent.
 */
export function ColorField({ color, onChange, onCancel }: { color: string; onChange: OnChange; onCancel(): void }) {
  const swatch = useRef<HTMLInputElement>(null);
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
    // React's onChange fires on `input` for color inputs; the picker's final `change` needs a native listener.
    const input = () => {
      const p = props.current;
      start.current ??= p.color;
      p.onChange(toArgb(el.value, alphaOf(p.color)), 'preview');
    };
    const change = () => {
      const p = props.current;
      const from = start.current ?? p.color;
      start.current = null;
      if (el.value === hexOf(from)) p.onCancel(); // no undo step for a round trip
      else p.onChange(toArgb(el.value, alphaOf(from)), 'commit');
    };
    el.addEventListener('input', input);
    el.addEventListener('change', change);
    return () => {
      el.removeEventListener('input', input);
      el.removeEventListener('change', change);
      if (start.current !== null) props.current.onCancel(); // unmounted mid-drag
    };
  }, []);

  return (
    <div className="color-field">
      <input ref={swatch} type="color" aria-label="Color" defaultValue={hexOf(color)} />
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
    if (hex && hex !== hexOf(target.color)) target.onCommit(toArgb(hex, alphaOf(target.color)));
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
