import { describe, expect, it } from 'vitest';
import {
  BlendMode,
  ConditionOp,
  DistanceMode,
  FillRule,
  LoopMode,
  MaskMode,
  PropertyKey,
  TextAlign,
  TextOverflow,
  TextWrap,
  TypeKey,
} from '../src/generated/schema';

describe('schema', () => {
  it('generated_keys', () => {
    expect(TypeKey.Artboard).toBe(1);
    expect(PropertyKey.scaleX).toBe(7);
    expect(LoopMode.pingPong).toBe(2);
    expect(FillRule.evenodd).toBe(1);
  });
  it('p1b_keys', () => {
    expect(PropertyKey.blendMode).toBe(214);
    expect(BlendMode.exclusion).toBe(11);
    expect(TypeKey.Group).toBe(2);
  });
  it('p3a_keys', () => {
    expect(TypeKey.StateMachine).toBe(400);
    expect(PropertyKey.targetId).toBe(400);
    expect(ConditionOp.greaterOrEqual).toBe(5);
  });
  it('mask_keys', () => {
    expect(PropertyKey.maskMode).toBe(115);
    expect(PropertyKey.invert).toBe(116);
    expect(MaskMode.none).toBe(0);
    expect(MaskMode.alpha).toBe(1);
    expect(MaskMode.luminance).toBe(2);
  });
  it('text_keys', () => {
    expect(TypeKey.FontAsset).toBe(500);
    expect(TypeKey.Text).toBe(501);
    expect(TypeKey.TextRun).toBe(502);
    expect(PropertyKey.align).toBe(500);
    expect(PropertyKey.fontSize).toBe(507);
    expect(TextAlign.center).toBe(1);
    expect(TextWrap.wrap).toBe(1);
    expect(TextOverflow.clip).toBe(1);
  });
  it('rig_keys', () => {
    expect(TypeKey.Bone).toBe(600);
    expect(TypeKey.Skin).toBe(601);
    expect(TypeKey.SkinBone).toBe(602);
    expect(TypeKey.VertexWeight).toBe(603);
    expect(PropertyKey.boneLength).toBe(600);
    expect(PropertyKey.bindTX).toBe(605);
    expect(PropertyKey.boneId).toBe(607);
    expect(PropertyKey.weight).toBe(608);
  });
  it('p4c_constraint_keys', () => {
    expect(TypeKey.IKConstraint).toBe(604);
    expect(TypeKey.TransformConstraint).toBe(605);
    expect(TypeKey.RotationConstraint).toBe(606);
    expect(TypeKey.ScaleConstraint).toBe(607);
    expect(TypeKey.DistanceConstraint).toBe(608);
    expect(TypeKey.FollowPathConstraint).toBe(609);
    expect(PropertyKey.constraintTargetId).toBe(609);
    expect(PropertyKey.strength).toBe(610);
    expect(PropertyKey.chainCount).toBe(612);
    expect(PropertyKey.distanceMode).toBe(619);
    expect(PropertyKey.pathOffset).toBe(620);
    expect(PropertyKey.orient).toBe(621);
    expect(DistanceMode.max).toBe(2);
  });
});
