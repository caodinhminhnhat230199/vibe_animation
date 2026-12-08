import 'dart:ui';

import 'draw_list.dart';

/// Flutter [Path]s keyed by draw-list path id.
class PathCache {
  final _paths = <int, Path>{};

  /// Builds the path up to the first verb that lacks points (Call 7).
  void define(int id, PathView view) {
    final path = Path();
    var pi = 0;
    for (var i = 0; i < view.verbCount; i++) {
      final verb = view.verb(i);
      final n = switch (verb) {
        0 || 1 => 1,
        2 => 3,
        _ => 0,
      };
      if (pi + n > view.pointCount) break;
      switch (verb) {
        case 0:
          path.moveTo(view.x(pi), view.y(pi));
        case 1:
          path.lineTo(view.x(pi), view.y(pi));
        case 2:
          path.cubicTo(
            view.x(pi),
            view.y(pi), //
            view.x(pi + 1),
            view.y(pi + 1),
            view.x(pi + 2),
            view.y(pi + 2),
          );
        case 3:
          path.close();
      }
      pi += n;
    }
    _paths[id] = path;
  }

  void free(int id) => _paths.remove(id);

  Path? operator [](int id) => _paths[id];

  void clear() => _paths.clear();
}
