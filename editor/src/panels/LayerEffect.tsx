import type { Edit } from '../app/edit';
import type { LiveEdit } from '../core/live';
import type { Command, PropInfo } from '../core/types';
import { ColorField } from './ColorField';
import { diamond, Keyed, type Keying } from './KeyToggle';
import { NumberField } from './NumberField';
import { liveChange } from './PaintSection';

export function LayerEffect({ props, ids, live, edit, keying }: {
  props: Record<string, PropInfo>; ids: number[]; live: LiveEdit; edit: Edit; keying: Keying | null;
}) {
  const mode = props.effectMode;
  if (!mode) return null;
  const change = liveChange(edit, live);
  const cancel = () => live.cancel();
  const radius = props.effectRadius?.value;
  const color = props.effectColor?.value;

  return <>
    <label className="field">
      <span>Layer effect</span>
      <select aria-label="Layer effect" value={mode.mixed ? '' : String(mode.value)} onChange={(event) => {
        const value = event.currentTarget.value;
        change(() => ids.flatMap((id): Command[] => value === 'none'
          ? ['effectMode', 'effectRadius', 'effectColor'].map((key) => ({ op: 'unset', id, key }))
          : [{ op: 'set', id, key: 'effectMode', value }]), 'commit');
        event.currentTarget.blur();
      }}>
        {mode.mixed && <option value="" disabled>Mixed</option>}
        <option value="none">None</option>
        <option value="blur">Blur</option>
        <option value="glow">Glow</option>
      </select>
    </label>
    {!mode.mixed && mode.value !== 'none' && (
      <Keyed toggle={diamond(keying, ids, 'effectRadius')}>
        <NumberField label="Effect radius" min={0} max={32} value={typeof radius === 'number' ? radius : null}
          onCancel={cancel} onChange={(value, phase) => change(() => ids.map((id) => ({
            op: 'set', id, key: 'effectRadius', value,
          })), phase)} />
      </Keyed>
    )}
    {!mode.mixed && mode.value === 'glow' && typeof color === 'string' && (
      <Keyed toggle={diamond(keying, ids, 'effectColor')}>
        <ColorField color={color} onCancel={cancel} onChange={(value, phase) => change(() => ids.map((id) => ({
          op: 'set', id, key: 'effectColor', value,
        })), phase)} />
      </Keyed>
    )}
  </>;
}
