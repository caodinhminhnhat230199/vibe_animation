import 'package:vbie_flutter/vbie_flutter.dart';

/// The state machine the gallery plays for [asset]: `Button` for the button fixtures, else
/// null (play the first animation).
String? stateMachineFor(String asset) =>
    asset.split('/').last.startsWith('button') ? 'Button' : null;

/// [log] with `HH:MM:SS.mmm name payload` for [e] at [at] in front, at most 20 entries.
List<String> appendEvent(List<String> log, VbieEvent e, DateTime at) {
  String two(int v) => '$v'.padLeft(2, '0');
  final time =
      '${two(at.hour)}:${two(at.minute)}:${two(at.second)}.'
      '${'${at.millisecond}'.padLeft(3, '0')}';
  final line = [time, e.name, if (e.payload.isNotEmpty) e.payload].join(' ');
  return [line, ...log.take(19)];
}
