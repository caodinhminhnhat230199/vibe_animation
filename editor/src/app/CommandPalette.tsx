import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { filterActions, type EditorAction } from './commands';

export function CommandPalette({
  open,
  actions,
  onClose,
}: {
  open: boolean;
  actions: readonly EditorAction[];
  onClose: () => void;
}) {
  const [query, setQuery] = useState('');
  const [activeIndex, setActiveIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  const filtered = useMemo(() => filterActions(actions, query), [actions, query]);
  const clampedIndex = filtered.length === 0 ? -1 : Math.min(Math.max(activeIndex, 0), filtered.length - 1);

  useEffect(() => {
    if (!open) return;
    setQuery('');
    setActiveIndex(0);
    inputRef.current?.focus();
  }, [open]);

  if (!open) return null;

  const execute = (action: EditorAction | undefined) => {
    if (!action || !action.enabled) return;
    onClose();
    action.run();
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape' || ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k')) {
      e.preventDefault();
      e.stopPropagation();
      onClose();
      return;
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (filtered.length > 0) setActiveIndex((clampedIndex + 1) % filtered.length);
      return;
    }
    if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (filtered.length > 0) setActiveIndex((clampedIndex - 1 + filtered.length) % filtered.length);
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      execute(filtered[clampedIndex]);
    }
  };

  return (
    <div
      className="palette-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="palette"
        role="dialog"
        aria-modal="true"
        aria-label="Command Palette"
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget)) onClose();
        }}
      >
        <input
          ref={inputRef}
          className="palette-input"
          type="text"
          aria-label="Search commands"
          placeholder="Type a command…"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setActiveIndex(0);
          }}
          onKeyDown={onKeyDown}
        />
        <ul className="palette-list" role="listbox" aria-label="Commands">
          {filtered.length === 0 ? (
            <li className="palette-empty">No matching commands</li>
          ) : (
            filtered.map((action, index) => {
              const active = index === clampedIndex;
              const cls = [
                'palette-item',
                active ? 'active' : '',
                action.enabled ? '' : 'disabled',
              ].filter(Boolean).join(' ');
              return (
                <li
                  key={action.id}
                  role="option"
                  aria-selected={active}
                  aria-disabled={!action.enabled}
                  className={cls}
                  onMouseDown={(e) => e.preventDefault()}
                  onMouseEnter={() => setActiveIndex(index)}
                  onClick={() => execute(action)}
                >
                  <span className="palette-cat">{action.category}</span>
                  <span className="palette-label">{action.label}</span>
                  {action.shortcut && <kbd className="palette-key">{action.shortcut}</kbd>}
                </li>
              );
            })
          )}
        </ul>
      </div>
    </div>
  );
}
