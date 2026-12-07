import 'dart:typed_data';

import 'package:flutter/rendering.dart';

import 'decoder.dart';
import 'path_cache.dart';

/// Replays [cmds] onto [canvas], defining paths into [cache].
void replay(Canvas canvas, List<Command> cmds, PathCache cache) {
  final paint = Paint();
  for (final c in cmds) {
    switch (c) {
      case DefinePath():
        cache.define(c);
      case Save():
        canvas.save();
      case Restore():
        canvas.restore();
      case Transform(:final m6):
        // [a c tx; b d ty] as a column-major 4x4.
        canvas.transform(
          Float64List.fromList([
            m6[0],
            m6[1],
            0,
            0,
            m6[2],
            m6[3],
            0,
            0,
            0,
            0,
            1,
            0,
            m6[4],
            m6[5],
            0,
            1,
          ]),
        );
      case FillSolid(:final pathId, :final argb, :final rule):
        final path = cache[pathId];
        if (path == null) continue; // cache was lost; skip until the next DEFINE_PATH
        path.fillType = rule == 1 ? PathFillType.evenOdd : PathFillType.nonZero;
        canvas.drawPath(path, paint..color = Color(argb));
    }
  }
}

/// Paints the draw list that [drawList] returns for the current size.
class ReplayPainter extends CustomPainter {
  ReplayPainter({required this.drawList, required this.cache, required super.repaint});

  final Uint8List Function(Size size) drawList;
  final PathCache cache;

  @override
  void paint(Canvas canvas, Size size) {
    // ponytail: decode allocates objects every frame; read ByteData directly in the
    // painter if profiling shows GC pressure.
    replay(canvas, decode(drawList(size)), cache);
  }

  @override
  bool shouldRepaint(ReplayPainter oldDelegate) => true;
}
