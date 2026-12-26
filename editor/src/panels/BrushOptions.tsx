import { useStore, type Store } from '../store/store';
import { BRUSH_KINDS, defaultBrush, type BrushSettings, type UiState } from '../store/ui';
import { NumberField } from './NumberField';

const none = () => {};

/** The bar over the canvas while the brush is active. */
export function BrushOptions({ ui }: { ui: Store<UiState> }) {
  const active = useStore(ui, (s) => s.tool === 'brush' && !s.preview);
  const brush = useStore(ui, (s) => s.brush ?? defaultBrush);
  if (!active) return null;
  const set = (next: Partial<BrushSettings>) => ui.set({ brush: { ...brush, ...next } });
  return (
    <div className="tool-options" role="toolbar" aria-label="Brush options">
      <select aria-label="Brush" value={brush.kind} onChange={(e) => {
        set({ kind: e.currentTarget.value as BrushSettings['kind'] });
        e.currentTarget.blur(); // keys go back to the canvas
      }}>
        {BRUSH_KINDS.map(([kind, label]) => <option key={kind} value={kind}>{label}</option>)}
      </select>
      <input type="color" aria-label="Brush color" value={brush.color} onChange={(e) => set({ color: e.currentTarget.value })} />
      <NumberField label="Width" value={brush.width} min={0.5} max={200} step={0.5} onCancel={none} onChange={(width) => set({ width })} />
      <NumberField label="Wobble" value={Math.round(brush.wobble * 100)} min={0} max={100} suffix="%" onCancel={none} onChange={(v) => set({ wobble: v / 100 })} />
      <label title="A stroke that ends where it began is filled">
        <input type="checkbox" checked={brush.fill !== null} onChange={(e) => set({ fill: e.currentTarget.checked ? '#ffd43b' : null })} />
        Fill
      </label>
      {brush.fill !== null && (
        <input type="color" aria-label="Fill color" value={brush.fill} onChange={(e) => set({ fill: e.currentTarget.value })} />
      )}
      <label title="The line is redrawn a few times and shimmers like hand-drawn animation">
        <input type="checkbox" checked={brush.boil} onChange={(e) => set({ boil: e.currentTarget.checked })} />
        Shimmer
      </label>
    </div>
  );
}
