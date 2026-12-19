import { useEffect, useRef, useState, type KeyboardEvent } from 'react';

export type MenuItem =
  | { label: string; shortcut?: string; onSelect: () => void; disabled?: boolean; checked?: boolean }
  | 'separator';
export interface Menu { label: string; items: MenuItem[] }

/** Application menus (File, Edit, …): click or ArrowDown opens, hover switches while one is open, Escape closes. */
export function MenuBar({ menus }: { menus: Menu[] }) {
  const [open, setOpen] = useState<number | null>(null);
  const root = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (open === null) return;
    const onDown = (e: PointerEvent) => {
      if (root.current && !root.current.contains(e.target as Node | null)) setOpen(null);
    };
    window.addEventListener('pointerdown', onDown, true);
    return () => window.removeEventListener('pointerdown', onDown, true);
  }, [open]);

  const items = () => Array.from(root.current?.querySelectorAll<HTMLButtonElement>('[role=menu] button:not(:disabled)') ?? []);
  const focusItem = (step: 1 | -1 | 0) => {
    const list = items();
    if (list.length === 0) return;
    const at = list.indexOf(document.activeElement as HTMLButtonElement);
    const next = step === 0 ? 0 : (at + step + list.length) % list.length;
    list[next]?.focus();
  };
  const close = (index: number) => {
    setOpen(null);
    root.current?.querySelectorAll<HTMLButtonElement>('.menubar-trigger')[index]?.focus();
  };
  const onKeyDown = (index: number) => (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close(index);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      e.stopPropagation();
      if (open !== index) {
        setOpen(index);
        requestAnimationFrame(() => focusItem(0));
      } else focusItem(e.key === 'ArrowDown' ? 1 : -1);
    } else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      e.preventDefault();
      e.stopPropagation();
      const next = (index + (e.key === 'ArrowRight' ? 1 : -1) + menus.length) % menus.length;
      root.current?.querySelectorAll<HTMLButtonElement>('.menubar-trigger')[next]?.focus();
      if (open !== null) {
        setOpen(next);
        requestAnimationFrame(() => focusItem(0));
      }
    }
  };

  return (
    <div className="menubar" role="menubar" aria-label="Application menu" ref={root}>
      {menus.map((menu, index) => (
        <div key={menu.label} className="menubar-item" onKeyDown={onKeyDown(index)}>
          <button
            type="button"
            className="menubar-trigger"
            role="menuitem"
            aria-haspopup="menu"
            aria-expanded={open === index}
            onClick={() => setOpen(open === index ? null : index)}
            onPointerEnter={() => { if (open !== null && open !== index) setOpen(index); }}
          >{menu.label}</button>
          {open === index && (
            <div className="menubar-popup" role="menu" aria-label={menu.label}>
              {menu.items.map((item, i) => item === 'separator'
                ? <div key={`sep-${i}`} className="menubar-sep" role="separator" />
                : (
                  <button
                    key={item.label}
                    type="button"
                    role={item.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
                    aria-checked={item.checked}
                    disabled={item.disabled}
                    onClick={() => {
                      close(index);
                      item.onSelect();
                    }}
                  >
                    <span className="menubar-check" aria-hidden="true">{item.checked ? '✓' : ''}</span>
                    <span className="menubar-label">{item.label}</span>
                    {item.shortcut && <kbd>{item.shortcut}</kbd>}
                  </button>
                ))}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}
