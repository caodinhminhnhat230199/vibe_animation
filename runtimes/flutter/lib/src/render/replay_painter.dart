import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';

import 'draw_list.dart';
import 'image_cache.dart';
import 'path_cache.dart';

/// Open layers beyond this make LAYER_BEGIN act as SAVE (ADR-0004).
const _maxLayerDepth = 32;

/// tiny-skia / Skia degenerate-gradient threshold.
const _degenerate = 1 / 32768;
const _blend = [
  BlendMode.srcOver,
  BlendMode.multiply,
  BlendMode.screen,
  BlendMode.overlay,
  BlendMode.darken,
  BlendMode.lighten,
  BlendMode.colorDodge,
  BlendMode.colorBurn,
  BlendMode.hardLight,
  BlendMode.softLight,
  BlendMode.difference,
  BlendMode.exclusion,
];
const _cap = [StrokeCap.butt, StrokeCap.round, StrokeCap.square];
const _join = [StrokeJoin.miter, StrokeJoin.round, StrokeJoin.bevel];

/// Clamped to [0, 1], NaN → 0 (opacities and stop positions).
double _unit(double v) => v >= 0 ? math.min(v, 1) : 0;
PathFillType _rule(int r) => r == 1 ? PathFillType.evenOdd : PathFillType.nonZero;

/// Replays [drawList] (ADR-0004 replay rules), defining paths into [paths] and images into
/// [images]. Saves/layers above the canvas's starting depth only; restores to it at the end.
/// Never throws on a malformed list: the commands before the malformed one are applied (Call 8).
void replay(Canvas canvas, Uint8List drawList, PathCache paths, VbieImageCache images) {
  final sink = _ReplaySink(canvas, paths, images);
  try {
    walkDrawList(drawList, sink);
  } on FormatException {
    // The core never sends a malformed list; stop here.
  } finally {
    sink.close();
  }
}

final class _ReplaySink implements DrawListSink {
  _ReplaySink(this.canvas, this.paths, this.images);
  final Canvas canvas;
  final PathCache paths;
  final VbieImageCache images;
  final _paint = Paint();
  final _layerPaint = Paint();
  final _m = Float64List(16)
    ..[10] = 1
    ..[15] = 1;

  /// One entry per open SAVE or LAYER_BEGIN; true for a layer (Call 3).
  final _stack = <bool>[];
  var _layers = 0;

  /// Opacity and blend of the collapsed one-draw layer being drawn, else 1 and srcOver.
  var _alpha = 1.0;
  var _blendMode = BlendMode.srcOver;

  void close() {
    if (_stack.isNotEmpty) canvas.restoreToCount(canvas.getSaveCount() - _stack.length);
  }

  Float64List _matrix(double a, double b, double c, double d, double tx, double ty) => _m
    ..[0] = a
    ..[1] = b
    ..[4] = c
    ..[5] = d
    ..[12] = tx
    ..[13] = ty;

  /// Sets the fill/stroke source of [_paint] (with the collapsed layer's alpha and blend); false
  /// to skip the paint (ADR-0004 gradient rules).
  bool _source(PaintView p) {
    if (!_color(p)) return false;
    _paint.blendMode = _blendMode;
    if (_alpha != 1) _paint.color = _paint.color.withValues(alpha: _paint.color.a * _alpha);
    return true;
  }

  bool _color(PaintView p) {
    _paint.shader = null;
    if (p.kind == 0) {
      _paint.color = Color(p.argb);
      return true;
    }
    final n = p.stopCount;
    if (n < 2) return false;
    // Stable sort by clamped position: ties keep wire order.
    final order = List.generate(n, (i) => i)
      ..sort((i, j) {
        final c = _unit(p.stopPosition(i)).compareTo(_unit(p.stopPosition(j)));
        return c != 0 ? c : i - j;
      });
    final colors = [for (final i in order) Color(p.stopArgb(i))];
    final double size;
    if (p.kind == 1) {
      final (dx, dy) = (p.x1 - p.x0, p.y1 - p.y0);
      size = fround(math.sqrt(dx * dx + dy * dy));
      if (![p.x0, p.y0, p.x1, p.y1, size].every((v) => v.isFinite)) return false;
    } else {
      size = p.radius;
      if (!(p.x0.isFinite && p.y0.isFinite && size.isFinite && size > 0)) return false;
    }
    if (size <= _degenerate) {
      _paint.color = colors.last;
      return true;
    }
    final stops = [for (final i in order) _unit(p.stopPosition(i))];
    _paint
      ..color = const Color(0xff000000)
      ..shader = p.kind == 1
          ? ui.Gradient.linear(
              Offset(p.x0, p.y0),
              Offset(p.x1, p.y1),
              colors,
              stops,
              TileMode.clamp,
            )
          : ui.Gradient.radial(Offset(p.x0, p.y0), size, colors, stops, TileMode.clamp);
    return true;
  }

  void _push(bool layer) {
    _stack.add(layer);
    if (layer) _layers++;
  }

  @override
  void definePath(int id, PathView path) => paths.define(id, path);
  @override
  void updatePath(int id, PathView path) => paths.define(id, path);
  @override
  void freePath(int id) => paths.free(id);

  @override
  void save() {
    canvas.save();
    _push(false);
  }

  @override
  void restore() {
    if (_stack.isEmpty) return; // never pop the host's state
    _alpha = 1;
    _blendMode = BlendMode.srcOver;
    canvas.restore();
    if (_stack.removeLast()) _layers--;
  }

  @override
  void layerEnd() => restore();

  @override
  void layerBegin(double opacity, int blend, bool singleDraw) {
    if (_layers >= _maxLayerDepth) return save();
    if (singleDraw) {
      // One draw then LAYER_END: that draw with the layer's alpha and blend, no offscreen.
      save();
      _alpha = _unit(opacity);
      _blendMode = _blend[blend];
      return;
    }
    _layerPaint
      ..color = Color.fromRGBO(0, 0, 0, _unit(opacity))
      ..blendMode = _blend[blend];
    canvas.saveLayer(null, _layerPaint);
    _push(true);
  }

  @override
  void transform(double a, double b, double c, double d, double tx, double ty) =>
      canvas.transform(_matrix(a, b, c, d, tx, ty));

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
    // A non-finite matrix skips the clip.
    if (!paths.contains(pathId) || ![a, b, c, d, tx, ty].every((v) => v.isFinite)) return;
    // A known empty path clips everything.
    final path = (paths[pathId] ?? Path()).transform(_matrix(a, b, c, d, tx, ty));
    canvas.clipPath(path..fillType = _rule(rule), doAntiAlias: true);
  }

  @override
  void fill(int pathId, int rule, PaintView paint) {
    final path = paths[pathId];
    if (path == null || !_source(paint)) return; // unknown, freed or empty: skip
    path.fillType = _rule(rule);
    canvas.drawPath(path, _paint..style = PaintingStyle.fill);
  }

  @override
  void stroke(int pathId, double thickness, int cap, int join, double miterLimit, PaintView paint) {
    final path = paths[pathId];
    if (path == null || !(thickness > 0 && thickness.isFinite) || !_source(paint)) return;
    _paint
      ..style = PaintingStyle.stroke
      ..strokeWidth = thickness
      ..strokeCap = _cap[cap]
      ..strokeJoin = _join[join]
      ..strokeMiterLimit = miterLimit.isFinite ? math.max(miterLimit, 1) : 4;
    canvas.drawPath(path, _paint);
  }

  @override
  void defineImage(int id, int mime, Uint8List bytes) => images.define(id, mime, bytes);

  @override
  void image(int id, double x, double y, double width, double height, double opacity) {
    final img = images[id];
    if (img == null || !(width > 0 && height > 0)) return;
    if (!(x.isFinite && y.isFinite && width.isFinite && height.isFinite)) return;
    canvas.drawImageRect(
      img,
      Rect.fromLTWH(0, 0, img.width.toDouble(), img.height.toDouble()),
      Rect.fromLTWH(x, y, width, height),
      _paint
        ..shader = null
        ..style = PaintingStyle.fill
        ..filterQuality = FilterQuality.low
        ..blendMode = _blendMode
        ..color = Color.fromRGBO(0, 0, 0, _unit(opacity) * _alpha),
    );
  }

  // Implemented in P3c Task 6.
  @override
  void maskBegin(int mode) {}
  @override
  void maskContent() {}
  @override
  void maskEnd() {}
}

/// Paints the draw list that [drawList] returns for the current size.
class ReplayPainter extends CustomPainter {
  ReplayPainter({
    required this.drawList,
    required this.paths,
    required this.images,
    required super.repaint,
  });

  final Uint8List Function(Size size) drawList;
  final PathCache paths;
  final VbieImageCache images;

  @override
  void paint(Canvas canvas, Size size) => replay(canvas, drawList(size), paths, images);

  @override
  bool shouldRepaint(ReplayPainter oldDelegate) => true;
}
