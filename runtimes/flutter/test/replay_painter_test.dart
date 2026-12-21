import 'dart:io';
import 'dart:typed_data';
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/render/image_cache.dart';
import 'package:vbie_flutter/src/render/mesh_sampling.dart';
import 'package:vbie_flutter/src/render/path_cache.dart';
import 'package:vbie_flutter/src/render/replay_painter.dart';

Uint8List golden(String t) => File('../../fixtures/golden/bounce/$t.bin').readAsBytesSync();

/// Records every Canvas call; `getSaveCount` answers 5.
class _SpyCanvas implements Canvas {
  final invocations = <Invocation>[];
  List<Symbol> get calls => [for (final i in invocations) i.memberName];
  Invocation call(Symbol name) => invocations.firstWhere((i) => i.memberName == name);
  @override
  dynamic noSuchMethod(Invocation invocation) {
    invocations.add(invocation);
    if (invocation.memberName == #getTransform) {
      return Float64List.fromList([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
    }
    return invocation.memberName == #getSaveCount ? 5 : null;
  }
}

/// Draw-list v1 bytes, little-endian.
class Bytes {
  final _b = BytesBuilder();
  final _d = ByteData(4);
  void u8(int v) => _b.addByte(v);
  void u32(int v) => _b.add((_d..setUint32(0, v, Endian.little)).buffer.asUint8List(0, 4));
  void f32(double v) => _b.add((_d..setFloat32(0, v, Endian.little)).buffer.asUint8List(0, 4));
  void path(int id, List<int> verbs, List<double> xy) {
    u8(0x01);
    u32(id);
    u32(verbs.length);
    verbs.forEach(u8);
    u32(xy.length ~/ 2);
    xy.forEach(f32);
  }

  void rect(int id, double x, double y, double w, double h) =>
      path(id, [0, 1, 1, 1, 3], [x, y, x + w, y, x + w, y + h, x, y + h]);
  void fill(int id, int argb) => this
    ..u8(0x05)
    ..u32(id)
    ..u32(argb)
    ..u8(0);
  void stops(List<(double, int)> s) {
    u32(s.length);
    for (final (pos, argb) in s) {
      f32(pos);
      u32(argb);
    }
  }

  void linear(int id, List<double> xy, List<(double, int)> s) {
    this
      ..u8(0x09)
      ..u32(id)
      ..u8(0);
    xy.forEach(f32);
    stops(s);
  }

  void radial(int id, double r, List<(double, int)> s) => this
    ..u8(0x0a)
    ..u32(id)
    ..u8(0)
    ..f32(0)
    ..f32(0)
    ..f32(r)
    ..stops(s);
  void stroke(int id, double thickness, double miter) => this
    ..u8(0x0b)
    ..u32(id)
    ..f32(thickness)
    ..u8(0)
    ..u8(0)
    ..f32(miter)
    ..u8(0)
    ..u32(0xff000000);
  void clip(int id, int rule, List<double> m) {
    this
      ..u8(0x08)
      ..u32(id)
      ..u8(rule);
    m.forEach(f32);
  }

  void layer(double opacity, int blend) => this
    ..u8(0x0c)
    ..f32(opacity)
    ..u8(blend);
  void defineImage(int id, Uint8List bytes) => this
    ..u8(0x0e)
    ..u32(id)
    ..u8(0)
    ..u32(bytes.length)
    .._b.add(bytes);
  void image(int id, double w, double h, {double x = 0, double y = 0}) {
    u8(0x0f);
    u32(id);
    [x, y, w, h, 1.0].forEach(f32);
  }

  void maskBegin(int mode) => this
    ..u8(0x10)
    ..u8(mode);
  void maskContent() => u8(0x11);
  void maskEnd() => u8(0x12);

  Uint8List get bytes => _b.toBytes();
}

Uint8List bytes(void Function(Bytes b) f) {
  final b = Bytes();
  f(b);
  return b.bytes;
}

/// Premultiplied RGBA8 of [list] replayed on a [w] × [h] canvas.
Future<Uint8List> render(
  int w,
  int h,
  Uint8List list,
  PathCache paths,
  VbieImageCache images,
) async {
  final recorder = PictureRecorder();
  replay(
    Canvas(recorder, Rect.fromLTWH(0, 0, w.toDouble(), h.toDouble())),
    list,
    paths,
    images,
    viewport: Size(w.toDouble(), h.toDouble()),
  );
  final image = await recorder.endRecording().toImage(w, h);
  return (await image.toByteData(format: ImageByteFormat.rawRgba))!.buffer.asUint8List();
}

Future<Image> tinyImage() {
  final recorder = PictureRecorder();
  Canvas(recorder);
  return recorder.endRecording().toImage(1, 1);
}

List<Symbol> spy(Uint8List list, [VbieImageCache? images]) {
  final canvas = _SpyCanvas();
  replay(canvas, list, PathCache(), images ?? VbieImageCache());
  return canvas.calls;
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  for (final effect in [1, 2]) {
    test('effect $effect isolates filtered pixels and applies outer opacity once', () async {
      final frame = bytes(
        (b) => b
          ..rect(1, 12, 12, 8, 8)
          ..u8(0x13)
          ..f32(0.5)
          ..u8(0)
          ..u8(effect)
          ..f32(3)
          ..u32(0xff00ff00)
          ..fill(1, 0xffff0000)
          ..u8(0x0d),
      );
      final pixels = await render(32, 32, frame, PathCache(), VbieImageCache());
      List<int> sample(int x) => pixels.sublist((16 * 32 + x) * 4, (16 * 32 + x) * 4 + 4);
      final center = sample(16);
      final fringe = sample(10);
      expect(sample(0), [0, 0, 0, 0]);
      expect(center[0], greaterThan(70));
      expect(center[1], 0);
      expect(center[2], 0);
      expect(center[3], effect == 2 ? inInclusiveRange(127, 128) : lessThan(127));
      expect(fringe[effect == 2 ? 1 : 0], greaterThan(8));
      expect(fringe[effect == 2 ? 0 : 1], 0);
    });

    test('effect $effect captures outside ancestor clip and composites through it', () async {
      final frame = bytes(
        (b) => b
          ..rect(1, 20, 16, 8, 8)
          ..rect(2, 0, 0, 20, 40)
          ..rect(3, 28, 4, 4, 4)
          ..clip(2, 0, [1, 0, 0, 1, 0, 0])
          ..u8(0x13)
          ..f32(1)
          ..u8(0)
          ..u8(effect)
          ..f32(2)
          ..u32(0xff0000ff)
          ..fill(1, 0xffff0000)
          ..u8(0x0d)
          ..fill(3, 0xffff0000),
      );
      final pixels = await render(40, 40, frame, PathCache(), VbieImageCache());
      List<int> sample(int x, int y) => pixels.sublist((y * 40 + x) * 4, (y * 40 + x) * 4 + 4);
      final spill = sample(19, 20);
      expect(spill[effect == 2 ? 2 : 0], greaterThan(50));
      expect(spill[effect == 2 ? 0 : 2], 0);
      expect(spill[3], greaterThan(50));
      expect(sample(20, 20), [0, 0, 0, 0]);
      expect(sample(30, 6), [0, 0, 0, 0]);
    });
  }

  test('replays t0500 on a real canvas and paints the rotated rect', () async {
    final px = ByteData.sublistView(
      await render(200, 200, golden('t0500'), PathCache(), VbieImageCache()),
    );
    int rgba(int x, int y) => px.getUint32((y * 200 + x) * 4);
    // t0500 rotates the 100x50 rect by 90 degrees around (100, 100): x 75..125, y 50..150.
    expect(rgba(100, 100), 0x3b5bdbff);
    expect(rgba(100, 60), 0x3b5bdbff);
    expect(rgba(60, 100), 0);
  });

  test('FillSolid with an undefined path id is skipped', () {
    expect(spy(Uint8List.fromList([0x02, 0x05, 9, 0, 0, 0, 0, 0, 0, 0xff, 0, 0x03])), [
      #save,
      #restore,
    ]);
  });

  test('cleared cache is rebuilt from a draw list with DefinePath', () {
    final cache = PathCache();
    replay(_SpyCanvas(), golden('t0500'), cache, VbieImageCache());
    expect(cache[1], isNotNull);
    cache.clear();
    expect(cache[1], isNull);
    final canvas = _SpyCanvas();
    replay(canvas, golden('t0500'), cache, VbieImageCache());
    expect(cache[1], isNotNull);
    expect(canvas.calls, contains(#drawPath));
  });

  test('a path stops at the first verb that lacks points', () {
    final cache = PathCache();
    replay(
      _SpyCanvas(),
      bytes((b) => b.path(1, [0, 1, 1, 2], [0, 0, 4, 0, 4, 4, 9, 9])),
      cache,
      VbieImageCache(),
    );
    // Using the lone point would give (0, 0, 9, 9).
    expect(cache[1]!.getBounds(), const Rect.fromLTRB(0, 0, 4, 4));
  });

  test('path building mirrors tiny-skia PathBuilder', () {
    const nan = double.nan;
    final drawn = {
      'consecutive MOVEs keep the last': ([0, 0, 1], <double>[nan, nan, 0, 0, 1, 1], true),
      'first LINE starts at (0, 0)': ([1], <double>[1, 1], true),
      'leading CLOSE is dropped': ([3, 0], <double>[1, 1], false),
      'lone MOVE is empty': ([0], <double>[1, 1], false),
      'f32-overflowing bounds are empty': ([0, 1], <double>[-3e38, 0, 3e38, 0], false),
    };
    for (final MapEntry(key: name, value: (verbs, xy, draws)) in drawn.entries) {
      final calls = spy(
        bytes(
          (b) => b
            ..path(1, verbs, xy)
            ..fill(1, 0xff000000),
        ),
      );
      expect(calls.contains(#drawPath), draws, reason: name);
    }
  });

  test('clip on an empty path clips everything; on an unknown id it is skipped', () {
    final canvas = _SpyCanvas();
    final list = bytes(
      (b) => b
        ..path(1, [0], [1, 1])
        ..clip(1, 0, [1, 0, 0, 1, 0, 0])
        ..clip(2, 0, [1, 0, 0, 1, 0, 0]),
    );
    replay(canvas, list, PathCache(), VbieImageCache());
    expect(canvas.calls, [#clipPath]);
    expect((canvas.call(#clipPath).positionalArguments[0] as Path).getBounds(), Rect.zero);
  });

  test('layer composites with opacity once', () async {
    final list = bytes(
      (b) => b
        ..rect(1, 0, 0, 10, 10)
        ..rect(2, 5, 0, 10, 10)
        ..layer(0.5, 0)
        ..fill(1, 0xffff0000)
        ..fill(2, 0xffff0000)
        ..u8(0x0d),
    );
    final px = await render(20, 10, list, PathCache(), VbieImageCache());
    expect(px[(5 * 20 + 7) * 4 + 3], inInclusiveRange(127, 128));
  });

  test('a layer holding exactly one draw collapses into its paint', () async {
    final images = VbieImageCache(decode: (_) => tinyImage());
    images.define(1, 0, Uint8List.fromList([1]));
    await images.ready;
    final draws = {
      'fill solid': (Bytes b) => b.fill(1, 0xffff0000),
      'fill linear': (Bytes b) => b.linear(1, [0, 0, 10, 0], [(0, 0xff000000), (1, 0xffffffff)]),
      'fill radial': (Bytes b) => b.radial(1, 5, [(0, 0xff000000), (1, 0xffffffff)]),
      'stroke': (Bytes b) => b.stroke(1, 2, 4),
      for (final (kind, geometry) in [
        (1, <double>[0, 0, 10, 0]),
        (2, <double>[5, 5, 5]),
      ])
        'stroke kind $kind': (Bytes b) {
          b
            ..u8(0x0b)
            ..u32(1)
            ..f32(2)
            ..u8(0)
            ..u8(0)
            ..f32(4)
            ..u8(kind);
          geometry.forEach(b.f32);
          b.stops([(0, 0xff000000), (1, 0xffffffff)]);
        },
      'image': (Bytes b) => b.image(1, 10, 10),
    };
    for (final MapEntry(key: name, value: draw) in draws.entries) {
      final canvas = _SpyCanvas();
      final list = bytes((b) {
        b
          ..rect(1, 0, 0, 10, 10)
          ..layer(0.5, 1);
        draw(b);
        b.u8(0x0d);
      });
      replay(canvas, list, PathCache(), images);
      expect(canvas.calls, isNot(contains(#saveLayer)), reason: name);
      final drawn = name == 'image'
          ? canvas.call(#drawImageRect).positionalArguments[3] as Paint
          : canvas.call(#drawPath).positionalArguments[1] as Paint;
      expect(drawn.color.a, closeTo(0.5, 1e-6), reason: name);
      expect(drawn.blendMode, BlendMode.multiply, reason: name);
    }
    // The next draw after LAYER_END is plain again.
    final canvas = _SpyCanvas();
    final list = bytes(
      (b) => b
        ..rect(1, 0, 0, 10, 10)
        ..layer(0.5, 1)
        ..fill(1, 0xffff0000)
        ..u8(0x0d)
        ..fill(1, 0xffff0000),
    );
    replay(canvas, list, PathCache(), images);
    final paint =
        canvas.invocations.lastWhere((i) => i.memberName == #drawPath).positionalArguments[1]
            as Paint;
    expect((paint.color.a, paint.blendMode), (1.0, BlendMode.srcOver));
    // Pixels: the same as the offscreen layer.
    final px = await render(
      10,
      10,
      bytes(
        (b) => b
          ..rect(1, 0, 0, 10, 10)
          ..layer(0.5, 0)
          ..fill(1, 0xffff0000)
          ..u8(0x0d),
      ),
      PathCache(),
      VbieImageCache(),
    );
    expect(px[(5 * 10 + 5) * 4 + 3], inInclusiveRange(127, 128));
  });

  test('layers that do not hold exactly one draw stay offscreen', () {
    final bodies = {
      'two draws': (Bytes b) => b
        ..fill(1, 0xffff0000)
        ..fill(1, 0xffff0000),
      'save inside': (Bytes b) => b
        ..u8(0x02)
        ..fill(1, 0xffff0000)
        ..u8(0x03),
      'clip first': (Bytes b) => b
        ..clip(1, 0, [1, 0, 0, 1, 0, 0])
        ..fill(1, 0xffff0000),
      'nested layer': (Bytes b) => b
        ..layer(1, 0)
        ..fill(1, 0xffff0000)
        ..u8(0x0d),
      'empty': (Bytes b) {},
    };
    for (final MapEntry(key: name, value: body) in bodies.entries) {
      final list = bytes((b) {
        b
          ..rect(1, 0, 0, 10, 10)
          ..layer(0.5, 1);
        body(b);
        b.u8(0x0d);
      });
      expect(spy(list), contains(#saveLayer), reason: name);
    }
    // One draw, then the list ends: no LAYER_END follows.
    final open = bytes(
      (b) => b
        ..rect(1, 0, 0, 10, 10)
        ..layer(0.5, 1)
        ..fill(1, 0xffff0000),
    );
    expect(spy(open), contains(#saveLayer));
  });

  test('linear gradient interpolates unpremultiplied', () async {
    final list = bytes(
      (b) => b
        ..rect(1, 0, 0, 100, 1)
        ..linear(1, [25, 0, 75, 0], [(0, 0x00ff0000), (1, 0xff0000ff)]),
    );
    final px = await render(100, 1, list, PathCache(), VbieImageCache());
    expect(px[50 * 4], inInclusiveRange(60, 68));
  });

  test('extra restore is ignored and open saves are closed', () {
    final calls = spy(Uint8List.fromList([0x03, 0x0d, 0x02, 0x0c, 0, 0, 0x80, 0x3f, 0]));
    expect(calls.indexOf(#restore), -1);
    expect(calls.first, #save);
    expect(calls.last, #restoreToCount);
    // getSaveCount answers 5 and two entries are open (save + layer).
    final canvas = _SpyCanvas();
    replay(
      canvas,
      Uint8List.fromList([0x03, 0x0d, 0x02, 0x0c, 0, 0, 0x80, 0x3f, 0]),
      PathCache(),
      VbieImageCache(),
    );
    expect(canvas.call(#restoreToCount).positionalArguments, [3]);
  });

  test('degenerate gradients fall back to the last sorted stop colour', () {
    final stops = [(1.0, 0xffff0000), (0.0, 0xff0000ff)]; // sorted last = red
    final cases = {
      'linear length below threshold': (Bytes b) => b.linear(1, [0, 0, 0.00001, 0], stops),
      'radial radius below threshold': (Bytes b) => b.radial(1, 0.00001, stops),
    };
    for (final MapEntry(key: name, value: op) in cases.entries) {
      final canvas = _SpyCanvas();
      replay(canvas, bytes((b) => op(b..rect(1, 0, 0, 10, 10))), PathCache(), VbieImageCache());
      final paint = canvas.call(#drawPath).positionalArguments[1] as Paint;
      expect(paint.shader, isNull, reason: name);
      expect(paint.color, const Color(0xffff0000), reason: name);
    }
  });

  test('equal stop positions keep wire order', () async {
    final list = bytes(
      (b) => b
        ..rect(1, 0, 0, 100, 1)
        ..linear(
          1,
          [0, 0, 100, 0],
          [(0, 0xff000000), (0.5, 0xffff0000), (0.5, 0xff0000ff), (1, 0xffffffff)],
        ),
    );
    final px = await render(100, 1, list, PathCache(), VbieImageCache());
    expect(px[40 * 4], greaterThan(px[40 * 4 + 2])); // black to red before the tie
    expect(px[60 * 4 + 2], greaterThan(px[60 * 4])); // blue to white after it
  });

  test('layers beyond MAX_LAYER_DEPTH act as save; opacity clamped, blend mapped', () {
    final canvas = _SpyCanvas();
    replay(canvas, bytes((b) => b.layer(3, 1)), PathCache(), VbieImageCache());
    final paint = canvas.call(#saveLayer).positionalArguments[1] as Paint;
    expect((paint.color.a, paint.blendMode), (1.0, BlendMode.multiply));
    final calls = spy(bytes((b) => List.generate(33, (_) => b.layer(0.5, 0))));
    expect(calls.where((c) => c == #saveLayer), hasLength(32));
    expect(calls.where((c) => c == #save), hasLength(1));
  });

  test('clip uses the path matrix and anti-aliasing', () {
    final canvas = _SpyCanvas();
    final list = bytes(
      (b) => b
        ..rect(1, 0, 0, 10, 10)
        ..clip(1, 1, [2, 0, 0, 2, 5, 0]),
    );
    replay(canvas, list, PathCache(), VbieImageCache());
    final clip = canvas.call(#clipPath);
    expect(clip.namedArguments[#doAntiAlias], isTrue);
    final path = clip.positionalArguments[0] as Path;
    expect(path.getBounds(), const Rect.fromLTRB(5, 0, 25, 20));
    expect(path.fillType, PathFillType.evenOdd);
  });

  test('image skipped until decoded then magnified with FilterQuality.low', () async {
    final recorder = PictureRecorder();
    Canvas(recorder)
      ..drawRect(const Rect.fromLTWH(0, 0, 1, 1), Paint()..color = const Color(0xffff0000))
      ..drawRect(const Rect.fromLTWH(1, 0, 1, 1), Paint()..color = const Color(0xff0000ff));
    final png = (await (await recorder.endRecording().toImage(
      2,
      1,
    )).toByteData(format: ImageByteFormat.png))!.buffer.asUint8List();
    var decoded = 0;
    final images = VbieImageCache(onDecoded: () => decoded++);
    final list = bytes(
      (b) => b
        ..defineImage(1, png)
        ..image(1, 40, 10),
    );
    expect(spy(list, images), isNot(contains(#drawImageRect)));
    await images.ready;
    expect(decoded, 1);
    final canvas = _SpyCanvas();
    replay(canvas, list, PathCache(), images);
    final paint = canvas.call(#drawImageRect).positionalArguments[3] as Paint;
    expect(paint.filterQuality, FilterQuality.low);
    final px = await render(40, 10, list, PathCache(), images);
    final left = (5 * 40 + 5) * 4;
    expect(px[left], greaterThan(px[left + 2]));
    expect(decoded, 1);
  });

  test('image mip selection uses physical pixels', () async {
    final recorder = PictureRecorder();
    Canvas(recorder).drawColor(const Color(0xffffffff), BlendMode.src);
    final picture = recorder.endRecording();
    final image = await picture.toImage(64, 64);
    picture.dispose();
    final images = VbieImageCache(decode: (_) async => image);
    addTearDown(images.dispose);
    images.define(1, 0, Uint8List.fromList([1]));
    await images.ready;

    final list = bytes((b) => b.image(1, 32, 32));
    replay(_SpyCanvas(), list, PathCache(), images);
    await images.ready;
    final logical = _SpyCanvas();
    final retina = _SpyCanvas();
    replay(logical, list, PathCache(), images);
    replay(retina, list, PathCache(), images, devicePixelRatio: 3);
    expect((logical.call(#drawImageRect).positionalArguments[0] as Image).width, 32);
    expect((retina.call(#drawImageRect).positionalArguments[0] as Image).width, 64);
  });

  test('mixed mesh mip runs preserve the triangles in index order', () async {
    final source = PictureRecorder();
    Canvas(source).drawColor(const Color(0xffffffff), BlendMode.src);
    final picture = source.endRecording();
    final texture = await picture.toImage(16, 16);
    picture.dispose();
    final images = VbieImageCache(decode: (_) async => texture);
    addTearDown(images.dispose);
    images.define(1, 0, Uint8List.fromList([1]));
    await images.ready;
    images.sample(1, 4, 4);
    await images.ready;

    final positions = Float32List.fromList([
      0, 0, 4, 0, 0, 4,
      5, 0, 21, 0, 5, 16,
      22, 0, 26, 0, 22, 4,
    ]);
    final xyuv = Float32List(18 * 2);
    const uv = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
    for (var i = 0; i < positions.length; i += 2) {
      xyuv.setRange(i * 2, i * 2 + 2, positions, i);
      xyuv.setRange(i * 2 + 2, i * 2 + 4, uv, i % uv.length);
    }
    final indices = Uint16List.fromList([6, 7, 8, 3, 4, 5, 0, 1, 2]);
    void draw(Canvas canvas) =>
        drawTexturedMesh(canvas, Paint(), images, 1, texture, xyuv, positions, indices, 1);

    final spyCanvas = _SpyCanvas();
    draw(spyCanvas);
    expect(spyCanvas.calls.where((call) => call == #drawVertices), hasLength(3));
    final recorder = PictureRecorder();
    draw(Canvas(recorder));
    final result = recorder.endRecording();
    final image = await result.toImage(26, 16);
    result.dispose();
    final pixels = (await image.toByteData())!.buffer.asUint8List();
    image.dispose();
    for (final x in [1, 7, 23]) {
      expect(pixels[(26 + x) * 4 + 3], 255, reason: 'triangle at x=$x');
    }
  });

  test('identical DEFINE_IMAGE does not re-decode', () async {
    var calls = 0;
    final first = await tinyImage();
    final images = VbieImageCache(
      decode: (_) async {
        calls++;
        return calls == 1 ? first : tinyImage();
      },
    );
    images.define(1, 0, Uint8List.fromList([1, 2]));
    await images.ready;
    images.define(1, 0, Uint8List.fromList([1, 2]));
    await images.ready;
    expect(calls, 1);
    images.define(1, 0, Uint8List.fromList([3]));
    await images.ready;
    expect(calls, 2);
    expect(first.debugDisposed, isTrue);
    expect(images[1], isNotNull);

    final failing = VbieImageCache(decode: (_) => throw StateError('bad'));
    failing.define(1, 0, Uint8List.fromList([1]));
    await failing.ready;
    expect(failing[1], isNull);
  });

  test('hostile values are skipped or clamped', () async {
    final images = VbieImageCache(decode: (_) => tinyImage());
    images.define(1, 0, Uint8List.fromList([1]));
    await images.ready;
    final skipped = {
      'stroke thickness 0': (Bytes b) => b.stroke(1, 0, 4),
      'stroke thickness NaN': (Bytes b) => b.stroke(1, double.nan, 4),
      'gradient with 1 stop': (Bytes b) => b.linear(1, [0, 0, 10, 0], [(0, 0xff000000)]),
      'radial radius -1': (Bytes b) => b.radial(1, -1, [(0, 0xff000000), (1, 0xffffffff)]),
      'linear non-finite': (Bytes b) =>
          b.linear(1, [0, 0, double.infinity, 0], [(0, 0xff000000), (1, 0xffffffff)]),
      'image width 0': (Bytes b) => b.image(1, 0, 10),
      'image height NaN': (Bytes b) => b.image(1, 10, double.nan),
    };
    for (final MapEntry(key: name, value: op) in skipped.entries) {
      final calls = spy(bytes((b) => op(b..rect(1, 0, 0, 10, 10))), images);
      expect(calls, isNot(anyOf(contains(#drawPath), contains(#drawImageRect))), reason: name);
    }
    expect(
      spy(
        bytes(
          (b) => b
            ..rect(1, 0, 0, 10, 10)
            ..linear(1, [0, 0, 10, 0], [(2, 0xff000000), (-1, 0xffffffff)]),
        ),
      ),
      contains(#drawPath),
    );
    for (final (miter, want) in [(double.nan, 4.0), (0.5, 1.0), (7.0, 7.0)]) {
      final canvas = _SpyCanvas();
      final list = bytes(
        (b) => b
          ..rect(1, 0, 0, 10, 10)
          ..stroke(1, 2, miter),
      );
      replay(canvas, list, PathCache(), VbieImageCache());
      final paint = canvas.call(#drawPath).positionalArguments[1] as Paint;
      // The engine getter returns its encoding (value − 4): compare through a Paint.
      expect(paint.strokeMiterLimit, (Paint()..strokeMiterLimit = want).strokeMiterLimit);
    }
  });

  test('IMAGE with a non-finite rect and CLIP_PATH with a non-finite matrix are skipped', () async {
    final images = VbieImageCache(decode: (_) => tinyImage());
    images.define(1, 0, Uint8List.fromList([1]));
    await images.ready;
    const nan = double.nan, inf = double.infinity;
    for (final (x, y, w, h) in [
      (nan, 0.0, 10.0, 10.0),
      (0.0, -inf, 10.0, 10.0),
      (-inf, 0.0, inf, 10.0),
      (0.0, 0.0, 10.0, inf),
    ]) {
      final list = bytes((b) => b.image(1, w, h, x: x, y: y));
      expect(spy(list, images), isNot(contains(#drawImageRect)), reason: '$x $y $w $h');
      await render(10, 10, list, PathCache(), images); // no assertion out of the canvas
    }
    for (final bad in [nan, inf, -inf]) {
      for (var i = 0; i < 6; i++) {
        final m = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]..[i] = bad;
        final list = bytes(
          (b) => b
            ..rect(1, 0, 0, 20, 20)
            ..rect(2, 0, 0, 4, 4)
            ..clip(2, 0, m)
            ..fill(1, 0xffff0000),
        );
        final px = await render(20, 20, list, PathCache(), VbieImageCache());
        expect(px[(15 * 20 + 15) * 4 + 3], 255, reason: '$bad at $i');
      }
    }
  });

  test('a malformed command stops replay after the ones before it, balanced', () {
    final calls = spy(Uint8List.fromList([0x02, 0x02, 0x7f, 0x03]));
    expect(calls, [#save, #save, #getSaveCount, #restoreToCount]);
  });

  test('replays alpha, inverted-alpha, and luminance masks with exact alpha preservation', () async {
    Future<List<int>> maskSample(int mode, int maskArgb, int x, int y) async {
      final list = bytes(
        (b) => b
          ..rect(1, 3, 3, 4, 4)
          ..rect(2, 0, 0, 12, 12)
          ..maskBegin(mode)
          ..fill(1, maskArgb)
          ..maskContent()
          ..fill(2, 0xffff0000)
          ..maskEnd(),
      );
      final px = await render(12, 12, list, PathCache(), VbieImageCache());
      final i = (y * 12 + x) * 4;
      return [px[i], px[i + 1], px[i + 2], px[i + 3]];
    }

    // Alpha & inverted alpha
    expect((await maskSample(0, 0xffffffff, 5, 5)), [255, 0, 0, 255]);
    expect((await maskSample(0, 0x80ffffff, 5, 5))[3], inInclusiveRange(126, 130));
    expect((await maskSample(0, 0x80ffffff, 1, 1))[3], 0);
    expect((await maskSample(2, 0x80ffffff, 5, 5))[3], inInclusiveRange(125, 129));
    expect((await maskSample(2, 0x80ffffff, 1, 1)), [255, 0, 0, 255]);

    // Luminance & inverted luminance (opaque white, pure green 0.7152, 50% white ~128, 50% red ~27, black 0/255)
    for (final (mode, argb, wantA) in [
      (1, 0xffffffff, 255),
      (1, 0xff00ff00, 182),
      (1, 0x80ffffff, 128),
      (1, 0x80ff0000, 27),
      (1, 0xff000000, 0),
      (3, 0xff000000, 255),
    ]) {
      final p = await maskSample(mode, argb, 5, 5);
      expect((p[3] - wantA).abs(), lessThanOrEqualTo(2), reason: 'mode=$mode argb=$argb got=$p');
    }
  });

  test('isolates internal mask transform/clip and inherits outer clip', () async {
    final list = bytes(
      (b) => b
        ..rect(1, 0, 0, 8, 8) // outer clip [0..8, 0..8]
        ..rect(2, 3, 3, 8, 8) // mask [3..11, 3..11]
        ..rect(3, 0, 0, 4, 4) // inner mask clip [2..6] after transform
        ..rect(4, 0, 0, 12, 12) // content [0..12, 0..12]
        ..u8(0x02) // save
        ..clip(1, 0, [1, 0, 0, 1, 0, 0])
        ..maskBegin(0)
        ..fill(2, 0xffffffff)
        ..u8(0x04) // transform(5, 5) without restore inside mask -> inner clip [5..9, 5..9]
        ..f32(1)
        ..f32(0)
        ..f32(0)
        ..f32(1)
        ..f32(5)
        ..f32(5)
        ..clip(3, 0, [1, 0, 0, 1, 0, 0])
        ..maskContent()
        ..fill(4, 0xffff0000)
        ..maskEnd()
        ..u8(0x03), // restore
    );
    final px = await render(12, 12, list, PathCache(), VbieImageCache());
    List<int> at(int x, int y) => px.sublist((y * 12 + x) * 4, (y * 12 + x) * 4 + 4);
    expect(at(3, 3), [255, 0, 0, 255]); // outside transform(5,5) & inner clip [5..9] -> fails if either leaked
    expect(at(4, 4), [255, 0, 0, 255]);
    expect(at(1, 1), [0, 0, 0, 0]); // outside mask
    expect(at(9, 9), [0, 0, 0, 0]); // outside outer clip
  });

  test('caps mask depth at 32, handles malformed mask streams, and keeps saveCount balanced', () async {
    // 1) 20 nested masks exceed maxLayerDepth=32 at mask 17 without crashing and keep saveCount balanced.
    final deep = bytes((b) {
      b.rect(1, 0, 0, 10, 10);
      for (var i = 0; i < 20; i++) {
        b
          ..maskBegin(0)
          ..fill(1, 0xffffffff)
          ..maskContent();
      }
      b.fill(1, 0xff00ff00);
      for (var i = 0; i < 20; i++) {
        b.maskEnd();
      }
    });
    final deepSpy = _SpyCanvas();
    replay(deepSpy, deep, PathCache(), VbieImageCache());
    // Each of the 16 active masks calls saveLayer twice (outer + srcIn); masks 17..20 act as save.
    expect(deepSpy.calls.where((s) => s == #saveLayer).length, 32);

    final rec = PictureRecorder();
    final c = Canvas(rec);
    final startSaves = c.getSaveCount();
    replay(c, deep, PathCache(), VbieImageCache());
    expect(c.getSaveCount(), startSaves);
    final img = await rec.endRecording().toImage(10, 10);
    final bd = (await img.toByteData(format: ImageByteFormat.rawRgba))!.buffer.asUint8List();
    expect(bd.sublist((5 * 10 + 5) * 4, (5 * 10 + 5) * 4 + 4), [0, 255, 0, 255]);

    // 2) Unmatched MASK_CONTENT/MASK_END, incomplete MASK_BEGIN+MASK_END, unclosed inner saves/layers, EOF.
    final bad = bytes(
      (b) => b
        ..rect(1, 0, 0, 10, 10)
        ..maskContent()
        ..maskEnd()
        ..maskBegin(0)
        ..u8(0x02) // inner save
        ..fill(1, 0xffff0000)
        ..maskEnd() // incomplete mask without MASK_CONTENT must discard!
        ..maskBegin(0)
        ..u8(0x02)
        ..layer(0.5, 0)
        ..fill(1, 0xffffffff)
        ..maskContent()
        ..u8(0x02)
        ..fill(1, 0xffff0000), // unclosed at EOF
    );
    final recBad = PictureRecorder();
    final cBad = Canvas(recBad);
    final baseSaves = cBad.getSaveCount();
    replay(cBad, bad, PathCache(), VbieImageCache());
    expect(cBad.getSaveCount(), baseSaves);
    final pxBad =
        (await (await recBad.endRecording().toImage(10, 10)).toByteData(format: ImageByteFormat.rawRgba))!
            .buffer
            .asUint8List();
    // Unclosed inner LAYER_BEGIN 0.5 composited onto mask at ~128 -> red at ~128 alpha.
    expect(pxBad[(5 * 10 + 5) * 4 + 3], inInclusiveRange(126, 130));
  });
}
