import 'dart:typed_data';

import 'draw_list.dart';

const _verbPoints = [1, 1, 3, 0]; // MOVE, LINE, CUBIC, CLOSE
const _verbNames = ['M', 'L', 'C', 'Z'];
const _blendNames = [
  'normal',
  'multiply',
  'screen',
  'overlay',
  'darken',
  'lighten',
  'color-dodge',
  'color-burn',
  'hard-light',
  'soft-light',
  'difference',
  'exclusion',
];
const _capNames = ['butt', 'round', 'square'];
const _joinNames = ['miter', 'round', 'bevel'];
const _mimeNames = ['png', 'jpeg'];
const _maskNames = ['alpha', 'luminance', 'alpha-inverted', 'luminance-inverted'];
const _maxExact = 9007199254740991.0; // 2^53 - 1

/// Debug-text number: round(v * 1000) half away from zero, clamped to ±(2^53 − 1),
/// NaN → 0. Same rule as Rust and TS. (`round()` would throw on NaN/∞.)
String formatNum(double v) {
  final r = (v * 1000).roundToDouble();
  final n = r.isNaN ? 0 : r.clamp(-_maxExact, _maxExact).toInt();
  if (n == 0) return '0.000';
  final a = n.abs();
  return '${n < 0 ? '-' : ''}${a ~/ 1000}.${(a % 1000).toString().padLeft(3, '0')}';
}

String _hex8(int argb) => '0x${argb.toRadixString(16).padLeft(8, '0')}';
String _rule(int r) => r == 1 ? 'evenodd' : 'nonzero';

/// Text form shared with the Rust and TS golden tests. Throws [FormatException]
/// on a malformed list, without output.
String debugDump(Uint8List bytes) {
  final sink = _DumpSink();
  walkDrawList(bytes, sink);
  return sink.out.toString();
}

final class _DumpSink implements DrawListSink {
  final out = StringBuffer();

  void _nums(Iterable<double> v) => out.writeAll(v.map(formatNum), ' ');

  void _path(String name, int id, PathView p) {
    out.write('$name $id');
    var pi = 0;
    for (var i = 0; i < p.verbCount; i++) {
      final verb = p.verb(i);
      out.write(' ${_verbNames[verb]}');
      // Like Rust's take(n): print only the coordinates that exist.
      for (var k = 0; k < _verbPoints[verb] && pi < p.pointCount; k++, pi++) {
        out.write(' ${formatNum(p.x(pi))} ${formatNum(p.y(pi))}');
      }
    }
    out.writeln();
  }

  void _gradient(PaintView p) {
    _nums(p.kind == 1 ? [p.x0, p.y0, p.x1, p.y1] : [p.x0, p.y0, p.radius]);
    for (var i = 0; i < p.stopCount; i++) {
      out.write(' ${formatNum(p.stopPosition(i))} ${_hex8(p.stopArgb(i))}');
    }
  }

  @override
  void definePath(int id, PathView path) => _path('DEFINE_PATH', id, path);
  @override
  void updatePath(int id, PathView path) => _path('UPDATE_PATH', id, path);
  @override
  void freePath(int id) => out.writeln('FREE_PATH $id');
  @override
  void save() => out.writeln('SAVE');
  @override
  void restore() => out.writeln('RESTORE');
  @override
  void layerEnd() => out.writeln('LAYER_END');
  @override
  void transform(double a, double b, double c, double d, double tx, double ty) {
    out.write('TRANSFORM ');
    _nums([a, b, c, d, tx, ty]);
    out.writeln();
  }

  @override
  void clipPath(
    int pathId,
    int rule,
    double a,
    double b,
    double c,
    double d,
    double tx,
    double ty,
  ) {
    out.write('CLIP_PATH $pathId ${_rule(rule)} ');
    _nums([a, b, c, d, tx, ty]);
    out.writeln();
  }

  @override
  void fill(int pathId, int rule, PaintView paint) {
    if (paint.kind == 0) {
      out.writeln('FILL_SOLID $pathId ${_hex8(paint.argb)} ${_rule(rule)}');
      return;
    }
    out.write('FILL_${paint.kind == 1 ? 'LINEAR' : 'RADIAL'} $pathId ${_rule(rule)} ');
    _gradient(paint);
    out.writeln();
  }

  void _writePaint(PaintView paint) {
    switch (paint.kind) {
      case 0:
        out.write('solid ${_hex8(paint.argb)}');
      case 1:
        out.write('linear ');
        _gradient(paint);
      default:
        out.write('radial ');
        _gradient(paint);
    }
  }

  @override
  void stroke(int pathId, double thickness, int cap, int join, double miterLimit, PaintView paint) {
    out.write(
      'STROKE $pathId ${formatNum(thickness)} ${_capNames[cap]} ${_joinNames[join]} '
      '${formatNum(miterLimit)} ',
    );
    _writePaint(paint);
    out.writeln();
  }

  @override
  void layerBegin(double opacity, int blend, bool singleDraw) =>
      out.writeln('LAYER_BEGIN ${formatNum(opacity)} ${_blendNames[blend]}');

  @override
  void effectBegin(double opacity, int blend, int effect, double sigma, int tint) => out.writeln(
    'EFFECT_BEGIN ${formatNum(opacity)} ${_blendNames[blend]} ${effect == 1 ? 'blur' : 'glow'} '
    '${formatNum(sigma)} #${tint.toRadixString(16).padLeft(8, '0').toUpperCase()}',
  );

  @override
  void effectStackBegin(double opacity, int blend, List<EffectStackEntry> effects) {
    out.write('EFFECT_STACK_BEGIN ${formatNum(opacity)} ${_blendNames[blend]} ${effects.length}');
    for (final e in effects) {
      final kind = switch (e.kind) {
        1 => 'layerBlur',
        2 => 'outerGlow',
        3 => 'dropShadow',
        4 => 'innerShadow',
        _ => 'backgroundBlur',
      };
      final hex = e.color.toRadixString(16).padLeft(8, '0').toUpperCase();
      out.write(
        ' ($kind ${formatNum(e.sigma)} ${formatNum(e.offsetX)} ${formatNum(e.offsetY)} ${formatNum(e.spread)} #$hex)',
      );
    }
    out.writeln();
  }
  @override
  void defineImage(int id, int mime, Uint8List bytes) =>
      out.writeln('DEFINE_IMAGE $id ${_mimeNames[mime]} ${bytes.length}');
  @override
  void image(int id, double x, double y, double width, double height, double opacity) {
    out.write('IMAGE $id ');
    _nums([x, y, width, height, opacity]);
    out.writeln();
  }

  @override
  void maskBegin(int mode) => out.writeln('MASK_BEGIN ${_maskNames[mode]}');
  @override
  void maskContent() => out.writeln('MASK_CONTENT');
  @override
  void maskEnd() => out.writeln('MASK_END');

  @override
  void vertices(int imageId, Float32List xyuv, Uint16List indices, PaintView paint) {
    final nv = xyuv.length ~/ 4;
    out.write('VERTICES $imageId $nv');
    for (var k = 0; k < xyuv.length; k++) {
      out.write(' ${formatNum(xyuv[k])}');
    }
    out.write(' ${indices.length}');
    for (var k = 0; k < indices.length; k++) {
      out.write(' ${indices[k]}');
    }
    out.write(' ');
    _writePaint(paint);
    out.writeln();
  }
}
