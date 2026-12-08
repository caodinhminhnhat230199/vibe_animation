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
}
