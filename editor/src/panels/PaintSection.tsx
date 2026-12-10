import type { Edit } from '../app/edit';
import type { Command, JsonValue, PaintInfo, ShapeInfo } from '../core/types';
import { ColorField } from './ColorField';
import type { LiveEdit, Phase } from './live';
import { NumberField } from './NumberField';
import { newFill, newStroke, swapPaint } from './paint';

const TYPES: [PaintInfo['type'], string][] = [['SolidColor', 'Solid'], ['LinearGradient', 'Linear'], ['RadialGradient', 'Radial']];
const CAPS = ['butt', 'round', 'square'];
const JOINS = ['miter', 'round', 'bevel'];

type Change = (build: () => Command[], phase: Phase) => void;
const set = (id: number, key: string, value: JsonValue): Command[] => [{ op: 'set', id, key, value }];

/** A `<select>` that commits through `pick` and then blurs, so the next letter key reaches the shortcuts. */
function Select({ label, value, options, pick }: { label: string; value: string; options: [string, string][]; pick(v: string): void }) {
  return (
    <select
      aria-label={label} value={value}
      onChange={(e) => {
        pick(e.target.value);
        e.currentTarget.blur();
      }}
    >
      {value === '' && <option value="" disabled>None</option>}
      {options.map(([v, text]) => <option key={v} value={v}>{text}</option>)}
    </select>
  );
}

/** The paint of one Fill or Stroke: its type, then a color or one row per gradient stop. */
function PaintRow({ owner, paint, box, change, cancel }: {
  owner: number; paint: PaintInfo | null; box: ShapeInfo['box']; change: Change; cancel(): void;
}) {
  const commit = (cmds: Command[]) => change(() => cmds, 'commit');
  const color = (id: number, c: string) => (
    <ColorField color={c} onCancel={cancel} onChange={(argb, phase) => change(() => set(id, 'color', argb), phase)} />
  );
  return (
    <>
      <Select label="Paint type" value={paint?.type ?? ''} options={TYPES} pick={(t) => commit(swapPaint(owner, paint, t as PaintInfo['type'], box))} />
      {paint?.type === 'SolidColor' && color(paint.id, paint.color)}
      {paint && paint.type !== 'SolidColor' && <>
        {paint.stops.map((s, i) => (
          <div key={s.id} role="group" aria-label={`Stop ${i + 1}`} className="paint-stop">
            <NumberField
              label="Position" value={s.position * 100} min={0} max={100} suffix="%" onCancel={cancel}
              onChange={(v, phase) => change(() => set(s.id, 'position', v / 100), phase)}
            />
            <button type="button" aria-label="Remove stop" onClick={() => commit([{ op: 'delete', id: s.id }])}>−</button>
            {color(s.id, s.color)}
          </div>
        ))}
        <button
          type="button" aria-label="Add stop" className="add-stop"
          onClick={() => commit([{ op: 'create', object: {
            type: 'GradientStop', parentId: paint.id, props: { position: 0.5, color: paint.stops.at(-1)?.color ?? '#FF000000' },
          } }])}
        >
          + stop
        </button>
      </>}
    </>
  );
}

/**
 * Fills and strokes of one Shape, top first (Call 19). Every change goes through `edit` (it finishes the active
 * tool) and the panel's LiveEdit, so a scrub or a color-picker drag is one undo step.
 */
export function PaintSection({ live, edit, info, shapeId }: { live: LiveEdit; edit: Edit; info: ShapeInfo; shapeId: number }) {
  const change: Change = (build, phase) => edit(() => live.change(build, phase));
  const cancel = () => live.cancel();
  const commit = (cmds: Command[]) => change(() => cmds, 'commit');
  const header = (title: string, add: Command) => (
    <header>
      {title}
      <button type="button" aria-label={`Add ${title.toLowerCase()}`} onClick={() => commit([add])}>+</button>
    </header>
  );
  const remove = (id: number) => <button type="button" aria-label="Remove" className="remove" onClick={() => commit([{ op: 'delete', id }])}>−</button>;
  const fills = [...info.fills].reverse();
  const strokes = [...info.strokes].reverse();

  return (
    <div className="paint">
      {header('Fill', newFill(shapeId))}
      {fills.map((f, i) => (
        <div key={f.id} role="group" aria-label={`Fill ${i + 1}`} className="paint-item">
          <PaintRow owner={f.id} paint={f.paint} box={info.box} change={change} cancel={cancel} />
          {remove(f.id)}
        </div>
      ))}
      {header('Stroke', newStroke(shapeId))}
      {strokes.map((s, i) => (
        <div key={s.id} role="group" aria-label={`Stroke ${i + 1}`} className="paint-item">
          <PaintRow owner={s.id} paint={s.paint} box={info.box} change={change} cancel={cancel} />
          <NumberField
            label="Thickness" value={s.thickness} min={0} onCancel={cancel}
            onChange={(v, phase) => change(() => set(s.id, 'thickness', v), phase)}
          />
          <Select label="Cap" value={s.cap} options={CAPS.map((c) => [c, c])} pick={(v) => commit(set(s.id, 'cap', v))} />
          <Select label="Join" value={s.join} options={JOINS.map((j) => [j, j])} pick={(v) => commit(set(s.id, 'join', v))} />
          {remove(s.id)}
        </div>
      ))}
    </div>
  );
}
