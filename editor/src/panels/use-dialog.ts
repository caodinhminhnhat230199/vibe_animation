import { useEffect, useRef, useState } from 'react';

/**
 * The keyboard of a modal dialog: Escape closes it, Tab stays inside, the editor behind gets no key, and focus goes
 * back to where it was. Returns the ref for the dialog element.
 */
export function useDialog(onClose: () => void) {
  const dialog = useRef<HTMLDivElement>(null);
  // Read while rendering: an `autoFocus` inside the dialog moves focus before effects run.
  const [opener] = useState(() => (document.activeElement instanceof HTMLElement ? document.activeElement : null));
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      e.stopPropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        close.current();
      }
      if (e.key !== 'Tab' || !dialog.current) return;
      const stops = [...dialog.current.querySelectorAll<HTMLElement>('button, input, select')]
        .filter((el) => !el.matches(':disabled') && (!(el instanceof HTMLInputElement) || el.type !== 'radio' || el.checked));
      const [first, last] = [stops[0], stops.at(-1)];
      const at = document.activeElement;
      const outside = !dialog.current.contains(at);
      if (outside || at === (e.shiftKey ? first : last)) {
        e.preventDefault();
        (e.shiftKey ? last : first)?.focus();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      opener?.focus();
    };
  }, [opener]);
  return dialog;
}
