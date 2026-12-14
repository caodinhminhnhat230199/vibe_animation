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
}
