import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui';

import 'draw_list.dart';

final _f32 = Float32List(1);

/// [v] rounded to f32 (JS `Math.fround`).
double fround(double v) => (_f32..[0] = v)[0];

/// Flutter [Path]s keyed by draw-list path id. A known id may hold no path:
/// its geometry is empty (tiny-skia `PathBuilder::finish() == None`).
class PathCache {
  final _paths = <int, Path?>{};

  /// Built up to the first verb lacking points (Call 7), mirroring tiny-skia's
  /// `PathBuilder` like the TS replayer: a LINE or CUBIC with no open contour
  /// first moves to the last MOVE point ((0, 0) at the start), consecutive
  /// MOVEs keep the last one, a CLOSE first or repeated is dropped. Empty when
  /// at most one verb is kept or the kept points' bounds are not finite in f32.
  void define(int id, PathView view) {
    final path = Path();
    var minX = double.infinity, minY = double.infinity;
    var maxX = double.negativeInfinity, maxY = double.negativeInfinity;
    // NaN propagates through min/max and fails the finite check below.
    void at(double x, double y) {
      minX = math.min(minX, x);
      minY = math.min(minY, y);
      maxX = math.max(maxX, x);
      maxY = math.max(maxY, y);
    }

    var kept = 0;
    var last = -1; // last kept verb
    var needMove = true;
    double mx = 0, my = 0; // last MOVE point; enters the bounds once a later verb keeps it
    void move(double x, double y) {
      if (last != 0) kept++;
      last = 0;
      (mx, my, needMove) = (x, y, false);
      path.moveTo(x, y);
    }

    void keep(int verb) {
      if (last == 0) at(mx, my);
      kept++;
      last = verb;
    }

    var pi = 0;
    for (var i = 0; i < view.verbCount; i++) {
      final verb = view.verb(i);
      final n = const [1, 1, 3, 0][verb];
      if (pi + n > view.pointCount) break;
      if (verb == 0) {
        move(view.x(pi), view.y(pi));
      } else if (verb == 3) {
        if (kept > 0 && last != 3) {
          keep(3);
          path.close();
        }
        needMove = true;
      } else {
        if (needMove) move(mx, my);
        keep(verb);
        for (var k = pi; k < pi + n; k++) {
          at(view.x(k), view.y(k));
        }
        if (verb == 1) {
          path.lineTo(view.x(pi), view.y(pi));
        } else {
          path.cubicTo(
            view.x(pi),
            view.y(pi),
            view.x(pi + 1),
            view.y(pi + 1),
            view.x(pi + 2),
            view.y(pi + 2),
          );
        }
      }
      pi += n;
    }
    if (last == 0) at(mx, my);
    // Width and height must not overflow f32 (tiny-skia `Rect::from_ltrb`).
    final ok =
        kept > 1 &&
        [minX, minY, maxX, maxY, fround(maxX - minX), fround(maxY - minY)].every((v) => v.isFinite);
    _paths[id] = ok ? path : null;
  }

  void free(int id) => _paths.remove(id);

  /// Whether [id] is defined, even with empty geometry.
  bool contains(int id) => _paths.containsKey(id);

  /// The path of [id]; null when unknown or empty.
  Path? operator [](int id) => _paths[id];

  void clear() => _paths.clear();
}
