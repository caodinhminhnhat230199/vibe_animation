import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';

import 'draw_list.dart';
import 'effects.dart';
import 'image_cache.dart';
import 'mesh_sampling.dart';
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
void replay(
  Canvas canvas,
  Uint8List drawList,
  PathCache paths,
  VbieImageCache images, {
  Size? viewport,
  double devicePixelRatio = 1,
}) {
  final bounds = viewport == null
      ? null
      : MatrixUtils.transformRect(
          Matrix4.fromFloat64List(canvas.getTransform()),
          Offset.zero & viewport,
        );
  final sink = _ReplaySink(canvas, paths, images, bounds, devicePixelRatio);
  try {
    walkDrawList(drawList, sink);
  } on FormatException {
    // The core never sends a malformed list; stop here.
  } finally {
    sink.close();
  }
}

final _defaultLayerPaint = Paint();
final _lumaLayerPaint = Paint()
  ..colorFilter = const ColorFilter.matrix([
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0.2126,
    0.7152,
    0.0722,
    0,
    0,
  ]);
final _srcInPaint = Paint()..blendMode = BlendMode.srcIn;
final _srcOutPaint = Paint()..blendMode = BlendMode.srcOut;

enum _Kind { save, layer, effect, maskPhase, maskContent, cappedMaskBegin, cappedMaskContent }

final class _ReplaySink implements DrawListSink {
  _ReplaySink(this.canvas, this.paths, this.images, this.viewport, this.devicePixelRatio);
  Canvas canvas;
  final PathCache paths;
  final VbieImageCache images;
  final Rect? viewport;
  final double devicePixelRatio;
  final _paint = Paint();
  final _layerPaint = Paint();
  final _m = Float64List(16)
    ..[10] = 1
    ..[15] = 1;

  /// Unified stack for SAVE, LAYER_BEGIN, and MASK_* blocks; tuple stores (_Kind, mode).
  final _stack = <(_Kind, int)>[];
  final _effects = <EffectLayer>[];

  // Effect layers rasterize their intermediate picture at one pixel per canvas unit.
  double get _samplingPixelRatio => _effects.isEmpty ? devicePixelRatio : 1;
  var _layers = 0;

  /// Opacity and blend of the collapsed one-draw layer being drawn, else 1 and srcOver.
  var _alpha = 1.0;
  var _blendMode = BlendMode.srcOver;

  void close() {
    while (_stack.any(
      (e) =>
          e.$1 == _Kind.effect ||
          e.$1 == _Kind.maskPhase ||
          e.$1 == _Kind.maskContent ||
          e.$1 == _Kind.cappedMaskBegin ||
          e.$1 == _Kind.cappedMaskContent,
    )) {
      _popEntry();
    }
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

  void _push(_Kind kind, [int mode = 0]) {
    _stack.add((kind, mode));
    if (kind == _Kind.layer) _layers++;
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
    _push(_Kind.save);
  }

  @override
  void restore() {
    if (_stack.isEmpty) return; // never pop the host's state
    _popEntry();
  }

  void _popEntry() {
    if (_stack.isEmpty) return;
    _alpha = 1;
    _blendMode = BlendMode.srcOver;
    final (kind, mode) = _stack.removeLast();
    switch (kind) {
      case _Kind.save:
      case _Kind.cappedMaskBegin:
      case _Kind.cappedMaskContent:
        canvas.restore();
      case _Kind.layer:
        canvas.restore();
        _layers--;
      case _Kind.effect:
        final effect = _effects.removeLast();
        canvas = effect.parent;
        _layers--;
        effect.composite();
      case _Kind.maskPhase:
        // Incomplete mask ended without MASK_CONTENT: discard mask without drawing onto parent.
        if (mode == 1 || mode == 3) canvas.restore();
        canvas.restore();
        canvas.drawColor(const Color(0x00000000), BlendMode.clear);
        canvas.restore();
        _layers -= 2;
      case _Kind.maskContent:
        canvas.restore();
        canvas.restore();
        _layers -= 2;
    }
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
    _push(_Kind.layer);
  }

  @override
  void effectBegin(double opacity, int blend, int effect, double sigma, int tint) {
    if (_layers >= _maxLayerDepth) return save();
    final bounds = _effects.isEmpty ? viewport : Offset.zero & _effects.last.bounds.size;
    final layer = EffectLayer.open(
      canvas,
      bounds,
      _unit(opacity),
      _blend[blend],
      effect,
      sigma,
      tint,
    );
    if (layer == null) return layerBegin(opacity, blend, false);
    _effects.add(layer);
    _push(_Kind.effect);
    _layers++;
    canvas = layer.canvas;
  }

  @override
  void effectStackBegin(double opacity, int blend, List<EffectStackEntry> effects) {
    if (_layers >= _maxLayerDepth) return save();
    final bounds = _effects.isEmpty ? viewport : Offset.zero & _effects.last.bounds.size;
    final layer = EffectLayer.openStack(canvas, bounds, _unit(opacity), _blend[blend], effects);
    if (layer == null) return layerBegin(opacity, blend, false);
    _effects.add(layer);
    _push(_Kind.effect);
    _layers++;
    canvas = layer.canvas;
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
    if (!(width > 0 && height > 0 && x.isFinite && y.isFinite && width.isFinite && height.isFinite)) {
      return;
    }
    final transform = canvas.getTransform();
    double length(double a, double b) => math.sqrt(a * a + b * b);
    final projectedWidth = width * length(transform[0], transform[1]) * _samplingPixelRatio;
    final projectedHeight = height * length(transform[4], transform[5]) * _samplingPixelRatio;
    final img = images.sample(id, projectedWidth, projectedHeight);
    final base = images[id];
    if (img == null || base == null) return;
    final minified = projectedWidth < base.width || projectedHeight < base.height;
    canvas.drawImageRect(
      img,
      Rect.fromLTWH(0, 0, img.width.toDouble(), img.height.toDouble()),
      Rect.fromLTWH(x, y, width, height),
      _paint
        ..shader = null
        ..style = PaintingStyle.fill
        ..filterQuality = minified && identical(img, base)
            ? FilterQuality.medium
            : FilterQuality.low
        ..blendMode = _blendMode
        ..color = Color.fromRGBO(0, 0, 0, _unit(opacity) * _alpha),
    );
  }

  int _findMask(bool allowContent) {
    for (var k = _stack.length - 1; k >= 0; k--) {
      final kind = _stack[k].$1;
      if (kind == _Kind.save || kind == _Kind.layer || kind == _Kind.effect) continue;
      if (kind == _Kind.maskPhase || kind == _Kind.cappedMaskBegin) return k;
      if (allowContent && (kind == _Kind.maskContent || kind == _Kind.cappedMaskContent)) return k;
      return -1;
    }
    return -1;
  }

  @override
  void maskBegin(int mode) {
    if (_layers + 2 > _maxLayerDepth) {
      canvas.save();
      _stack.add((_Kind.cappedMaskBegin, mode));
      return;
    }
    canvas.saveLayer(null, _defaultLayerPaint);
    _layers += 2;
    canvas.save();
    if (mode == 1 || mode == 3) {
      canvas.saveLayer(null, _lumaLayerPaint);
      // Opaque black backing ensures unpremultiplied ColorFilter.matrix scales luminance by alpha.
      canvas.drawColor(const Color(0xFF000000), BlendMode.src);
    }
    _stack.add((_Kind.maskPhase, mode));
  }

  @override
  void maskContent() {
    final idx = _findMask(false);
    if (idx < 0) return;
    while (_stack.length > idx + 1) {
      restore();
    }
    final (kind, mode) = _stack.removeLast();
    _alpha = 1;
    _blendMode = BlendMode.srcOver;
    if (kind == _Kind.cappedMaskBegin) {
      canvas.restore();
      canvas.save();
      _stack.add((_Kind.cappedMaskContent, mode));
      return;
    }
    if (mode == 1 || mode == 3) canvas.restore();
    canvas.restore();
    canvas.saveLayer(null, (mode == 2 || mode == 3) ? _srcOutPaint : _srcInPaint);
    _stack.add((_Kind.maskContent, mode));
  }

  @override
  void maskEnd() {
    final idx = _findMask(true);
    if (idx < 0) return;
    while (_stack.length > idx + 1) {
      restore();
    }
    _popEntry();
  }

  @override
  void vertices(int imageId, Float32List xyuv, Uint16List indices, PaintView paint) {
    final nv = xyuv.length ~/ 4;
    if (nv == 0 || indices.length < 3) return;
    final positions = Float32List(nv * 2);
    for (var i = 0; i < nv; i++) {
      final x = xyuv[i * 4];
      final y = xyuv[i * 4 + 1];
      if (!x.isFinite || !y.isFinite) return;
      positions[i * 2] = x;
      positions[i * 2 + 1] = y;
    }
    if (imageId > 0) {
      final img = images[imageId];
      if (img == null) return;
      final a = paint.kind == 0 ? ((paint.argb >> 24) & 0xff) / 255.0 : 1.0;
      _paint
        ..style = PaintingStyle.fill
        ..blendMode = _blendMode
        ..color = Color.fromRGBO(0, 0, 0, _unit(a) * _alpha);
      drawTexturedMesh(
        canvas,
        _paint,
        images,
        imageId,
        img,
        xyuv,
        positions,
        indices,
        _samplingPixelRatio,
      );
      return;
    }
    if (!_source(paint)) return;
    _paint.style = PaintingStyle.fill;
    for (var k = 0; k + 2 < indices.length; k += 3) {
      final i0 = indices[k] * 2;
      final i1 = indices[k + 1] * 2;
      final i2 = indices[k + 2] * 2;
      final p = Path()
        ..moveTo(positions[i0], positions[i0 + 1])
        ..lineTo(positions[i1], positions[i1 + 1])
        ..lineTo(positions[i2], positions[i2 + 1])
        ..close();
      canvas.drawPath(p, _paint);
    }
  }
}

/// Paints the draw list that [drawList] returns for the current size.
class ReplayPainter extends CustomPainter {
  ReplayPainter({
    required this.drawList,
    required this.paths,
    required this.images,
    required super.repaint,
    this.devicePixelRatio = 1,
  });

  final double devicePixelRatio;
  final Uint8List Function(Size size) drawList;
  final PathCache paths;
  final VbieImageCache images;

  @override
  void paint(Canvas canvas, Size size) => replay(
    canvas,
    drawList(size),
    paths,
    images,
    viewport: size,
    devicePixelRatio: devicePixelRatio,
  );

  @override
  bool shouldRepaint(ReplayPainter oldDelegate) => true;
}
