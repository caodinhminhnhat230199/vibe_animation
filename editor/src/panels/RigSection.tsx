import { useState } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import type { LiveEdit, Phase } from '../core/live';
import type { BoneInfo, Command, RigInfo, SkinInfo, WeightIn } from '../core/types';
import { diamond, Keyed, type Keying } from './KeyToggle';
import { NumberField } from './NumberField';
import { liveChange } from './PaintSection';

export type RigCore = Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>;

function boneLabel(b: BoneInfo): string {
  return b.name || `Bone ${b.id}`;
}

function updatedWeights(
  current: readonly { boneId: number; weight: number }[],
  boneId: number,
  nextWeight: number,
): WeightIn[] {
  const map = new Map<number, number>();
  for (const w of current) map.set(w.boneId, w.weight);
  const clamped = Math.max(0, nextWeight);
  if (clamped > 0) map.set(boneId, clamped);
  else map.delete(boneId);
  return [...map.entries()]
    .map(([id, weight]) => ({ boneId: id, weight }));
}

export function RigSection({
  live,
  edit,
  core,
  rig,
  bone,
  pointsPaths,
  keying,
}: {
  live: LiveEdit;
  edit: Edit;
  core: RigCore;
  rig: RigInfo;
  bone: BoneInfo | null;
  pointsPaths: number[];
  keying: Keying | null;
}) {
  const panelChange = liveChange(edit, live);
  const change = (build: (v: number) => Command[]) => (v: number, phase: Phase) =>
    panelChange(() => build(v), phase);
  const cancel = () => live.cancel();
  const [selectedPath, setSelectedPath] = useState<number | null>(null);
  const pointsPathId = selectedPath !== null && pointsPaths.includes(selectedPath)
    ? selectedPath : pointsPaths[0] ?? null;

  const skin: SkinInfo | null = pointsPathId === null
    ? null
    : rig.skins.find((s) => s.pathId === pointsPathId) ?? null;

  const defaultPicked = skin ? skin.boneIds : rig.bones.slice(0, 64).map((b) => b.id);
  const syncKey = `${pointsPathId}:${skin ? `${skin.id}:${skin.boneIds.join(',')}` : 'none'}:${rig.bones.map((b) => b.id).join(',')}`;
  const [pickedState, setPickedState] = useState<{ key: string; ids: number[] }>({
    key: syncKey,
    ids: defaultPicked,
  });
  const picked = pickedState.key === syncKey ? pickedState.ids : defaultPicked;

  if (bone) {
    return (
      <section className="paint rig-section">
        <header><span>Bone</span></header>
        <Keyed toggle={diamond(keying, [bone.id], 'boneLength', 'Bone length')}>
          <NumberField
            label="Length"
            value={bone.boneLength}
            min={0.01}
            onCancel={cancel}
            onChange={change((v) => [{ op: 'set', id: bone.id, key: 'boneLength', value: v }])}
          />
        </Keyed>
      </section>
    );
  }

  if (pointsPathId === null || (rig.bones.length === 0 && !skin)) {
    return null;
  }

  const boneById = new Map(rig.bones.map((b) => [b.id, b]));
  const toggleBone = (id: number) => {
    if (!picked.includes(id) && picked.length >= 64) return;
    const next = picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id];
    setPickedState({ key: syncKey, ids: next });
  };
  const onBind = () => {
    if (picked.length === 0) return;
    edit(() => core.apply([{ op: 'bindSkin', pathId: pointsPathId, boneIds: picked }]));
  };
  const onUnbind = () => {
    if (!skin) return;
    const cmds: Command[] = [
      { op: 'delete', id: skin.id },
      ...skin.vertices.map((v): Command => ({ op: 'setVertexWeights', vertexId: v.id, weights: [] })),
    ];
    edit(() => core.apply(cmds));
  };

  return (
    <section className="paint rig-section">
      {pointsPaths.length > 1 && (
        <label className="field">
          <span>Path</span>
          <select aria-label="Skin path" value={pointsPathId ?? ''} onChange={(e) => {
            setSelectedPath(Number(e.currentTarget.value));
            e.currentTarget.blur();
          }}>
            {pointsPaths.map((id, index) => <option key={id} value={id}>Path {index + 1}</option>)}
          </select>
        </label>
      )}
      <header>
        <span>Skin</span>
        <span className="rig-actions">
          <button type="button" disabled={picked.length === 0} onClick={onBind}>
            {skin ? 'Rebind' : 'Bind'}
          </button>
          {skin && (
            <button type="button" onClick={onUnbind}>
              Unbind
            </button>
          )}
        </span>
      </header>
      {rig.bones.length > 0 && (
        <div className="rig-bones" role="group" aria-label="Bones">
          {rig.bones.map((b) => (
            <label key={b.id} className="rig-bone-pick">
              <input
                type="checkbox"
                checked={picked.includes(b.id)}
                disabled={!picked.includes(b.id) && picked.length >= 64}
                onChange={() => toggleBone(b.id)}
              />
              <span>{boneLabel(b)}</span>
            </label>
          ))}
        </div>
      )}
      {rig.bones.length > 64 && <span>Maximum 64 bones per skin</span>}
      {skin && skin.vertices.length > 0 && (
        <div className="rig-weights">
          {skin.vertices.map((v, vi) => (
            <div key={v.id} className="rig-vertex">
              <span className="rig-vertex-title">Vertex {vi + 1}</span>
              <div className="rig-vertex-fields">
                {skin.boneIds.map((bid) => {
                  const b = boneById.get(bid);
                  const bName = b ? boneLabel(b) : `Bone ${bid}`;
                  const weight = v.weights.find((w) => w.boneId === bid)?.weight ?? 0;
                  return (
                    <NumberField
                      key={bid}
                      label={bName}
                      ariaLabel={`Vertex ${vi + 1} ${bName}`}
                      value={weight}
                      disabled={weight === 0 && v.weights.length >= 4}
                      step={0.05}
                      min={0}
                      onCancel={cancel}
                      onChange={change((next) => [
                        {
                          op: 'setVertexWeights',
                          vertexId: v.id,
                          weights: updatedWeights(v.weights, bid, next),
                        },
                      ])}
                    />
                  );
                })}
              </div>
            </div>
          ))}
          <span>Maximum 4 weights per vertex</span>
        </div>
      )}
    </section>
  );
}
