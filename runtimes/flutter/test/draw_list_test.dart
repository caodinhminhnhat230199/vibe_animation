import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/render/debug_dump.dart';

const fixtures = '../../fixtures';

Iterable<String> lines(String name) =>
    File('$fixtures/$name')
        .readAsLinesSync()
        .map((l) => l.trim())
        .where((l) => l.isNotEmpty && !l.startsWith('#'));

Uint8List hexBytes(String h) => Uint8List.fromList([
  for (var i = 0; i < h.length; i += 2) int.parse(h.substring(i, i + 2), radix: 16),
]);

void main() {
  test('contract matches rust', () {
    final bin = File('$fixtures/golden/contract/drawlist.bin').readAsBytesSync();
    final txt = File('$fixtures/golden/contract/drawlist.txt').readAsStringSync();
    expect(debugDump(bin), txt);
  });

  test('goldens match rust', () {
    var count = 0;
    for (final d in Directory('$fixtures/golden').listSync().whereType<Directory>()) {
      if (d.path.endsWith('/contract')) continue;
      for (final f in d.listSync().whereType<File>().where((f) => f.path.endsWith('.bin'))) {
        final txt = File('${f.path.substring(0, f.path.length - 4)}.txt').readAsStringSync();
        expect(debugDump(f.readAsBytesSync()), txt, reason: f.path);
        count++;
      }
    }
    expect(count, 120);
  });

  test('errors match rust', () {
    for (final line in lines('decode-errors.txt')) {
      final i = line.indexOf(' ');
      final hex = line.substring(0, i);
      expect(
        () => debugDump(hexBytes(hex)),
        throwsA(isA<FormatException>().having((e) => e.message, 'message', line.substring(i + 1))),
        reason: hex,
      );
    }
  });

  test('short points dump like rust', () {
    final bytes = hexBytes(
      '0101000000020000000002'
      '02000000'
      '0000803f'
      '00000040'
      '00004040'
      '00008040',
    );
    expect(debugDump(bytes), 'DEFINE_PATH 1 M 1.000 2.000 C 3.000 4.000\n');
  });

  test('formatNum matches shared vectors', () {
    for (final line in lines('debug-num-vectors.txt')) {
      final [hex, want] = line.split(' ');
      final v = (ByteData(4)..setUint32(0, int.parse(hex, radix: 16))).getFloat32(0);
      expect(formatNum(v), want, reason: hex);
    }
  });

  test('v1.1 mask opcodes match rust and reject bad mode', () {
    final bytes = hexBytes('10001112100111121002111210031112');
    expect(
      debugDump(bytes),
      'MASK_BEGIN alpha\n'
      'MASK_CONTENT\n'
      'MASK_END\n'
      'MASK_BEGIN luminance\n'
      'MASK_CONTENT\n'
      'MASK_END\n'
      'MASK_BEGIN alpha-inverted\n'
      'MASK_CONTENT\n'
      'MASK_END\n'
      'MASK_BEGIN luminance-inverted\n'
      'MASK_CONTENT\n'
      'MASK_END\n',
    );
    expect(
      () => debugDump(hexBytes('1004')),
      throwsA(isA<FormatException>().having((e) => e.message, 'message', 'unknown mask 4 at offset 1')),
    );
    expect(
      () => debugDump(hexBytes('10')),
      throwsA(
        isA<FormatException>().having((e) => e.message, 'message', 'buffer truncated at offset 1'),
      ),
    );
  });
}
