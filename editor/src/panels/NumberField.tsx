import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { fmt } from './design';
import type { Phase } from './live';

interface Scrub { pointer: number; x0: number; start: number; last: number | null; stop: () => void }

/**
 * A numeric field: type and press Enter (or leave) to commit, Esc to revert. Dragging the label scrubs the value
 * (`step` per px, ×10 with ⇧) as previews, committed on release; pointer-cancel or Esc calls `onCancel`.
 */
export function NumberField({ label, value, onChange, onCancel, step = 1, min = -Infinity, max = Infinity, suffix = '' }: {
  label: string; value: number | null; onChange(v: number, phase: Phase): void; onCancel(): void;
  step?: number; min?: number; max?: number; suffix?: string;
}) {
  const [draft, setDraft] = useState<string | null>(null); // null: show the value
  const reverted = useRef(false);
  const scrub = useRef<Scrub | null>(null);
  const clamp = (v: number) => Math.min(max, Math.max(min, v));

  const end = (): Scrub | null => {
    const s = scrub.current;
    scrub.current = null;
    s?.stop();
    return s;
  };
  const cancel = () => {
    if (end()) onCancel();
  };
  // Unmounted mid-scrub: drop the key trap and roll back (callers pass an onCancel that stays valid).
  useEffect(() => cancel, []); // mount/unmount only

  const commitDraft = () => {
    const text = draft;
    setDraft(null);
    const v = text === null ? NaN : parseFloat(text);
    if (Number.isFinite(v)) onChange(clamp(v), 'commit');
  };
  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') commitDraft();
    if (e.key === 'Escape') {
      setDraft(null);
      reverted.current = true;
      e.currentTarget.blur();
    }
  };

  const down = (e: PointerEvent<HTMLSpanElement>) => {
    if (e.button !== 0 || scrub.current) return;
    e.preventDefault(); // no text selection, the input keeps or loses focus as before
    const el = e.currentTarget;
    el.setPointerCapture?.(e.pointerId);
    // While scrubbing every key is ours: Esc cancels, the rest must not reach shortcuts (⌘Z mid-transaction).
    const key = (k: globalThis.KeyboardEvent) => {
      k.stopPropagation();
      k.preventDefault();
      if (k.key === 'Escape') cancel();
    };
    window.addEventListener('keydown', key, true);
    const stop = () => {
      window.removeEventListener('keydown', key, true);
      if (el.hasPointerCapture?.(e.pointerId)) el.releasePointerCapture(e.pointerId);
    };
    scrub.current = { pointer: e.pointerId, x0: e.clientX, start: value ?? 0, last: null, stop };
  };
  const move = (e: PointerEvent<HTMLSpanElement>) => {
    const s = scrub.current;
    if (!s || s.pointer !== e.pointerId) return;
    s.last = clamp(s.start + (e.clientX - s.x0) * step * (e.shiftKey ? 10 : 1));
    onChange(s.last, 'preview');
  };
  const up = (e: PointerEvent<HTMLSpanElement>) => {
    if (scrub.current?.pointer !== e.pointerId) return;
    const last = end()?.last;
    if (last != null) onChange(last, 'commit');
  };

  return (
    <div className="field">
      <span
        style={{ cursor: 'ew-resize' }}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={cancel}
        onLostPointerCapture={cancel}
      >
        {label}
      </span>
      <input
        aria-label={label}
        placeholder={value === null ? 'Mixed' : undefined}
        value={draft ?? (value === null ? '' : fmt(value) + suffix)}
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={onKeyDown}
        onFocus={() => (reverted.current = false)}
        onBlur={() => (reverted.current ? setDraft(null) : commitDraft())}
      />
    </div>
  );
}
