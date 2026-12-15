import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/generated/schema.dart';

void main() {
  test('generated keys', () {
    expect(TypeKey.cubicInterpolator, 303);
    expect(PropertyKey.fillRule, 200);
    expect(FillRule.evenodd, 1);
  });

  test('p1b keys', () {
    expect(TypeKey.springInterpolator, 307);
    expect(Easing.easeInOut, 2);
  });

  test('p3a keys', () {
    expect(TypeKey.stateMachine, 400);
    expect(ListenerEvent.move, 4);
  });

  test('p3c mask keys', () {
    expect(PropertyKey.maskMode, 115);
    expect(PropertyKey.invert, 116);
    expect(MaskMode.none, 0);
    expect(MaskMode.alpha, 1);
    expect(MaskMode.luminance, 2);
  });

  test('p4a text keys', () {
    expect(TypeKey.fontAsset, 500);
    expect(TypeKey.text, 501);
    expect(TypeKey.textRun, 502);
    expect(PropertyKey.align, 500);
    expect(PropertyKey.fontSize, 507);
    expect(TextAlign.center, 1);
    expect(TextWrap.wrap, 1);
    expect(TextOverflow.clip, 1);
  });

  test('p4b rig keys', () {
    expect(TypeKey.bone, 600);
    expect(TypeKey.skin, 601);
    expect(TypeKey.skinBone, 602);
    expect(TypeKey.vertexWeight, 603);
    expect(PropertyKey.boneLength, 600);
    expect(PropertyKey.bindTX, 605);
    expect(PropertyKey.boneId, 607);
    expect(PropertyKey.weight, 608);
  });

  test('p4c constraint keys', () {
    expect(TypeKey.iKConstraint, 604);
    expect(TypeKey.transformConstraint, 605);
    expect(TypeKey.rotationConstraint, 606);
    expect(TypeKey.scaleConstraint, 607);
    expect(TypeKey.distanceConstraint, 608);
    expect(TypeKey.followPathConstraint, 609);
    expect(PropertyKey.constraintTargetId, 609);
    expect(PropertyKey.strength, 610);
    expect(PropertyKey.chainCount, 612);
    expect(PropertyKey.distanceMode, 619);
    expect(PropertyKey.pathOffset, 620);
    expect(PropertyKey.orient, 621);
    expect(DistanceMode.max, 2);
  });
}
