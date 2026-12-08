import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/render/debug_dump.dart';
import 'package:vbie_flutter/src/render/decoder.dart';

const goldenDir = '../../fixtures/golden/bounce';

void main() {
  test('golden matches rust', () {
    for (final t in ['t0000', 't0250', 't0500', 't1000']) {
      final bin = File('$goldenDir/$t.bin').readAsBytesSync();
      final txt = File('$goldenDir/$t.txt').readAsStringSync();
      expect(debugDump(decode(bin)), txt, reason: t);
    }
  });

  test('unknown opcode throws FormatException', () {
    expect(() => decode(Uint8List.fromList([0x02, 0x09])), throwsFormatException);
  });

  test('truncated command throws FormatException', () {
    // FILL_SOLID needs 9 payload bytes; give it 4.
    expect(() => decode(Uint8List.fromList([0x05, 1, 0, 0, 0])), throwsFormatException);
  });

  test('empty buffer decodes to no commands', () {
    expect(decode(Uint8List(0)), isEmpty);
  });

  test('formatNum matches shared vectors', () {
    final lines = File('../../fixtures/debug-num-vectors.txt')
        .readAsLinesSync()
        .map((l) => l.trim())
        .where((l) => l.isNotEmpty && !l.startsWith('#'));
    for (final line in lines) {
      final [hex, want] = line.split(' ');
      final bits = int.parse(hex, radix: 16);
      final v = (ByteData(4)..setUint32(0, bits)).getFloat32(0);
      expect(formatNum(v), want, reason: hex);
    }
  });
}
