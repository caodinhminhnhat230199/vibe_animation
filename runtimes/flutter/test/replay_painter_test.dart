import 'dart:io';
import 'dart:typed_data';
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/render/path_cache.dart';
import 'package:vbie_flutter/src/render/replay_painter.dart';

Uint8List golden(String t) => File('../../fixtures/golden/bounce/$t.bin').readAsBytesSync();

/// Records which Canvas methods were called.
class _SpyCanvas implements Canvas {
  final calls = <Symbol>[];
  @override
  dynamic noSuchMethod(Invocation invocation) => calls.add(invocation.memberName);
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('replays t0500 on a real canvas and paints the rotated rect', () async {
    final recorder = PictureRecorder();
    replay(Canvas(recorder), golden('t0500'), PathCache());
    final image = await recorder.endRecording().toImage(200, 200);
    final data = (await image.toByteData())!;
    int rgba(int x, int y) => data.getUint32((y * 200 + x) * 4);
    // t0500 rotates the 100x50 rect by 90 degrees around (100, 100): x 75..125, y 50..150.
    expect(rgba(100, 100), 0x3b5bdbff);
    expect(rgba(100, 60), 0x3b5bdbff);
    expect(rgba(60, 100), 0);
  });

  test('FillSolid with an undefined path id is skipped', () {
    final canvas = _SpyCanvas();
    replay(
      canvas,
      Uint8List.fromList([0x02, 0x05, 9, 0, 0, 0, 0, 0, 0, 0xff, 0, 0x03]),
      PathCache(),
    );
    expect(canvas.calls, [#save, #restore]);
  });

  test('cleared cache is rebuilt from a draw list with DefinePath', () {
    final cache = PathCache();
    replay(_SpyCanvas(), golden('t0500'), cache);
    expect(cache[1], isNotNull);
    cache.clear();
    expect(cache[1], isNull);
    final canvas = _SpyCanvas();
    replay(canvas, golden('t0500'), cache);
    expect(cache[1], isNotNull);
    expect(canvas.calls, contains(#drawPath));
  });

  test('a path stops at the first verb that lacks points', () {
    final b = ByteData(1 + 4 + 4 + 4 + 4 + 32);
    var p = 0;
    b.setUint8(p++, 0x01);
    b.setUint32(p, 1, Endian.little);
    b.setUint32(p + 4, 4, Endian.little);
    p += 8;
    for (final v in [0, 1, 1, 2]) {
      b.setUint8(p++, v);
    }
    b.setUint32(p, 4, Endian.little);
    p += 4;
    for (final v in [0, 0, 4, 0, 4, 4, 9, 9]) {
      b.setFloat32(p, v.toDouble(), Endian.little);
      p += 4;
    }
    final cache = PathCache();
    replay(_SpyCanvas(), b.buffer.asUint8List(), cache);
    // Using the lone point would give (0, 0, 9, 9).
    expect(cache[1]!.getBounds(), const Rect.fromLTRB(0, 0, 4, 4));
  });
}
