import 'dart:io';
import 'dart:typed_data';
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/render/image_cache.dart';
import 'package:vbie_flutter/src/render/path_cache.dart';
import 'package:vbie_flutter/src/render/replay_painter.dart';

import 'pixels.dart';

final fixtures = Directory('../../fixtures');
final goldenImg = Directory('${fixtures.path}/golden-img');

Future<(Uint8List, int, int)> rgba(Image image) async => (
  (await image.toByteData(format: ImageByteFormat.rawStraightRgba))!.buffer.asUint8List(),
  image.width,
  image.height,
);

void main() {
  test('pixels count beyond', () {
    Uint8List px(List<int> v) => Uint8List.fromList(v);
    final base = px([10, 20, 30, 255, 0, 0, 0, 0]);
    expect(countBeyond(base, px(base), 8), 0);
    expect(countBeyond(base, px([18, 20, 30, 255, 0, 0, 0, 0]), 8), 0);
    expect(countBeyond(base, px([19, 20, 30, 255, 0, 0, 0, 0]), 8), 1);
    expect(countBeyond(px([255, 0, 0, 0]), px([0, 0, 0, 0]), 8), 0);
    expect(countBeyond(px([255, 0, 0, 128]), px([0, 0, 0, 128]), 8), 1);
  });

  test('pixels passes', () {
    expect(passes(200, 200, 200, defaultTolerance), isTrue);
    expect(passes(201, 200, 200, defaultTolerance), isFalse);
  });

  test('tolerance rejects bad overrides', () {
    final ok = {'maxChannelDiff': 8, 'maxBeyondPermille': 9, 'reason': 'x'};
    expect(tolerance('x', {'x': ok}), (maxChannelDiff: 8, maxBeyondPermille: 9));
    expect(tolerance('y', {'x': ok}), defaultTolerance);
    expect(
      () => tolerance('x', {
        'x': {'maxChannelDiff': 8, 'maxBeyondPermile': 9},
      }),
      throwsFormatException,
    );
    expect(
      () => tolerance('x', {
        'x': {'maxBeyondPermille': 9},
      }),
      throwsFormatException,
    );
    expect(
      () => tolerance('x', {
        'x': {'maxChannelDiff': 8, 'maxBeyondPermille': 'a'},
      }),
      throwsFormatException,
    );
    expect(() => tolerance('x', {'x': 3}), throwsFormatException);
  });

  final cases = [
    for (final d in goldenImg.listSync().whereType<Directory>())
      for (final f in d.listSync().whereType<File>().where((f) => f.path.endsWith('.png')))
        (
          d.uri.pathSegments.where((s) => s.isNotEmpty).last,
          f.uri.pathSegments.last.replaceAll('.png', ''),
        ),
  ]..sort((a, b) => '${a.$1}${a.$2}'.compareTo('${b.$1}${b.$2}'));

  test('has 40 cases and valid override keys', () {
    expect(cases, hasLength(40));
    final dirs = {for (final c in cases) c.$1};
    for (final k in overrides().keys) {
      expect(dirs.contains(k), isTrue, reason: k);
    }
  });

  for (final (dir, t) in cases) {
    test('$dir $t matches the reference', () async {
      final codec = await instantiateImageCodec(
        File('${goldenImg.path}/$dir/$t.png').readAsBytesSync(),
      );
      final (want, w, h) = await rgba((await codec.getNextFrame()).image);
      codec.dispose();

      final list = File('${fixtures.path}/golden/$dir/$t.bin').readAsBytesSync();
      final paths = PathCache();
      final images = VbieImageCache();
      replay(Canvas(PictureRecorder()), list, paths, images); // defines paths, starts decodes
      await images.ready;
      final recorder = PictureRecorder();
      replay(Canvas(recorder), list, paths, images);
      final (got, _, _) = await rgba(await recorder.endRecording().toImage(w, h));

      final tol = tolerance(dir);
      final beyond = countBeyond(got, want, tol.maxChannelDiff);
      expect(passes(beyond, w, h, tol), isTrue, reason: '$beyond pixels beyond');
    });
  }
}
