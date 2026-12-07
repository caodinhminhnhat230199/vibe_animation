import 'dart:ui';

import 'decoder.dart';

/// Flutter [Path]s keyed by draw-list path id.
class PathCache {
  final _paths = <int, Path>{};

  void define(DefinePath c) {
    final path = Path();
    final p = c.points;
    var i = 0;
    for (final verb in c.verbs) {
      final n = switch (verb) {
        0 || 1 => 2,
        2 => 6,
        _ => 0,
      };
      if (i + n > p.length) break; // malformed: fewer points than verbs need
      switch (verb) {
        case 0:
          path.moveTo(p[i], p[i + 1]);
        case 1:
          path.lineTo(p[i], p[i + 1]);
        case 2:
          path.cubicTo(p[i], p[i + 1], p[i + 2], p[i + 3], p[i + 4], p[i + 5]);
        case 3:
          path.close();
      }
      i += n;
    }
    _paths[c.id] = path;
  }

  Path? operator [](int id) => _paths[id];

  void clear() => _paths.clear();
}
