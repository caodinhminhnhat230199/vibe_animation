import type { Edit } from '../app/edit';
import type { LiveEdit } from '../core/live';
import type { Command, NodeEffectInfo, NodeEffectType, PropInfo } from '../core/types';
import { ColorField } from './ColorField';
import { diamond, Keyed, type Keying } from './KeyToggle';
import { NumberField } from './NumberField';
import { liveChange } from './PaintSection';

const EFFECT_TYPES: { type: NodeEffectType; label: string; defaults: Record<string, number | string | boolean> }[] = [
  { type: 'DropShadow', label: 'Drop shadow', defaults: { blurRadius: 8, offsetX: 0, offsetY: 4, spread: 0, effectTint: '#80000000', enabled: true } },
  { type: 'InnerShadow', label: 'Inner shadow', defaults: { blurRadius: 6, offsetX: 0, offsetY: 2, spread: 0, effectTint: '#66000000', enabled: true } },
  { type: 'OuterGlow', label: 'Outer glow', defaults: { blurRadius: 12, spread: 0, effectTint: '#FF00DFFF', enabled: true } },
  { type: 'LayerBlur', label: 'Layer blur', defaults: { blurRadius: 6, enabled: true } },
  { type: 'BackgroundBlur', label: 'Background blur', defaults: { blurRadius: 10, enabled: true } },
];

const LABEL_BY_TYPE: Record<NodeEffectType, string> = {
  DropShadow: 'Drop shadow',
  InnerShadow: 'Inner shadow',
  OuterGlow: 'Outer glow',
  LayerBlur: 'Layer blur',
  BackgroundBlur: 'Background blur',
};

export function LayerEffect({
  props,
  ids,
  live,
  edit,
  keying,
  stack = [],
}: {
  props: Record<string, PropInfo>;
  ids: number[];
  live: LiveEdit;
  edit: Edit;
  keying: Keying | null;
  stack?: NodeEffectInfo[];
}) {
  const mode = props.effectMode;
  if (!mode) return null;
  const change = liveChange(edit, live);
  const cancel = () => live.cancel();
  const radius = props.effectRadius?.value;
  const color = props.effectColor?.value;
  const singleId = ids.length === 1 ? ids[0] : null;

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
    {singleId !== null && (
      <div className="paint">
        <header>
          <span>Effect stack</span>
          <select
            aria-label="Add effect"
            value=""
            disabled={stack.length >= 8}
            onChange={(e) => {
              const type = e.currentTarget.value as NodeEffectType;
              e.currentTarget.blur();
              const spec = EFFECT_TYPES.find((item) => item.type === type);
              if (!spec) return;
              change(() => [{
                op: 'create',
                object: { type: spec.type, parentId: singleId, props: spec.defaults },
              }], 'commit');
            }}
          >
            <option value="" hidden>+ Add</option>
            {EFFECT_TYPES.map((t) => <option key={t.type} value={t.type}>{t.label}</option>)}
          </select>
        </header>
        {stack.map((eff, i) => (
          <div key={eff.id} className="paint-item">
            <label className="sm-check" style={{ flex: 1 }}>
              <input
                type="checkbox"
                aria-label={`Toggle ${LABEL_BY_TYPE[eff.type]}`}
                checked={eff.enabled}
                onChange={(e) => change(() => [{ op: 'set', id: eff.id, key: 'enabled', value: e.currentTarget.checked }], 'commit')}
              />
              <span>{LABEL_BY_TYPE[eff.type]}</span>
            </label>
            <button
              type="button"
              aria-label={`Move ${LABEL_BY_TYPE[eff.type]} up`}
              disabled={i === 0}
              onClick={() => change(() => [{ op: 'move', id: eff.id, parentId: singleId, index: stack[i - 1].index }], 'commit')}
            >↑</button>
            <button
              type="button"
              aria-label={`Move ${LABEL_BY_TYPE[eff.type]} down`}
              disabled={i === stack.length - 1}
              onClick={() => change(() => [{ op: 'move', id: eff.id, parentId: singleId, index: stack[i + 1].index }], 'commit')}
            >↓</button>
            <button
              type="button"
              aria-label={`Remove ${LABEL_BY_TYPE[eff.type]}`}
              onClick={() => change(() => [{ op: 'delete', id: eff.id }], 'commit')}
            >×</button>
            <Keyed toggle={diamond(keying, [eff.id], 'blurRadius')}>
              <NumberField
                label="Blur"
                min={0}
                max={64}
                value={eff.blurRadius}
                onCancel={cancel}
                onChange={(v, phase) => change(() => [{ op: 'set', id: eff.id, key: 'blurRadius', value: v }], phase)}
              />
            </Keyed>
            {typeof eff.spread === 'number' && (
              <Keyed toggle={diamond(keying, [eff.id], 'spread')}>
                <NumberField
                  label="Spread"
                  min={0}
                  max={64}
                  value={eff.spread}
                  onCancel={cancel}
                  onChange={(v, phase) => change(() => [{ op: 'set', id: eff.id, key: 'spread', value: v }], phase)}
                />
              </Keyed>
            )}
            {typeof eff.offsetX === 'number' && (
              <Keyed toggle={diamond(keying, [eff.id], 'offsetX')}>
                <NumberField
                  label="X"
                  min={-512}
                  max={512}
                  value={eff.offsetX}
                  onCancel={cancel}
                  onChange={(v, phase) => change(() => [{ op: 'set', id: eff.id, key: 'offsetX', value: v }], phase)}
                />
              </Keyed>
            )}
            {typeof eff.offsetY === 'number' && (
              <Keyed toggle={diamond(keying, [eff.id], 'offsetY')}>
                <NumberField
                  label="Y"
                  min={-512}
                  max={512}
                  value={eff.offsetY}
                  onCancel={cancel}
                  onChange={(v, phase) => change(() => [{ op: 'set', id: eff.id, key: 'offsetY', value: v }], phase)}
                />
              </Keyed>
            )}
            {typeof eff.effectTint === 'string' && (
              <Keyed toggle={diamond(keying, [eff.id], 'effectTint')}>
                <ColorField
                  color={eff.effectTint}
                  onCancel={cancel}
                  onChange={(v, phase) => change(() => [{ op: 'set', id: eff.id, key: 'effectTint', value: v }], phase)}
                />
              </Keyed>
            )}
          </div>
        ))}
      </div>
    )}
  </>;
}
