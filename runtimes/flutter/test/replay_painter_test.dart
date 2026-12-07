import 'dart:io';
import 'dart:typed_data';
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/render/decoder.dart';
import 'package:vbie_flutter/src/render/path_cache.dart';
import 'package:vbie_flutter/src/render/replay_painter.dart';

List<Command> golden(String t) =>
    decode(File('../../fixtures/golden/bounce/$t.bin').readAsBytesSync());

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
    replay(canvas, [const Save(), const FillSolid(9, 0xff000000, 0), const Restore()], PathCache());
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

  test('DefinePath with too few points does not throw', () {
    final cache = PathCache()
      ..define(DefinePath(2, Uint8List.fromList([0, 2]), Float32List.fromList([0, 0, 1, 1])));
    expect(cache[2], isNotNull);
  });
}
