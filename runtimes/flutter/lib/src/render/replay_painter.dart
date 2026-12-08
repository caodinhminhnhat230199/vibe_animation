import 'dart:typed_data';

import 'package:flutter/rendering.dart';

import 'draw_list.dart';
import 'path_cache.dart';

/// Replays [drawList] onto [canvas], defining paths into [paths].
/// Temporary P0 subset (paths, save/restore, transform, solid fill); the rest is ignored.
void replay(Canvas canvas, Uint8List drawList, PathCache paths) =>
    walkDrawList(drawList, _ReplaySink(canvas, paths));

final class _ReplaySink implements DrawListSink {
  _ReplaySink(this.canvas, this.paths);
  final Canvas canvas;
  final PathCache paths;
  final _paint = Paint();
  final _m = Float64List(16)
    ..[10] = 1
    ..[15] = 1;
  var _depth = 0;

  @override
  void definePath(int id, PathView path) => paths.define(id, path);
  @override
  void updatePath(int id, PathView path) => paths.define(id, path);
  @override
  void freePath(int id) => paths.free(id);
  @override
  void save() {
    canvas.save();
    _depth++;
  }

  @override
  void restore() {
    if (_depth == 0) return; // never pop the host's state
    canvas.restore();
    _depth--;
  }

  @override
  void transform(double a, double b, double c, double d, double tx, double ty) {
    _m[0] = a;
    _m[1] = b;
    _m[4] = c;
    _m[5] = d;
    _m[12] = tx;
    _m[13] = ty;
    canvas.transform(_m);
  }

  @override
  void fill(int pathId, int rule, PaintView paint) {
    final path = paths[pathId];
    if (path == null || paint.kind != 0) return; // lost cache: skip until the next DEFINE_PATH
    path.fillType = rule == 1 ? PathFillType.evenOdd : PathFillType.nonZero;
    canvas.drawPath(path, _paint..color = Color(paint.argb));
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
  ) {}
  @override
  void stroke(
    int pathId,
    double thickness,
    int cap,
    int join,
    double miterLimit,
    PaintView paint,
  ) {}
  @override
  void layerBegin(double opacity, int blend) {}
  @override
  void layerEnd() {}
  @override
  void defineImage(int id, int mime, Uint8List bytes) {}
  @override
  void image(int id, double x, double y, double width, double height, double opacity) {}
}

/// Paints the draw list that [drawList] returns for the current size.
class ReplayPainter extends CustomPainter {
  ReplayPainter({required this.drawList, required this.cache, required super.repaint});

  final Uint8List Function(Size size) drawList;
  final PathCache cache;

  @override
  void paint(Canvas canvas, Size size) => replay(canvas, drawList(size), cache);

  @override
  bool shouldRepaint(ReplayPainter oldDelegate) => true;
}
