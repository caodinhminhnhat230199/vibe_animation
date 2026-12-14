import { useEffect, useMemo, useRef } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { LiveEdit } from '../core/live';
import type {
  AnimationInfo, Command, EventInfo, Interpolation, LayerInfo, StateEventInfo, StateInfo, StateMachineInfo,
} from '../core/types';
import type { GraphSel } from '../store/ui';
import { Conditions } from './Conditions';
import { param, PRESETS, type Param } from './graph';
import { Curve, DEFAULTS, EASINGS, TYPES } from './GraphEditor';
import { NumberField } from './NumberField';
import { liveChange, Select, type Change } from './PaintSection';
import { graphNodes } from './sm-graph';

type Elastic = Extract<Interpolation, { type: 'elastic' }>;

const FIXED_TITLE: Partial<Record<StateInfo['kind'], string>> = {
  entry: 'Entry state',
  any: 'Any state',
  exit: 'Exit state',
};

function StateEvents({ stateId, list, events, commit }: {
  stateId: number;
  list: StateEventInfo[];
  events: EventInfo[];
  commit: (cmds: Command[]) => void;
}) {
  return (
    <div className="sm-section">
      <h4>State events</h4>
      {list.map((se) => {
        const ev = events.find((e) => e.id === se.eventId);
        const name = ev?.name || `#${se.eventId}`;
        return (
          <div key={se.id} className="sm-row">
            <span className="sm-tag">{name}</span>
            <Select
              label="When"
              value={se.when}
              options={[['enter', 'enter'], ['exit', 'exit']]}
              pick={(v) => commit([{ op: 'set', id: se.id, key: 'when', value: v }])}
            />
            <button
              type="button"
              aria-label={`Delete state event ${name}`}
              onClick={() => commit([{ op: 'delete', id: se.id }])}
            >×</button>
          </div>
        );
      })}
      <Select
        label="Add state event"
        value=""
        empty="+ State event"
        options={events.map((e) => [String(e.id), e.name || `#${e.id}`])}
        pick={(v) => v && commit([{
          op: 'create',
          object: { type: 'StateEvent', parentId: stateId, props: { eventId: Number(v), when: 'enter' } },
        }])}
      />
    </div>
  );
}

function StateBody({ state, anims, inputs, events, change, cancel, commit }: {
  state: StateInfo;
  anims: AnimationInfo[];
  inputs: StateMachineInfo['inputs'];
  events: EventInfo[];
  change: Change;
  cancel: () => void;
  commit: (cmds: Command[]) => void;
}) {
  const fixedTitle = FIXED_TITLE[state.kind];
  if (fixedTitle) return <h3>{fixedTitle}</h3>;

  const animOptions = anims.map((a): [string, string] => [String(a.id), a.name || `Untitled #${a.id}`]);

  if (state.kind === 'animation') {
    return (
      <>
        <h3>Animation state</h3>
        <label className="field">
          <span>Animation</span>
          <Select
            label="Animation"
            value={state.animationId !== undefined ? String(state.animationId) : ''}
            options={animOptions}
            pick={(v) => commit([{ op: 'set', id: state.id, key: 'animationId', value: Number(v) }])}
          />
        </label>
        <NumberField
          label="Speed"
          value={state.speed ?? 1}
          step={0.1}
          onCancel={cancel}
          onChange={(v, phase) => change(() => [{ op: 'set', id: state.id, key: 'speed', value: v }], phase)}
        />
        <StateEvents stateId={state.id} list={state.events ?? []} events={events} commit={commit} />
      </>
    );
  }

  const numInputs = inputs.filter((i) => i.type === 'number');
  const blend = state.blend ?? [];
  const nextVal = blend.length > 0 ? Math.max(...blend.map((b) => b.value)) + 1 : 0;

  return (
    <>
      <h3>Blend 1D state</h3>
      <label className="field">
        <span>Input</span>
        <Select
          label="Input"
          value={state.inputId !== undefined ? String(state.inputId) : ''}
          options={numInputs.map((i) => [String(i.id), i.name || `#${i.id}`])}
          pick={(v) => commit([{ op: 'set', id: state.id, key: 'inputId', value: Number(v) }])}
        />
      </label>
      <div className="sm-section">
        <h4>Blend animations</h4>
        {blend.map((b) => (
          <div key={b.id} className="sm-row">
            <Select
              label="Animation"
              value={String(b.animationId)}
              options={animOptions}
              pick={(v) => commit([{ op: 'set', id: b.id, key: 'animationId', value: Number(v) }])}
            />
            <NumberField
              label="Value"
              value={b.value}
              step={0.1}
              onCancel={cancel}
              onChange={(v, phase) => change(() => [{ op: 'set', id: b.id, key: 'value', value: v }], phase)}
            />
            <button
              type="button"
              aria-label="Delete blend animation"
              onClick={() => commit([{ op: 'delete', id: b.id }])}
            >×</button>
          </div>
        ))}
        <button
          type="button"
          disabled={anims.length === 0}
          onClick={() => anims[0] && commit([{
            op: 'create',
            object: { type: 'BlendAnimation', parentId: state.id, props: { animationId: anims[0].id, value: nextVal } },
          }])}
        >Add blend animation</button>
      </div>
      <StateEvents stateId={state.id} list={state.events ?? []} events={events} commit={commit} />
    </>
  );
}

export function SmInspector({ core, machine, layer, sel, anims, events, edit }: {
  core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>;
  machine: StateMachineInfo;
  layer: LayerInfo;
  sel: NonNullable<GraphSel>;
  anims: AnimationInfo[];
  events: EventInfo[];
  edit: Edit;
}) {
  const live = useMemo(() => new LiveEdit(core), [core]);
  useEffect(() => () => live.commit(), [live]);

  const tr = sel.kind === 'transition' ? layer.transitions.find((t) => t.id === sel.id) ?? null : null;
  const heldInterp = useRef<{ id: number; interpolation: Interpolation } | null>(null);
  if (!live.open) {
    heldInterp.current = tr ? { id: tr.id, interpolation: tr.interpolation } : null;
  }

  const change = liveChange(edit, live);
  const cancel = () => live.cancel();
  const commit = (cmds: Command[]) => change(() => cmds, 'commit');

  if (sel.kind === 'state') {
    const state = layer.states.find((s) => s.id === sel.id);
    if (!state) return null;
    return (
      <div className="sm-insp">
        <StateBody state={state} anims={anims} inputs={machine.inputs} events={events} change={change} cancel={cancel} commit={commit} />
      </div>
    );
  }

  if (!tr) return null;
  const nodes = graphNodes(layer, anims, machine.inputs);
  const from = nodes.find((n) => n.id === tr.from)?.label ?? '?';
  const to = nodes.find((n) => n.id === tr.to)?.label ?? '?';
  const setInterp = (build: (base: Interpolation) => Interpolation, phase: 'preview' | 'commit' = 'commit') =>
    change(() => {
      const base = heldInterp.current?.id === tr.id ? heldInterp.current.interpolation : tr.interpolation;
      return [{ op: 'setInterpolation', ids: [tr.id], interpolation: build(base) }];
    }, phase);
  const interpField = (label: string, key: Param, step: number, min: number) => (
    <NumberField
      label={label}
      value={param(tr.interpolation, key)}
      step={step}
      min={min}
      onCancel={cancel}
      onChange={(v, phase, rel) =>
        setInterp((base) => ({ ...base, [key]: rel ? Math.max(min, param(base, key) + rel.delta) : v }) as Interpolation, phase)
      }
    />
  );

  return (
    <div className="sm-insp">
      <h3>{`${from} → ${to}`}</h3>
      <NumberField
        label="Duration"
        value={tr.duration}
        min={0}
        step={0.01}
        suffix="s"
        onCancel={cancel}
        onChange={(v, phase) => change(() => [{ op: 'set', id: tr.id, key: 'duration', value: v }], phase)}
      />
      <NumberField
        label="Exit time"
        value={tr.exitTime}
        min={0}
        step={0.05}
        onCancel={cancel}
        onChange={(v, phase) => change(() => [{ op: 'set', id: tr.id, key: 'exitTime', value: v }], phase)}
      />
      <label className="sm-check">
        <input
          type="checkbox"
          aria-label="Interruptible"
          checked={tr.interruptible}
          onChange={(e) => commit([{ op: 'set', id: tr.id, key: 'interruptible', value: e.currentTarget.checked }])}
        />
        <span>Interruptible</span>
      </label>
      <div className="sm-section">
        <h4>Curve</h4>
        <Select
          label="Interpolation"
          value={tr.interpolation.type}
          options={TYPES}
          pick={(t) => setInterp(() => DEFAULTS[t as Interpolation['type']])}
        />
        <div className="presets">
          {PRESETS.map((p) => (
            <button key={p.label} type="button" onClick={() => setInterp(() => p.interpolation)}>{p.label}</button>
          ))}
        </div>
        {tr.interpolation.type === 'cubic' && (
          <Curve
            key={tr.id}
            c={tr.interpolation}
            live={live}
            move={(next, _which, phase) => setInterp(() => next, phase)}
          />
        )}
        {tr.interpolation.type === 'elastic' && (
          <>
            {interpField('Amplitude', 'amplitude', 0.01, 1)}
            {interpField('Period', 'period', 0.01, 0.01)}
            <label className="field">
              <span>Easing</span>
              <Select
                label="Easing"
                value={tr.interpolation.easing ?? 'easeOut'}
                options={EASINGS}
                pick={(v) => setInterp((base) => ({ ...base, easing: v as Elastic['easing'] }) as Interpolation)}
              />
            </label>
          </>
        )}
        {tr.interpolation.type === 'spring' && (
          <>
            {interpField('Mass', 'mass', 0.01, 0.01)}
            {interpField('Stiffness', 'stiffness', 1, 0.01)}
            {interpField('Damping', 'damping', 0.1, 0)}
          </>
        )}
      </div>
      <Conditions transition={tr} inputs={machine.inputs} change={change} onCancel={cancel} />
    </div>
  );
}
