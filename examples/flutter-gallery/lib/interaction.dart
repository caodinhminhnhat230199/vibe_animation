import 'package:flutter/material.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

/// The state machine the gallery plays for [asset]: `Button` for the button fixtures,
/// `Story` for the year recap, else null (play the first animation).
String? stateMachineFor(String asset) {
  final file = asset.split('/').last;
  if (file.startsWith('button')) return 'Button';
  return file.startsWith('year-recap') ? 'Story' : null;
}

/// [log] with `HH:MM:SS.mmm name payload` for [e] at [at] in front, at most 20 entries.
List<String> appendEvent(List<String> log, VbieEvent e, DateTime at) {
  String two(int v) => '$v'.padLeft(2, '0');
  final time =
      '${two(at.hour)}:${two(at.minute)}:${two(at.second)}.'
      '${'${at.millisecond}'.padLeft(3, '0')}';
  final line = [time, e.name, if (e.payload.isNotEmpty) e.payload].join(' ');
  return [line, ...log.take(19)];
}

/// Event log lines: fixed-width digits so the timestamps line up.
const logStyle = TextStyle(
  fontFamily: 'Courier',
  fontFamilyFallback: ['monospace'],
  fontSize: 12,
  fontFeatures: [FontFeature.tabularFigures()],
);

/// Fires the `success` trigger on every player; shown only while a state machine is set.
class FireSuccessButton extends StatelessWidget {
  const FireSuccessButton({super.key, required this.stateMachine, required this.controllers});

  final String stateMachine;
  final List<VbieController> controllers;

  @override
  Widget build(BuildContext context) => stateMachine.isEmpty
      ? const SizedBox.shrink()
      : OutlinedButton(
          onPressed: () {
            for (final c in controllers) {
              c.fireTrigger('success');
            }
          },
          child: const Text('Fire success'),
        );
}
