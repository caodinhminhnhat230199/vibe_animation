import { useMemo, useRef } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import type { BooleanKind, Bounds, Command, JsonValue, Matrix, PropInfo, ShapeInfo } from '../core/types';
import { AlignBar } from './AlignBar';
import { alignCommands, flipCommands, type AlignOp } from './align';
import { designFields, positionMatrix } from './design';
import { LiveEdit, type Phase } from '../core/live';
import { rotateAbout } from '../tools/handles';
import { NumberField, type Relative } from './NumberField';
import { EffectsSection } from './EffectsSection';
import { LayerEffect } from './LayerEffect';
import { ConstraintsSection } from './ConstraintsSection';
import { liveChange, PaintSection } from './PaintSection';
import { RigSection } from './RigSection';
import { selectedSkins } from '../tools/weights';
import { TextSection } from './TextSection';
import { LayoutSection } from './LayoutSection';
import type { KeyContext } from './keys';
import { diamond, Keyed, type Keying } from './KeyToggle';

export type DesignCore = Pick<EditorCore, 'bounds' | 'props' | 'shape' | 'fonts' | 'text' | 'rig' | 'tree' | 'geometryShapes' | 'apply' | 'begin' | 'commit' | 'rollback'> & Partial<Pick<EditorCore, 'artboard' | 'effects' | 'layout'>>;

const BLEND_MODES = [
  'normal', 'multiply', 'screen', 'overlay', 'darken', 'lighten',
  'colorDodge', 'colorBurn', 'hardLight', 'softLight', 'difference', 'exclusion',
];
const RADIUS_GEOMETRY = new Set(['Rect', 'Polygon', 'Star']);

/** The one geometry id whose corner radius the panel edits, or null (Call 18: one Shape, one Rect/Polygon/Star). */
function radiusTarget(shape: ShapeInfo | null): number | null {
  const geometry = shape?.geometry ?? [];
  return geometry.length === 1 && RADIUS_GEOMETRY.has(geometry[0].type) ? geometry[0].id : null;
}

/** A numeric prop's value, null when mixed (the core sends null then) or absent. */
const num = (p: PropInfo | undefined) => (typeof p?.value === 'number' ? p.value : null);

/**
 * Transform, opacity, blend and corner radius of the selection (Call 18), then fills and strokes of one Shape
 * (Call 19). Every change runs through `edit` (it finishes the active tool first) and one LiveEdit, whose builders
 * read the document at call time: a scrub rebuilds from the start state after each rollback. In Animate mode (`keys`)
 * animatable fields get a ◆ toggle (Call 12); W/H do not, as they map to geometry size or scale.
 */
export function DesignPanel({ core, selection, revision, edit, keys = null, onError, onSelect, onPaintWeights }: {
  core: DesignCore; selection: number[]; revision: number; edit: Edit; keys?: KeyContext | null; onError?: (e: unknown) => void; onSelect?: (ids: number[]) => void; onPaintWeights?: () => void;
}) {
  const live = useMemo(() => new LiveEdit(core), [core]);
  // A live edit keeps its targets: finishing a pen session on the first preview selects the new path.
  const held = useRef(selection);
  if (!live.open) held.current = selection;
  const ids = held.current;
  const view = useMemo(() => {
    if (ids.length === 0) return null;
    const props = core.props(ids);
    const isText = ids.length === 1 && 'align' in props;
    const isBone = ids.length === 1 && 'boneLength' in props;
    const isSingleNode = ids.length === 1 && 'x' in props && 'opacity' in props;
    // Paint and corner radius need exactly one Shape (Text owns `blendMode`; Bone owns `boneLength`).
    const shape = ids.length === 1 && 'blendMode' in props && !isText && !isBone ? core.shape(ids[0]) : null;
    const text = isText ? core.text(ids[0]) : null;
    const pointsPaths = shape?.geometry.filter((g) => g.type === 'PointsPath').map((g) => g.id) ?? [];
    const rig = isSingleNode || pointsPaths.length > 0 ? core.rig() : null;
    const skinned = rig !== null && selectedSkins(core, ids, rig).length > 0;
    const bone = isBone && rig ? rig.bones.find((b) => b.id === ids[0]) ?? null : null;
    const radius = radiusTarget(shape);
    const radiusValue = radius === null ? null : num(core.props([radius]).cornerRadius);
    const effectStack = isSingleNode && core.effects ? core.effects(ids[0]) : [];
    const layoutInfo = isSingleNode && core.layout ? core.layout(ids[0]) : null;
    return { fields: designFields(core.bounds(ids)), props, radius, radiusValue, shape, text, rig, bone, skinned, isBone, isSingleNode, pointsPaths, effectStack, layoutInfo };
  }, [core, ids, revision]); // revision: re-query on every document change
  if (!view) return null;

  const { fields, props, radius, radiusValue, shape, text, rig, bone, skinned, isBone, isSingleNode, pointsPaths, effectStack, layoutInfo } = view;
  const opacity = num(props.opacity);
  const set = (targets: number[], key: string, value: JsonValue): Command[] => targets.map((id) => ({ op: 'set', id, key, value }));
  const panelChange = liveChange(edit, live);
  const change = (build: (v: number, rel?: Relative) => Command[]) => (v: number, phase: Phase, rel?: Relative) =>
    panelChange(() => build(v, rel), phase);
  // Mixed scrub (controller ruling): each id moves by the delta from its own start value, clamped to 0–100 %.
  const opacityOf = (id: number) => (num(core.props([id]).opacity) ?? 1) * 100;
  const setOpacity = (v: number, rel?: Relative) => ids.flatMap((id) =>
    set([id], 'opacity', (rel ? Math.min(100, Math.max(0, opacityOf(id) + rel.delta)) : v) / 100));
  const withBounds = (f: (b: Bounds, v: number) => Command[]) => (v: number) => {
    const b = core.bounds(ids);
    return b ? f(b, v) : [];
  };
  const transform = (m: (b: Bounds, v: number) => Matrix) =>
    withBounds((b, v): Command[] => [{ op: 'transform', ids, matrix: m(b, v) }]);
  // ⟳ on one node sets `rotation` by the turn the field shows (P2c fix-wave ruling): in Animate mode `keyed` keys it,
  // so 180° and 360° key a real turn (a matrix cannot tell 360° from 0°). It turns about the node's origin. Several
  // nodes turn as one about the box centre.
  const rotate = withBounds((b, deg): Command[] => {
    if (ids.length > 1) {
      const delta = (-deg * Math.PI) / 180 - b.obb.rotation;
      const steps = Math.max(1, Math.ceil(Math.abs(delta) / (Math.PI * 0.6)));
      const [[x0, y0], , [x2, y2]] = b.obb.corners;
      const sub = rotateAbout([(x0 + x2) / 2, (y0 + y2) / 2], delta / steps);
      return Array.from({ length: steps }, () => ({ op: 'transform' as const, ids, matrix: sub }));
    }
    const turn = (-deg * Math.PI) / 180 - b.obb.rotation;
    return set(ids, 'rotation', (num(core.props(ids).rotation) ?? 0) + turn);
  });
  const cancel = () => live.cancel();
  const k: Keying | null = keys && { keys, core, edit };
  const onAlign = (op: AlignOp) => {
    edit(() => {
      const boxes = ids
        .map((id) => {
          const b = core.bounds([id]);
          return b ? { id, aabb: b.aabb } : null;
        })
        .filter((x): x is { id: number; aabb: [number, number, number, number] } => x !== null);
      const ab = core.artboard?.();
      const ref: [number, number, number, number] | null = ab ? [0, 0, ab.width, ab.height] : null;
      const cmds = alignCommands(boxes, ref, op);
      if (cmds.length > 0) core.apply(cmds);
    });
  };

  const onBoolean = (kind: BooleanKind) => {
    edit(() => {
      const created = core.apply([{ op: 'booleanOp', ids, kind }]);
      if (created.length > 0) onSelect?.(created);
    });
  };
  const canBoolean = ids.length >= 2 && 'blendMode' in props && !('align' in props) && !('boneLength' in props);

  return (
    <div className="design-fields">
      {fields && <AlignBar count={ids.length} onAlign={onAlign} onFlip={(axis) => edit(() => void core.apply(flipCommands(core.bounds(ids), ids, axis)))} />}
      {canBoolean && (
        <div className="boolean-bar" role="toolbar" aria-label="Path boolean operations">
          {([
            ['union', 'Union'],
            ['subtract', 'Subtract'],
            ['intersect', 'Intersect'],
            ['exclude', 'Exclude'],
          ] as const).map(([kind, label]) => (
            <button key={kind} type="button" onClick={() => onBoolean(kind)}>
              {label}
            </button>
          ))}
        </div>
      )}
      {fields && <>
        <Keyed toggle={diamond(k, ids, 'x')}>
          <NumberField label="X" value={fields.x} onCancel={cancel} onChange={change(transform((b, v) => positionMatrix(b, 'x', v)))} />
        </Keyed>
        <Keyed toggle={diamond(k, ids, 'y')}>
          <NumberField label="Y" value={fields.y} onCancel={cancel} onChange={change(transform((b, v) => positionMatrix(b, 'y', v)))} />
        </Keyed>
        <NumberField label="W" value={fields.w} min={0.01} onCancel={cancel} onChange={change((width) => [{ op: 'setSize', ids, width }])} />
        <NumberField label="H" value={fields.h} min={0.01} onCancel={cancel} onChange={change((height) => [{ op: 'setSize', ids, height }])} />
        <Keyed toggle={diamond(k, ids, 'rotation')}>
          <NumberField label="⟳" value={fields.rotation} suffix="°" onCancel={cancel} onChange={change(rotate)} />
        </Keyed>
      </>}
      {props.opacity && (
        <Keyed toggle={diamond(k, ids, 'opacity')}>
          <NumberField
            label="Opacity" value={opacity === null ? null : opacity * 100}
            min={0} max={100} suffix="%" onCancel={cancel} onChange={change(setOpacity)}
          />
        </Keyed>
      )}
      {radius !== null && (
        <Keyed toggle={diamond(k, [radius], 'cornerRadius')}>
          <NumberField
            label="Corner radius" value={radiusValue} min={0} onCancel={cancel}
            onChange={change((v) => set([radius], 'cornerRadius', v))}
          />
        </Keyed>
      )}
      {props.blendMode && (
        <label className="field blend">
          <span>Blend</span>
          <select
            aria-label="Blend" value={props.blendMode.mixed ? '' : String(props.blendMode.value)}
            onChange={(e) => {
              const mode = e.target.value;
              panelChange(() => set(ids, 'blendMode', mode), 'commit');
              e.currentTarget.blur(); // a focused select would take the next letter key as a new mode
            }}
          >
            {props.blendMode.mixed && <option value="" disabled>Mixed</option>}
            {BLEND_MODES.map((m) => <option key={m} value={m}>{m}</option>)}
          </select>
        </label>
      )}
      {props.maskMode && props.invert && (
        <>
          <label className="field mask">
            <span>Mask</span>
            <select
              aria-label="Mask"
              value={props.maskMode.mixed ? '' : String(props.maskMode.value)}
              onChange={(e) => {
                const mode = e.target.value;
                panelChange(
                  () => mode === 'none'
                    ? ids.flatMap((id) => [{ op: 'unset', id, key: 'maskMode' }, { op: 'unset', id, key: 'invert' }])
                    : set(ids, 'maskMode', mode),
                  'commit',
                );
                e.currentTarget.blur();
              }}
            >
              {props.maskMode.mixed && <option value="" disabled>Mixed</option>}
              <option value="none">None</option>
              <option value="alpha">Alpha</option>
              <option value="luminance">Luminance</option>
            </select>
          </label>
          {(props.maskMode.mixed || props.maskMode.value !== 'none') && (
            <label className="field mask-invert">
              <span>Invert</span>
              <input
                ref={(el) => { if (el) el.indeterminate = Boolean(props.invert?.mixed); }}
                type="checkbox"
                aria-label="Invert"
                checked={!props.invert.mixed && props.invert.value === true}
                onChange={(e) => {
                  const checked = e.currentTarget.checked;
                  panelChange(
                    () => checked
                      ? set(ids, 'invert', true)
                      : ids.map((id) => ({ op: 'unset', id, key: 'invert' })),
                    'commit',
                  );
                }}
              />
            </label>
          )}
        </>
      )}
      {shape && <PaintSection live={live} edit={edit} info={shape} shapeId={ids[0]} keying={k} />}
      {shape && <EffectsSection live={live} edit={edit} info={shape} keying={k} />}
      <LayerEffect props={props} ids={ids} live={live} edit={edit} keying={k} stack={effectStack} />
      {rig && <RigSection live={live} edit={edit} core={core} rig={rig} bone={bone} pointsPaths={pointsPaths} keying={k} />}
      {skinned && onPaintWeights && (
        <section className="paint rig-section"><header><span>Bone weights</span><button type="button" title="Paint which bone moves which part (⇧B)" onClick={onPaintWeights}>Paint weights</button></header></section>
      )}
      {isSingleNode && rig && (
        <ConstraintsSection live={live} edit={edit} core={core} nodeId={ids[0]} isBone={isBone} rig={rig} keying={k} onError={onError} />
      )}
      {text && <TextSection live={live} edit={edit} core={core} info={text} keying={k} onError={onError} />}
      {isSingleNode && layoutInfo && <LayoutSection core={core} nodeId={ids[0]} info={layoutInfo} edit={edit} />}
    </div>
  );
}
