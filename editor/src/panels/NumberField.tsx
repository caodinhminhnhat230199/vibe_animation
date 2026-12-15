import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { fmt } from './design';
import type { Phase } from '../core/live';

/** A scrub of a Mixed field reports a relative `delta`: the caller applies it to each object's own value and clamps. */
export type Relative = { delta: number };
type OnChange = (v: number, phase: Phase, rel?: Relative) => void;

/** `last`: the last preview (absolute, or the delta when `mixed`), null before the first move. */
interface Scrub { pointer: number; x0: number; start: number; mixed: boolean; last: number | null; stop: () => void }

/**
 * A numeric field: type and press Enter (or leave) to commit, Esc to revert. Dragging the label scrubs the value
 * (`step` per px, ×10 with ⇧) as previews, committed on release; pointer-cancel, a lost button, window blur or Esc
 * calls `onCancel`. A value equal to the current one is not committed (no no-op undo step).
 */
export function NumberField({ label, ariaLabel, value, onChange, onCancel, step = 1, min = -Infinity, max = Infinity, suffix = '', disabled = false }: {
  label: string; ariaLabel?: string; value: number | null; onChange: OnChange; onCancel(): void;
  step?: number; min?: number; max?: number; suffix?: string; disabled?: boolean;
}) {
  const [draft, setDraft] = useState<string | null>(null); // null: show the value
  const reverted = useRef(false);
  // Typing targets what the field showed when editing began: clicking another shape changes the selection on
  // pointerdown, before this field's blur commits.
  const latched = useRef<{ onChange: OnChange; value: number | null } | null>(null);
  const latch = () => void (latched.current ??= { onChange, value });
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
    const text = draft?.replace(suffix, '').trim();
    const target = latched.current ?? { onChange, value };
    latched.current = null;
    setDraft(null);
    const v = text ? Number(text) : NaN; // '' and trailing junk ('12px') revert
    if (Number.isFinite(v) && clamp(v) !== target.value) target.onChange(clamp(v), 'commit');
  };
  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') commitDraft();
    if (e.key === 'Escape') {
      latched.current = null;
      setDraft(null);
      reverted.current = true;
      e.currentTarget.blur();
    }
  };

  const down = (e: PointerEvent<HTMLSpanElement>) => {
    if (disabled || e.button !== 0 || scrub.current) return;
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
    window.addEventListener('blur', cancel); // a release outside the window may never arrive
    const stop = () => {
      window.removeEventListener('keydown', key, true);
      window.removeEventListener('blur', cancel);
      if (el.hasPointerCapture?.(e.pointerId)) el.releasePointerCapture(e.pointerId);
    };
    scrub.current = { pointer: e.pointerId, x0: e.clientX, start: value ?? 0, mixed: value === null, last: null, stop };
  };
  const ours = (e: PointerEvent<HTMLSpanElement>) => scrub.current?.pointer === e.pointerId;
  const emit = (s: Scrub, v: number, phase: Phase) => (s.mixed ? onChange(v, phase, { delta: v }) : onChange(v, phase));
  const move = (e: PointerEvent<HTMLSpanElement>) => {
    const s = scrub.current;
    if (!s || !ours(e)) return;
    if ((e.buttons & 1) === 0) return cancel(); // the pointer-up was lost
    const d = (e.clientX - s.x0) * step * (e.shiftKey ? 10 : 1);
    s.last = s.mixed ? d : clamp(s.start + d);
    emit(s, s.last, 'preview');
  };
  const up = (e: PointerEvent<HTMLSpanElement>) => {
    if (!ours(e)) return;
    const s = end();
    if (!s || s.last === null) return; // a click without a move
    if (s.last === (s.mixed ? 0 : s.start)) onCancel(); // back at the start: drop the previews, no undo step
    else emit(s, s.last, 'commit');
  };
  const lost = (e: PointerEvent<HTMLSpanElement>) => void (ours(e) && cancel());

  return (
    <div className="field">
      <span
        style={{ cursor: disabled ? 'default' : 'ew-resize' }}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={lost}
        onLostPointerCapture={lost}
      >
        {label}
      </span>
      <input
        disabled={disabled}
        aria-label={ariaLabel ?? label}
        placeholder={value === null ? 'Mixed' : undefined}
        value={draft ?? (value === null ? '' : fmt(value) + suffix)}
        onChange={(e) => (latch(), setDraft(e.target.value))}
        onKeyDown={onKeyDown}
        onFocus={() => {
          reverted.current = false;
          latched.current = null;
          latch();
        }}
        onBlur={() => (reverted.current ? setDraft(null) : commitDraft())}
      />
    </div>
  );
}
