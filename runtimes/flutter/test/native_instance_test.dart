import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/bridge/native_instance.dart';
import 'package:vbie_flutter/src/render/debug_dump.dart';

final Object skip = Platform.environment['VBIE_FFI_LIB'] == null ? 'VBIE_FFI_LIB not set' : false;

Uint8List bounce() => File('../../fixtures/bounce.vbie.json').readAsBytesSync();

bool hasDefinePath(Uint8List bytes) => debugDump(bytes).contains('DEFINE_PATH');

void main() {
  test('advance(0.5) then drawList matches the t0500 golden', () {
    final inst = NativeInstance.load(bounce());
    addTearDown(inst.dispose);
    expect(inst.advance(0.5), isTrue);
    expect(
      inst.drawList(200, 200, VbieFit.contain),
      File('../../fixtures/golden/bounce/t0500.bin').readAsBytesSync(),
    );
  }, skip: skip);

  test('malformed JSON throws VbieException with the parse code', () {
    expect(
      () => NativeInstance.load(Uint8List.fromList(utf8.encode('{'))),
      throwsA(
        isA<VbieException>()
            .having((e) => e.code, 'code', 1)
            .having((e) => e.message, 'message', isNotEmpty),
      ),
    );
  }, skip: skip);

  test('unknown artboard throws VbieException with the not-found code', () {
    expect(
      () => NativeInstance.load(bounce(), artboard: 'Nope'),
      throwsA(isA<VbieException>().having((e) => e.code, 'code', 3)),
    );
  }, skip: skip);

  test('invalidatePaths makes the next drawList re-send DefinePath', () {
    final inst = NativeInstance.load(bounce());
    addTearDown(inst.dispose);
    expect(hasDefinePath(inst.drawList(200, 200, VbieFit.contain)), isTrue);
    expect(hasDefinePath(inst.drawList(200, 200, VbieFit.contain)), isFalse);
    inst.invalidatePaths();
    expect(hasDefinePath(inst.drawList(200, 200, VbieFit.contain)), isTrue);
  }, skip: skip);

  test('zero-size view gives an empty draw list; dispose is idempotent', () {
    final inst = NativeInstance.load(bounce());
    expect(inst.drawList(0, 0, VbieFit.cover), isEmpty);
    inst.dispose();
    inst.dispose();
    expect(inst.drawList(200, 200, VbieFit.contain), isEmpty);
  }, skip: skip);
}
