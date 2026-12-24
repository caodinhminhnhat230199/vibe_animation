import { useState } from 'react';

const STORAGE = 'vbie.guide';

const closed = () => {
  try { return localStorage.getItem(STORAGE) === 'closed'; } catch { return false; }
};
const remember = (value: 'closed' | null) => {
  try {
    if (value) localStorage.setItem(STORAGE, value);
    else localStorage.removeItem(STORAGE);
  } catch { /* kept for this session only */ }
};
/** The next GuideCard to mount shows again. */
export const reopenGuide = () => remember(null);

/** The first steps, ticked as they happen, on the canvas until closed. The flags say what the document shows now. */
export function GuideCard({ drawn, animated, playing, onShortcuts }: {
  drawn: boolean; animated: boolean; playing: boolean; onShortcuts: () => void;
}) {
  const [open, setOpen] = useState(() => !closed());
  const now = [drawn, animated, playing && animated];
  const [done, setDone] = useState(now);
  if (now.some((v, i) => v && !done[i])) setDone(now.map((v, i) => v || done[i]!)); // a step stays ticked
  if (!open) return null;
  const steps = [
    ['Draw something', 'Press R and drag on the canvas, or start from a template.'],
    ['Make it move', 'Select it, then pick a motion in the Design tab.'],
    ['Play it', 'Press K to play and pause.'],
  ];
  return (
    <aside className="guide-card" aria-label="Getting started">
      <header>
        <strong>{done.every(Boolean) ? 'You made an animation' : 'Getting started'}</strong>
        <button type="button" aria-label="Close guide" onClick={() => { remember('closed'); setOpen(false); }}>×</button>
      </header>
      <ol>
        {steps.map(([title, how], i) => (
          <li key={title} data-done={done[i] || undefined}>
            <strong>{title}</strong>
            {done[i] ? <span className="guide-done">Done</span> : <span>{how}</span>}
          </li>
        ))}
      </ol>
      <button type="button" className="guide-more" onClick={onShortcuts}>All shortcuts (?)</button>
    </aside>
  );
}
