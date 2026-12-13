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

  test('has 48 cases and valid override keys', () {
    expect(cases, hasLength(48));
    final dirs = {for (final c in cases) c.$1};
    for (final k in overrides().keys) {
      expect(dirs.contains(k), isTrue, reason: k);
    }
  });

  for (final (dir, t) in cases) {
    test('$dir $t matches the reference', () async {
      final (beyond, ok) = await compareGolden(dir, t);
      expect(ok, isTrue, reason: '$beyond pixels beyond');
    });
  }

  final goldenScenario = Directory('${fixtures.path}/golden-scenario');
  final frames = [
    for (final d in goldenScenario.listSync().whereType<Directory>())
      for (final f in d.listSync().whereType<File>().where((f) => f.path.endsWith('.png')))
        (
          d.uri.pathSegments.where((s) => s.isNotEmpty).last,
          f.uri.pathSegments.last.replaceAll('.png', ''),
        ),
  ]..sort((a, b) => '${a.$1}/${a.$2}'.compareTo('${b.$1}/${b.$2}'));

  test('has the button frames', () => expect(frames.where((f) => f.$1 == 'button'), hasLength(11)));

  for (final (name, nn) in frames) {
    test('scenario_images_match $name/$nn', () async {
      final dir = '${goldenScenario.path}/$name';
      final (beyond, ok) = await compare('$dir/$nn.bin', '$dir/$nn.png', name);
      expect(ok, isTrue, reason: '$beyond pixels beyond');
    });
  }

  test('a missing image fails the images tolerance', () async {
    // Every IMAGE dropped, then only IMAGE 2 (the 40 x 40 JPEG, the smallest).
    for (final id in [null, 2]) {
      final (_, ok) = await compareGolden(
        'images',
        't0000',
        (b) => withoutImages(b, 'images/t0000', id),
      );
      expect(ok, isFalse, reason: '$id');
    }
  });

  test('a missing stroke fails the loading-success tolerance', () async {
    // t0000 draws only the short spinner arc (one STROKE); a blank frame must not pass.
    final (_, ok) = await compareGolden(
      'loading-success',
      't0000',
      (b) => withoutStrokes(b, 'loading-success/t0000'),
    );
    expect(ok, isFalse);
  });
}

/// Replays the draw list [bin] (through [mutate]) per the render protocol and compares it
/// with the image [png], tolerance key [key]: (pixels beyond, passes).
Future<(int, bool)> compare(
  String bin,
  String png,
  String key, [
  Uint8List Function(Uint8List)? mutate,
]) async {
  final codec = await instantiateImageCodec(File(png).readAsBytesSync());
  final (want, w, h) = await rgba((await codec.getNextFrame()).image);
  codec.dispose();

  var list = File(bin).readAsBytesSync();
  if (mutate != null) list = mutate(list);
  final paths = PathCache();
  final images = VbieImageCache();
  replay(Canvas(PictureRecorder()), list, paths, images); // defines paths, starts decodes
  await images.ready;
  final recorder = PictureRecorder();
  replay(Canvas(recorder), list, paths, images);
  final (got, _, _) = await rgba(await recorder.endRecording().toImage(w, h));

  final tol = tolerance(key);
  final beyond = countBeyond(got, want, tol.maxChannelDiff);
  return (beyond, passes(beyond, w, h, tol));
}

/// [list] without its IMAGE commands (all, or those of image [id]), located from the `IMAGE` lines
/// of `golden/<name>.txt`: each is opcode 0x0F, id u32, then x y w h opacity f32.
Uint8List withoutImages(Uint8List list, String name, int? id) {
  var out = list;
  final lines = File('${fixtures.path}/golden/$name.txt').readAsLinesSync();
  for (final line in lines.where((l) => l.startsWith('IMAGE '))) {
    final f = line.split(' ').skip(1).map(double.parse).toList();
    if (id != null && f[0] != id) continue;
    final cmd = ByteData(25)
      ..setUint8(0, 0x0f)
      ..setUint32(1, f[0].toInt(), Endian.little);
    for (var i = 1; i < 6; i++) {
      cmd.setFloat32(1 + i * 4, f[i], Endian.little);
    }
    final pattern = cmd.buffer.asUint8List();
    final at = _indexOf(out, pattern);
    expect(at, isNonNegative, reason: line);
    out = Uint8List.fromList([...out.sublist(0, at), ...out.sublist(at + 25)]);
  }
  return out;
}

/// [list] without its solid STROKE commands, located from the `STROKE` lines of
/// `golden/<name>.txt`: opcode 0x0B, path id u32, width f32, cap u8, join u8, miter f32,
/// paint kind u8 (0 = solid), ARGB u32.
Uint8List withoutStrokes(Uint8List list, String name) {
  var out = list;
  final lines = File('${fixtures.path}/golden/$name.txt').readAsLinesSync();
  for (final line in lines.where((l) => l.startsWith('STROKE '))) {
    final f = line.split(' ');
    expect(f[6], 'solid', reason: line);
    final cmd = ByteData(20)
      ..setUint8(0, 0x0b)
      ..setUint32(1, int.parse(f[1]), Endian.little)
      ..setFloat32(5, double.parse(f[2]), Endian.little)
      ..setUint8(9, const ['butt', 'round', 'square'].indexOf(f[3]))
      ..setUint8(10, const ['miter', 'round', 'bevel'].indexOf(f[4]))
      ..setFloat32(11, double.parse(f[5]), Endian.little)
      ..setUint8(15, 0)
      ..setUint32(16, int.parse(f[7].substring(2), radix: 16), Endian.little);
    final at = _indexOf(out, cmd.buffer.asUint8List());
    expect(at, isNonNegative, reason: line);
    out = Uint8List.fromList([...out.sublist(0, at), ...out.sublist(at + 20)]);
  }
  return out;
}

/// `golden/<dir>/<t>.bin` against `golden-img/<dir>/<t>.png`, tolerance key [dir].
Future<(int, bool)> compareGolden(String dir, String t, [Uint8List Function(Uint8List)? mutate]) =>
    compare('${fixtures.path}/golden/$dir/$t.bin', '${goldenImg.path}/$dir/$t.png', dir, mutate);

int _indexOf(Uint8List hay, Uint8List needle) {
  outer:
  for (var i = 0; i + needle.length <= hay.length; i++) {
    for (var j = 0; j < needle.length; j++) {
      if (hay[i + j] != needle[j]) continue outer;
    }
    return i;
  }
  return -1;
}
