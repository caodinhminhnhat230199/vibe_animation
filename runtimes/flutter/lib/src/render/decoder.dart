import 'dart:typed_data';

/// One draw-list command (P0 format: little-endian, no padding).
sealed class Command {
  const Command();
}

final class DefinePath extends Command {
  const DefinePath(this.id, this.verbs, this.points);
  final int id;

  /// 0 = MOVE (1 point), 1 = LINE (1), 2 = CUBIC (3), 3 = CLOSE (0).
  final Uint8List verbs;

  /// Interleaved x, y.
  final Float32List points;
}

final class Save extends Command {
  const Save();
}

final class Restore extends Command {
  const Restore();
}

final class Transform extends Command {
  const Transform(this.m6);

  /// `a b c d tx ty`; the matrix `[a c tx; b d ty]` multiplies the current one.
  final Float64List m6;
}

final class FillSolid extends Command {
  const FillSolid(this.pathId, this.argb, this.rule);
  final int pathId;
  final int argb;

  /// 0 = nonZero, 1 = evenOdd.
  final int rule;
}

/// Decodes a P0 draw list. Throws [FormatException] on malformed input.
List<Command> decode(Uint8List bytes) {
  final view = ByteData.sublistView(bytes);
  final cmds = <Command>[];
  var p = 0;
  void need(int n, int start) {
    if (p + n > bytes.length) {
      throw FormatException('truncated command', bytes, start);
    }
  }

  int u32() {
    final v = view.getUint32(p, Endian.little);
    p += 4;
    return v;
  }

  double f32() {
    final v = view.getFloat32(p, Endian.little);
    p += 4;
    return v;
  }

  while (p < bytes.length) {
    final start = p;
    switch (bytes[p++]) {
      case 0x01:
        need(8, start);
        final id = u32();
        final verbCount = u32();
        need(verbCount + 4, start);
        final verbs = Uint8List.fromList(bytes.sublist(p, p + verbCount));
        p += verbCount;
        final pointCount = u32();
        need(pointCount * 8, start);
        final points = Float32List(pointCount * 2);
        for (var i = 0; i < points.length; i++) {
          points[i] = f32();
        }
        cmds.add(DefinePath(id, verbs, points));
      case 0x02:
        cmds.add(const Save());
      case 0x03:
        cmds.add(const Restore());
      case 0x04:
        need(24, start);
        cmds.add(Transform(Float64List.fromList([for (var i = 0; i < 6; i++) f32()])));
      case 0x05:
        need(9, start);
        final pathId = u32();
        final argb = u32();
        cmds.add(FillSolid(pathId, argb, bytes[p++] == 1 ? 1 : 0));
      case final op:
        throw FormatException(
          'unknown opcode 0x${op.toRadixString(16).padLeft(2, '0')}',
          bytes,
          start,
        );
    }
  }
  return cmds;
}
