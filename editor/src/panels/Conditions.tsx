import type { Command, ConditionOp, InputInfo, TransitionInfo } from '../core/types';
import { NumberField } from './NumberField';
import { Select, type Change } from './PaintSection';

const BOOL_OPS: [ConditionOp, string][] = [
  ['equal', 'Is'],
  ['notEqual', 'Is not'],
];

const NUM_OPS: [ConditionOp, string][] = [
  ['less', '<'],
  ['lessOrEqual', '≤'],
  ['equal', '='],
  ['notEqual', '≠'],
  ['greaterOrEqual', '≥'],
  ['greater', '>'],
];

export function Conditions({ transition, inputs, change, onCancel = () => {} }: {
  transition: TransitionInfo;
  inputs: InputInfo[];
  change: Change;
  onCancel?: () => void;
}) {
  const commit = (cmds: Command[]) => change(() => cmds, 'commit');

  return (
    <div className="sm-section">
      <h4>Conditions</h4>
      {transition.conditions.map((c) => {
        const input = inputs.find((i) => i.id === c.inputId);
        const inputName = input?.name || `#${c.inputId}`;
        const sameType = inputs
          .filter((i) => i.type === c.type)
          .map((i): [string, string] => [String(i.id), i.name || `#${i.id}`]);

        return (
          <div key={c.id} role="group" aria-label={`Condition ${inputName}`} className="sm-row">
            <Select
              label={`Condition input ${inputName}`}
              value={String(c.inputId)}
              options={sameType}
              pick={(v) => commit([{ op: 'set', id: c.id, key: 'inputId', value: Number(v) }])}
            />
            {c.type === 'bool' && (
              <Select
                label={`Condition op ${inputName}`}
                value={c.op}
                options={BOOL_OPS}
                pick={(v) => commit([{ op: 'set', id: c.id, key: 'op', value: v }])}
              />
            )}
            {c.type === 'number' && (
              <>
                <Select
                  label={`Condition op ${inputName}`}
                  value={c.op}
                  options={NUM_OPS}
                  pick={(v) => commit([{ op: 'set', id: c.id, key: 'op', value: v }])}
                />
                <NumberField
                  label="Value"
                  value={c.value}
                  step={0.1}
                  onCancel={onCancel}
                  onChange={(v, phase) => change(() => [{ op: 'set', id: c.id, key: 'value', value: v }], phase)}
                />
              </>
            )}
            <button
              type="button"
              aria-label={`Delete condition ${inputName}`}
              onClick={() => commit([{ op: 'delete', id: c.id }])}
            >×</button>
          </div>
        );
      })}
      <Select
        label="Add condition"
        value=""
        empty="+ Condition"
        options={inputs.map((i) => [String(i.id), i.name || `#${i.id}`])}
        pick={(v) => v && commit([{ op: 'addCondition', transitionId: transition.id, inputId: Number(v) }])}
      />
    </div>
  );
}
