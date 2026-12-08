import 'decoder.dart';

const _verbPoints = [1, 1, 3, 0]; // MOVE, LINE, CUBIC, CLOSE
const _verbNames = ['M', 'L', 'C', 'Z'];

/// Debug-text number: round(v * 1000) half away from zero, integer formatting.
/// Same rule as Rust and TS.
String formatNum(double v) {
  final n = (v * 1000).round(); // half away from zero
  if (n == 0) return '0.000';
  final a = n.abs();
  return '${n < 0 ? '-' : ''}${a ~/ 1000}.${(a % 1000).toString().padLeft(3, '0')}';
}

/// Text form shared with the Rust and TS golden tests.
String debugDump(List<Command> cmds) {
  final out = StringBuffer();
  for (final c in cmds) {
    switch (c) {
      case DefinePath(:final id, :final verbs, :final points):
        final parts = <String>[];
        var pi = 0;
        for (final verb in verbs) {
          final n = verb < _verbPoints.length ? _verbPoints[verb] : 0;
          parts.add(verb < _verbNames.length ? _verbNames[verb] : '?');
          for (var k = 0; k < n * 2; k++) {
            parts.add(formatNum(points[pi * 2 + k]));
          }
          pi += n;
        }
        out.writeln('DEFINE_PATH $id ${parts.join(' ')}');
      case Save():
        out.writeln('SAVE');
      case Restore():
        out.writeln('RESTORE');
      case Transform(:final m6):
        out.writeln('TRANSFORM ${m6.map(formatNum).join(' ')}');
      case FillSolid(:final pathId, :final argb, :final rule):
        out.writeln(
          'FILL_SOLID $pathId 0x${argb.toRadixString(16).padLeft(8, '0')} '
          '${rule == 1 ? 'evenodd' : 'nonzero'}',
        );
    }
  }
  return out.toString();
}
