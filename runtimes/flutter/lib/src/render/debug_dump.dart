import 'decoder.dart';

const _verbPoints = [1, 1, 3, 0]; // MOVE, LINE, CUBIC, CLOSE
const _verbNames = ['M', 'L', 'C', 'Z'];

String _num(double v) => (v.abs() < 0.0005 ? 0.0 : v).toStringAsFixed(3);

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
            parts.add(_num(points[pi * 2 + k]));
          }
          pi += n;
        }
        out.writeln('DEFINE_PATH $id ${parts.join(' ')}');
      case Save():
        out.writeln('SAVE');
      case Restore():
        out.writeln('RESTORE');
      case Transform(:final m6):
        out.writeln('TRANSFORM ${m6.map(_num).join(' ')}');
      case FillSolid(:final pathId, :final argb, :final rule):
        out.writeln(
          'FILL_SOLID $pathId 0x${argb.toRadixString(16).padLeft(8, '0')} '
          '${rule == 1 ? 'evenodd' : 'nonzero'}',
        );
    }
  }
  return out.toString();
}
