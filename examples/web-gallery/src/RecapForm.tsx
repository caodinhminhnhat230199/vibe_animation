import type { Recap } from './recap';

const FIELDS = [
  ['name', 'Tên'], ['transactions', 'Số giao dịch'], ['coffee', 'Cà phê (đ)'], ['ride', 'Di chuyển (đ)'],
  ['shopping', 'Mua sắm (đ)'], ['saved', 'Tiết kiệm (đ)'], ['cups', 'Số cốc cà phê'], ['nightPercent', '% chi sau 22 giờ'],
] as const;

/** Edits the user's numbers; the story picks them up while it plays. */
export function RecapForm({ value, onChange }: { value: Recap; onChange: (next: Recap) => void }) {
  return (
    <fieldset style={{ display: 'flex', flexWrap: 'wrap', gap: 12, border: '1px solid #ced4da', marginBottom: 12 }}>
      <legend>Dữ liệu của người dùng</legend>
      {FIELDS.map(([key, label]) => (
        <label key={key} style={{ display: 'grid', fontSize: 13 }}>
          {label}
          {key === 'name' ? (
            <input value={value.name} maxLength={16} onChange={(e) => onChange({ ...value, name: e.target.value })} />
          ) : (
            <input
              type="number"
              min={0}
              value={value[key]}
              onChange={(e) => onChange({ ...value, [key]: Math.max(0, Number(e.target.value) || 0) })}
            />
          )}
        </label>
      ))}
    </fieldset>
  );
}
