import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/bridge/native_instance.dart';
import 'package:vbie_flutter/src/render/debug_dump.dart';

final Object skip = Platform.environment['VBIE_FFI_LIB'] == null ? 'VBIE_FFI_LIB not set' : false;

Uint8List bounce() => File('../../fixtures/bounce.vbie.json').readAsBytesSync();

NativeInstance button() => NativeInstance.load(
  File('../../fixtures/button.vbie.json').readAsBytesSync(),
  stateMachine: 'Button',
);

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

  test('layout fit reflows to the view aspect and restores the authored fit', () {
    final inst = NativeInstance.load(File('../../fixtures/auto-layout.vbie.json').readAsBytesSync());
    addTearDown(inst.dispose);
    String draw(VbieFit fit) => debugDump(inst.drawList(640, 160, fit));
    const authored = 'SAVE\nTRANSFORM 1.000 0.000 0.000 1.000 160.000 0.000';
    expect(draw(VbieFit.contain), contains(authored));
    final responsive = draw(VbieFit.layout);
    expect(responsive, contains('UPDATE_PATH'));
    expect(responsive, contains('SAVE\nTRANSFORM 1.000 0.000 0.000 1.000 0.000 0.000'));
    expect(draw(VbieFit.contain), contains(authored));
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

  test('inputs round trip', () {
    final inst = button();
    addTearDown(inst.dispose);
    expect(inst.setBool('hover', true), isTrue);
    expect(inst.getBool('hover'), isTrue);
    expect(inst.setBool('nope', true), isFalse);
    expect(inst.getNumber('hover'), isNull);
    expect(inst.setNumber('hover', 1), isFalse);
    expect(inst.fireTrigger('success'), isTrue);
    expect(inst.inputs(), const [
      VbieBoolInput('hover', true),
      VbieBoolInput('pressed', false),
      VbieTriggerInput('success'),
    ]);
  }, skip: skip);

  test('pointer and events', () {
    final inst = button();
    addTearDown(inst.dispose);
    inst.drawList(200, 200, VbieFit.contain);
    expect(inst.pointer(VbiePointer.move, 100, 100), isTrue);
    expect(inst.pointer(VbiePointer.down, 100, 100), isTrue);
    inst.advance(0.1);
    inst.advance(0.1);
    expect(inst.events(), contains(const VbieEvent('press', '')));
    expect(inst.events(), isEmpty);
  }, skip: skip);

  test('reset clears inputs', () {
    final inst = button();
    addTearDown(inst.dispose);
    inst.setBool('hover', true);
    inst.reset();
    expect(inst.getBool('hover'), isFalse);
  }, skip: skip);

  test('setText and getText round trip and restore on reset', () {
    const doc = '''
    {
      "format": "vbie",
      "version": { "major": 1, "minor": 2 },
      "minRuntime": { "major": 1, "minor": 2 },
      "objects": [
        { "type": "Artboard", "id": 1, "name": "Main", "width": 200, "height": 100 },
        { "type": "Text", "id": 2, "parentId": 1, "name": "Title", "width": 160, "height": 40 },
        { "type": "TextRun", "id": 3, "parentId": 2, "name": "label", "text": "Hello", "color": "#FF000000" }
      ]
    }
    ''';
    final inst = NativeInstance.load(Uint8List.fromList(utf8.encode(doc)));
    addTearDown(inst.dispose);
    expect(inst.getText('label'), 'Hello');
    expect(inst.getText('missing'), isNull);
    expect(inst.setText('label', 'Xin chào'), isTrue);
    expect(inst.getText('label'), 'Xin chào');
    expect(inst.setText('label', ''), isTrue);
    expect(inst.getText('label'), '');
    expect(inst.setText('missing', 'ignored'), isFalse);
    inst.reset();
    expect(inst.getText('label'), 'Hello');
  }, skip: skip);
}
