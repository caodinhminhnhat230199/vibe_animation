import { useEffect, useRef, useState, type FocusEvent, type KeyboardEvent } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import type { EventInfo } from '../core/types';

function PayloadField({ ev, edit, core }: { ev: EventInfo; edit: Edit; core: Pick<EditorCore, 'apply'> }) {
  const ref = useRef<HTMLInputElement>(null);
  const latched = useRef<{ id: number; payload: string } | null>(null);

  useEffect(() => {
    if (ref.current && document.activeElement !== ref.current) {
      ref.current.value = ev.payload;
    }
  }, [ev.id, ev.payload]);

  const onKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') {
      e.currentTarget.value = latched.current?.payload ?? ev.payload;
      latched.current = null;
      e.currentTarget.blur();
    } else if (e.key === 'Enter') {
      e.currentTarget.blur();
    }
  };

  const onBlur = (e: FocusEvent<HTMLInputElement>) => {
    const target = latched.current;
    latched.current = null;
    if (!target) return;
    const next = e.currentTarget.value;
    if (next !== target.payload) {
      edit(() => core.apply([{ op: 'set', id: target.id, key: 'payload', value: next }]));
    }
  };

  return (
    <input
      ref={ref}
      className="sm-payload"
      aria-label={`Payload ${ev.name}`}
      placeholder="Payload"
      defaultValue={ev.payload}
      onFocus={() => { latched.current = { id: ev.id, payload: ev.payload }; }}
      onKeyDown={onKey}
      onBlur={onBlur}
    />
  );
}

export function EventsPanel({ events, edit, core }: {
  events: EventInfo[];
  edit: Edit;
  core: Pick<EditorCore, 'apply'>;
}) {
  const [renaming, setRenaming] = useState<number | null>(null);

  const onRenameKey = (orig: string, e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') e.currentTarget.value = orig;
    if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur();
  };

  const commitRename = (ev: EventInfo, raw: string) => {
    setRenaming(null);
    const name = raw.trim();
    if (!name || name === ev.name) return;
    edit(() => core.apply([{ op: 'set', id: ev.id, key: 'name', value: name }]));
  };

  return (
    <div className="sm-list">
      <div className="sm-list-head">
        <span>Events</span>
        <button type="button" aria-label="Add event" onClick={() => edit(() => core.apply([{ op: 'addEvent' }]))}>+</button>
      </div>
      {events.map((ev) => (
        <div key={ev.id} className="sm-item">
          {renaming === ev.id ? (
            <input
              aria-label="Event name"
              className="sm-inline-input"
              defaultValue={ev.name}
              autoFocus
              onFocus={(e) => e.currentTarget.select()}
              onKeyDown={(e) => onRenameKey(ev.name, e)}
              onBlur={(e) => commitRename(ev, e.currentTarget.value)}
            />
          ) : (
            <span className="sm-item-name" onDoubleClick={() => setRenaming(ev.id)}>{ev.name}</span>
          )}
          <PayloadField ev={ev} edit={edit} core={core} />
          <button
            type="button"
            aria-label={`Delete event ${ev.name}`}
            onClick={() => edit(() => core.apply([{ op: 'delete', id: ev.id }]))}
          >×</button>
        </div>
      ))}
    </div>
  );
}
