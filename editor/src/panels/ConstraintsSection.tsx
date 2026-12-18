import type { Edit } from '../app/edit';
import type { LiveEdit, Phase } from '../core/live';
import type { Command, ConstraintInfo, DistanceMode, JsonValue, RigInfo } from '../core/types';
import {
  buildTargetOptions,
  type ConstraintsCore,
  defaultKind,
  targetsForKind,
  type TargetOption,
} from './constraints';
import { diamond, Keyed, type Keying } from './KeyToggle';
import { NumberField } from './NumberField';
import { liveChange } from './PaintSection';

export type { ConstraintsCore };

const LABELS: Record<ConstraintInfo['type'], string> = {
  ik: 'IK',
  transform: 'Transform',
  rotation: 'Rotation',
  scale: 'Scale',
  distance: 'Distance',
  followPath: 'Follow path',
};

const toDeg = (rad: number): number => (rad * 180) / Math.PI;
const toRad = (deg: number): number => (deg * Math.PI) / 180;

function ConstraintCard({
  c,
  targets,
  liveSet,
  setProp,
  onCancel,
  onDelete,
  keying,
}: {
  c: ConstraintInfo;
  targets: readonly TargetOption[];
  liveSet: (id: number, key: string, value: JsonValue, phase: Phase) => void;
  setProp: (id: number, key: string, value: JsonValue | null) => void;
  onCancel: () => void;
  onDelete: (id: number) => void;
  keying: Keying | null;
}) {
  const hasCurrent = targets.some((t) => t.id === c.targetId);
  return (
    <div className="constraint-card" data-constraint-id={c.id}>
      <div className="constraint-card-head">
        <span className="constraint-kind">{LABELS[c.type]}</span>
        <button
          type="button"
          className="constraint-del"
          aria-label={`Delete ${LABELS[c.type]} constraint`}
          onClick={() => onDelete(c.id)}
        >×</button>
      </div>
      <div className="constraint-row">
        <span>Target</span>
        <select
          aria-label={`${LABELS[c.type]} target`}
          value={String(c.targetId)}
          onChange={(e) => {
            setProp(c.id, 'constraintTargetId', Number(e.target.value));
            e.currentTarget.blur();
          }}
        >
          {!hasCurrent && <option value={String(c.targetId)}>{`#${c.targetId}`}</option>}
          {targets.map((t) => <option key={t.id} value={String(t.id)}>{t.label}</option>)}
        </select>
      </div>
      <Keyed toggle={diamond(keying, [c.id], 'strength', 'strength')}>
        <NumberField
          label="Str"
          ariaLabel={`${LABELS[c.type]} strength`}
          value={c.strength}
          min={0}
          max={1}
          step={0.05}
          onChange={(v, phase) => liveSet(c.id, 'strength', v, phase)}
          onCancel={onCancel}
        />
      </Keyed>
      {c.type === 'ik' && (
        <>
          <NumberField
            label="Chain"
            ariaLabel="IK chain count"
            value={c.chainCount}
            min={1}
            max={16}
            step={1}
            onChange={(v, phase) => liveSet(c.id, 'chainCount', Math.min(16, Math.max(1, Math.round(v))), phase)}
            onCancel={onCancel}
          />
          <div className="constraint-checks">
            <label className="constraint-check">
              <input
                type="checkbox"
                checked={c.invertDirection}
                onChange={(e) => setProp(c.id, 'invertDirection', e.target.checked)}
              />
              Invert
            </label>
          </div>
          <div className="constraint-row">
            <span>Pole</span>
            <select
              aria-label="IK pole target"
              value={c.poleTargetId != null ? String(c.poleTargetId) : ''}
              onChange={(e) => {
                const raw = e.target.value;
                if (!raw) setProp(c.id, 'poleTargetId', null);
                else setProp(c.id, 'poleTargetId', Number(raw));
                e.currentTarget.blur();
              }}
            >
              <option value="">None</option>
              {targets.map((t) => <option key={t.id} value={String(t.id)}>{t.label}</option>)}
            </select>
          </div>
        </>
      )}
      {c.type === 'transform' && (
        <div className="constraint-checks">
          {([
            ['copyX', 'X', c.copyX],
            ['copyY', 'Y', c.copyY],
            ['copyRotation', 'Rot', c.copyRotation],
            ['copyScale', 'Scale', c.copyScale],
          ] as const).map(([key, label, checked]) => (
            <label key={key} className="constraint-check">
              <input type="checkbox" checked={checked} onChange={(e) => setProp(c.id, key, e.target.checked)} />
              {label}
            </label>
          ))}
        </div>
      )}
      {c.type === 'rotation' && (
        <Keyed toggle={diamond(keying, [c.id], 'offsetAngle', 'offset angle')}>
          <NumberField
            label="Offset"
            ariaLabel="Rotation offset"
            value={toDeg(c.offsetAngle)}
            step={1}
            suffix="°"
            onChange={(v, phase) => liveSet(c.id, 'offsetAngle', toRad(v), phase)}
            onCancel={onCancel}
          />
        </Keyed>
      )}
      {c.type === 'scale' && (
        <div className="constraint-checks">
          {([
            ['copyX', 'X', c.copyX],
            ['copyY', 'Y', c.copyY],
          ] as const).map(([key, label, checked]) => (
            <label key={key} className="constraint-check">
              <input type="checkbox" checked={checked} onChange={(e) => setProp(c.id, key, e.target.checked)} />
              {label}
            </label>
          ))}
        </div>
      )}
      {c.type === 'distance' && (
        <>
          <Keyed toggle={diamond(keying, [c.id], 'distance', 'distance')}>
            <NumberField
              label="Dist"
              ariaLabel="Distance"
              value={c.distance}
              min={0}
              step={1}
              onChange={(v, phase) => liveSet(c.id, 'distance', Math.max(0, v), phase)}
              onCancel={onCancel}
            />
          </Keyed>
          <div className="constraint-row">
            <span>Mode</span>
            <select
              aria-label="Distance mode"
              value={c.distanceMode}
              onChange={(e) => {
                setProp(c.id, 'distanceMode', e.target.value as DistanceMode);
                e.currentTarget.blur();
              }}
            >
              <option value="limit">limit</option>
              <option value="min">min</option>
              <option value="max">max</option>
            </select>
          </div>
        </>
      )}
      {c.type === 'followPath' && (
        <>
          <Keyed toggle={diamond(keying, [c.id], 'pathOffset', 'path offset')}>
            <NumberField
              label="Offset"
              ariaLabel="Path offset"
              value={c.pathOffset}
              step={0.05}
              onChange={(v, phase) => liveSet(c.id, 'pathOffset', v, phase)}
              onCancel={onCancel}
            />
          </Keyed>
          <div className="constraint-checks">
            <label className="constraint-check">
              <input
                type="checkbox"
                checked={c.orient}
                onChange={(e) => setProp(c.id, 'orient', e.target.checked)}
              />
              Orient
            </label>
          </div>
          <Keyed toggle={diamond(keying, [c.id], 'offsetAngle', 'follow angle')}>
            <NumberField
              label="Angle"
              ariaLabel="Follow path angle"
              value={toDeg(c.offsetAngle)}
              step={1}
              suffix="°"
              onChange={(v, phase) => liveSet(c.id, 'offsetAngle', toRad(v), phase)}
              onCancel={onCancel}
            />
          </Keyed>
        </>
      )}
    </div>
  );
}

/** Inspector section for rig constraints attached to a single selected node. */
export function ConstraintsSection({
  live,
  edit,
  core,
  nodeId,
  isBone,
  rig,
  keying,
  onError,
}: {
  live: LiveEdit;
  edit: Edit;
  core: ConstraintsCore;
  nodeId: number;
  isBone: boolean;
  rig: RigInfo;
  keying: Keying | null;
  onError?: (e: unknown) => void;
}) {
  const mine = rig.constraints.filter((c) => c.parentId === nodeId);
  const options = buildTargetOptions(core, nodeId);
  const ik2 = targetsForKind(core, options, rig.bones, nodeId, 'ik', 2);
  const ik1 = ik2.length > 0 ? ik2 : targetsForKind(core, options, rig.bones, nodeId, 'ik', 1);
  const defaultIkChain = ik2.length > 0 ? 2 : 1;
  const followTargets = targetsForKind(core, options, rig.bones, nodeId, 'followPath', 1);

  const runApply = (cmds: Command[]) => edit(() => {
    try {
      core.apply(cmds);
    } catch (e) {
      if (onError) onError(e);
      else throw e;
    }
  });

  const cancel = () => live.cancel();
  const change = liveChange(edit, live);
  const liveSet = (id: number, key: string, value: JsonValue, phase: Phase) => {
    try {
      change(() => [{ op: 'set', id, key, value }], phase);
    } catch (e) {
      if (onError) onError(e);
      else throw e;
    }
  };

  const addKind = (type: ConstraintInfo['type']) => {
    const list = type === 'ik'
      ? ik1
      : type === 'followPath'
        ? followTargets
        : options;
    const first = list[0];
    if (!first) return;
    runApply([{ op: 'addConstraint', parentId: nodeId, targetId: first.id, kind: defaultKind(type, defaultIkChain) }]);
  };

  const addChoices: [ConstraintInfo['type'], string, boolean][] = [
    ...(isBone ? [['ik', 'IK', ik1.length === 0] as [ConstraintInfo['type'], string, boolean]] : []),
    ['transform', 'Transform', options.length === 0],
    ['rotation', 'Rotation', options.length === 0],
    ['scale', 'Scale', options.length === 0],
    ['distance', 'Distance', options.length === 0],
    ['followPath', 'Follow path', followTargets.length === 0],
  ];

  const cardTargets = (c: ConstraintInfo) => {
    if (c.type === 'followPath') return followTargets;
    if (c.type === 'ik') return targetsForKind(core, options, rig.bones, nodeId, 'ik', c.chainCount);
    return options;
  };

  return (
    <div className="paint constraints-section">
      <header>
        <span>Constraints</span>
        <select
          className="constraint-add"
          aria-label="Add constraint"
          value=""
          onChange={(e) => {
            const v = e.target.value as ConstraintInfo['type'] | '';
            e.currentTarget.blur();
            if (v) addKind(v);
          }}
        >
          <option value="" disabled>+ Constraint</option>
          {addChoices.map(([k, label, disabled]) => (
            <option key={k} value={k} disabled={disabled}>{label}</option>
          ))}
        </select>
      </header>
      {mine.length > 0 && (
        <div className="constraints-list">
          {mine.map((c) => (
            <ConstraintCard
              key={c.id}
              c={c}
              targets={cardTargets(c)}
              liveSet={liveSet}
              setProp={(id, key, value) => runApply([value === null ? { op: 'unset', id, key } : { op: 'set', id, key, value }])}
              onCancel={cancel}
              onDelete={(id) => runApply([{ op: 'delete', id }])}
              keying={keying}
            />
          ))}
        </div>
      )}
    </div>
  );
}
