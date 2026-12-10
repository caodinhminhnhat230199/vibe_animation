import type { Bounds } from '../core/types';
import { designFields, type DesignFields } from './design';

const FIELDS: [keyof DesignFields, string][] = [['x', 'X'], ['y', 'Y'], ['w', 'W'], ['h', 'H'], ['rotation', '⟳']];

/** Read-only in P2a: the fields follow the selection, edits come in P2b. */
export function DesignPanel({ bounds }: { bounds: Bounds | null }) {
  const f = designFields(bounds);
  return (
    <div className="design-fields">
      {FIELDS.map(([key, label]) => (
        <label key={key} className="field">
          <span>{label}</span>
          <input readOnly value={f[key]} aria-label={label} />
        </label>
      ))}
    </div>
  );
}
