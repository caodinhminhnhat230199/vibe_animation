import type { Edit } from '../app/edit';
import type { Command, ShapeInfo } from '../core/types';
import type { LiveEdit, Phase } from './live';
import { NumberField } from './NumberField';
import { newDash, newTrim } from './paint';
import { Select, type Change } from './PaintSection';

const MODES: [string, string][] = [['sequential', 'Sequential'], ['synchronized', 'Synchronized']];
const pct = (v: number) => Math.round(v * 1e4) / 100;

/**
 * Trim path and dash of the Shape's first Stroke (Call 19); hidden without a stroke. Trim start/end/offset are in %,
 * dash, gap and offset in px. Every change goes through `edit` and the panel's LiveEdit, as in PaintSection.
 */
export function EffectsSection({ live, edit, info }: { live: LiveEdit; edit: Edit; info: ShapeInfo }) {
  const stroke = info.strokes[0];
  if (!stroke) return null;
  const { trim, dash } = stroke;
  const change: Change = (build, phase) => edit(() => live.change(build, phase));
  const cancel = () => live.cancel();
  const commit = (cmds: Command[]) => change(() => cmds, 'commit');
  const field = (label: string, id: number, key: string, value: number, scale = 1, min = -Infinity, max = Infinity) => (
    <NumberField
      label={label} value={value} min={min} max={max} suffix={scale === 100 ? '%' : ''} onCancel={cancel}
      onChange={(v: number, phase: Phase) => change(() => [{ op: 'set', id, key, value: v / scale }], phase)}
    />
  );
  const header = (title: string, id: number | undefined, add: Command) => (
    <header>
      {title}
      {id === undefined
        ? <button type="button" aria-label={`Add ${title.toLowerCase()}`} onClick={() => commit([add])}>+</button>
        : <button type="button" aria-label={`Remove ${title.toLowerCase()}`} onClick={() => commit([{ op: 'delete', id }])}>−</button>}
    </header>
  );
  const [seg, gap] = dash?.segments ?? [];

  return (
    <div className="paint">
      {header('Trim path', trim?.id, newTrim(stroke.id))}
      {trim && (
        <div role="group" aria-label="Trim path" className="paint-item">
          {field('Start', trim.id, 'start', pct(trim.start), 100, 0, 100)}
          {field('End', trim.id, 'end', pct(trim.end), 100, 0, 100)}
          {field('Offset', trim.id, 'offset', pct(trim.offset), 100)}
          <Select label="Trim mode" value={trim.mode} options={MODES} pick={(v) => commit([{ op: 'set', id: trim.id, key: 'mode', value: v }])} />
        </div>
      )}
      {header('Dash', dash?.id, newDash(stroke.id))}
      {dash && (
        <div role="group" aria-label="Dash" className="paint-item">
          {seg && field('Dash', seg.id, 'length', seg.length, 1, 0)}
          {gap && field('Gap', gap.id, 'length', gap.length, 1, 0)}
          {field('Offset', dash.id, 'offset', dash.offset)}
        </div>
      )}
    </div>
  );
}
