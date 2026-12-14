/** A field the user types into: shortcuts, Space panning, tool keys and our clipboard handling leave it alone. */
export const editable = (t: EventTarget | null) =>
  t instanceof HTMLElement && (t.isContentEditable || t.matches('input:not([type="checkbox"], [type="range"]), textarea, select'));
