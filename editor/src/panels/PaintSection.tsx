import type { Edit } from '../app/edit';
import type { Command, JsonValue, PaintInfo, ShapeInfo } from '../core/types';
import { ColorField } from './ColorField';
import type { LiveEdit, Phase } from '../core/live';
import { NumberField } from './NumberField';
import { newFill, newStroke, pct, sortStops, swapPaint } from './paint';
import type { KeyContext } from './keys';
import { diamond, Keyed, type Keying } from './KeyToggle';

const TYPES: [PaintInfo['type'], string][] = [['SolidColor', 'Solid'], ['LinearGradient', 'Linear'], ['RadialGradient', 'Radial']];
const CAPS = ['butt', 'round', 'square'];
const JOINS = ['miter', 'round', 'bevel'];

export type Change = (build: () => Command[], phase: Phase) => void;
/** A panel change: through `edit` (it finishes the active tool), inside the panel's one LiveEdit. */
export const liveChange = (edit: Edit, live: LiveEdit): Change => (build, phase) => edit(() => live.change(build, phase), live);
const set = (id: number, key: string, value: JsonValue): Command[] => [{ op: 'set', id, key, value }];

/**
 * A `<select>` that commits through `pick` and then blurs, so the next letter key reaches the shortcuts. Value `''`
 * shows `empty` (disabled).
 */
export function Select({ label, value, options, pick, empty = 'None' }: {
  label: string; value: string; options: [string, string][]; pick(v: string): void; empty?: string;
}) {
  return (
    <select
      aria-label={label} value={value}
      onChange={(e) => {
        pick(e.target.value);
        e.currentTarget.blur();
      }}
    >
      {value === '' && <option value="" disabled>{empty}</option>}
      {options.map(([v, text]) => <option key={v} value={v}>{text}</option>)}
    </select>
  );
}

/** The paint of one Fill or Stroke: its type, then a color or one row per gradient stop. */
function PaintRow({ owner, paint, fallback, box, change, cancel, k }: {
  owner: number; paint: PaintInfo | null; fallback: string; box: ShapeInfo['box']; change: Change; cancel(): void; k: Keying | null;
}) {
  const commit = (cmds: Command[]) => change(() => cmds, 'commit');
  const gradient = paint && paint.type !== 'SolidColor' ? paint : null;
  const stops = gradient && sortStops(gradient.stops); // rendered order
  const color = (id: number, c: string) => (
    <Keyed toggle={diamond(k, [id], 'color')}>
      <ColorField color={c} onCancel={cancel} onChange={(argb, phase) => change(() => set(id, 'color', argb), phase)} />
    </Keyed>
  );
  return (
    <>
      <Select
        label="Paint type" value={paint?.type ?? ''} options={TYPES}
        pick={(t) => commit(swapPaint(owner, paint, t as PaintInfo['type'], box, fallback))}
      />
      {paint?.type === 'SolidColor' && color(paint.id, paint.color)}
      {gradient && stops && <>
        {stops.map((s, i) => (
          <div key={s.id} role="group" aria-label={`Stop ${i + 1}`} className="paint-stop">
            <Keyed toggle={diamond(k, [s.id], 'position')}>
              <NumberField
                label="Position" value={pct(s.position)} min={0} max={100} suffix="%" onCancel={cancel}
                onChange={(v, phase) => change(() => set(s.id, 'position', v / 100), phase)}
              />
            </Keyed>
            <button type="button" aria-label="Remove stop" disabled={stops.length <= 2} onClick={() => commit([{ op: 'delete', id: s.id }])}>−</button>
            {color(s.id, s.color)}
          </div>
        ))}
        <button
          type="button" aria-label="Add stop" className="add-stop"
          onClick={() => commit([{ op: 'create', object: {
            type: 'GradientStop', parentId: gradient.id, props: { position: 0.5, color: stops.at(-1)?.color ?? fallback },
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
 * tool) and the panel's LiveEdit, so a scrub or a color-picker drag is one undo step. In Animate mode (`keys` and
 * `core`) colors, stop positions and thickness get a ◆ toggle.
 */
export function PaintSection({ live, edit, info, shapeId, keys, core }: {
  live: LiveEdit; edit: Edit; info: ShapeInfo; shapeId: number; keys?: KeyContext | null; core?: Keying['core'];
}) {
  const k: Keying | null = keys && core ? { keys, core, edit } : null;
  const change = liveChange(edit, live);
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
      {header('Fill', newFill(shapeId, info.strokes[0]?.index))}
      {fills.map((f, i) => (
        <div key={f.id} role="group" aria-label={`Fill ${i + 1}`} className="paint-item">
          <PaintRow owner={f.id} paint={f.paint} fallback="#FFD9D9D9" box={info.box} change={change} cancel={cancel} k={k} />
          {remove(f.id)}
        </div>
      ))}
      {header('Stroke', newStroke(shapeId))}
      {strokes.map((s, i) => (
        <div key={s.id} role="group" aria-label={`Stroke ${i + 1}`} className="paint-item">
          <PaintRow owner={s.id} paint={s.paint} fallback="#FF000000" box={info.box} change={change} cancel={cancel} k={k} />
          <Keyed toggle={diamond(k, [s.id], 'thickness')}>
            <NumberField
              label="Thickness" value={s.thickness} min={0} onCancel={cancel}
              onChange={(v, phase) => change(() => set(s.id, 'thickness', v), phase)}
            />
          </Keyed>
          <Select label="Cap" value={s.cap} options={CAPS.map((c) => [c, c])} pick={(v) => commit(set(s.id, 'cap', v))} />
          <Select label="Join" value={s.join} options={JOINS.map((j) => [j, j])} pick={(v) => commit(set(s.id, 'join', v))} />
          {remove(s.id)}
        </div>
      ))}
    </div>
  );
}
