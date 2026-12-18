// Scenario conformance (plan Call 12): replays every fixtures/scenarios/*.json on the FFI
// instance with the Rust runner's protocol and compares each frame with the Rust goldens.
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/src/bridge/native_instance.dart';
import 'package:vbie_flutter/src/render/debug_dump.dart';

final Object skip = Platform.environment['VBIE_FFI_LIB'] == null ? 'VBIE_FFI_LIB not set' : false;
const fixtures = '../../fixtures';

/// Every `fixtures/scenarios/*.json`, sorted, like the Rust runner.
List<String> scenarioNames() => [
  for (final f in Directory('$fixtures/scenarios').listSync().whereType<File>())
    if (f.path.endsWith('.json')) f.uri.pathSegments.last.replaceAll(RegExp(r'\.json$'), ''),
]..sort();

Map<String, Object?> scenario(String name) =>
    jsonDecode(File('$fixtures/scenarios/$name.json').readAsStringSync()) as Map<String, Object?>;

/// Runs one action; false when the instance refused it. Strict like the Rust runner.
bool act(NativeInstance inst, Map<String, Object?> a) {
  double xy(String k) => switch (a[k]) {
    final num v => v.toDouble(),
    _ => 0,
  };
  return switch (a) {
    {'pointer': final String kind} => inst.pointer(
      VbiePointer.values.byName(kind),
      xy('x'),
      xy('y'),
    ),
    {'setBool': final String name} => inst.setBool(name, a['value']! as bool),
    {'setNumber': final String name} => inst.setNumber(name, (a['value']! as num).toDouble()),
    {'fireTrigger': final String name} => inst.fireTrigger(name),
    {'key': final String code} => inst.key(code, a['down'] as bool? ?? true),
    _ => throw FormatException('unknown action $a'),
  };
}

/// Expected events of a step (name and payload required).
List<VbieEvent> want(Object? list) => [
  for (final e in ((list ?? const []) as List<Object?>).cast<Map<String, Object?>>())
    VbieEvent(e['name']! as String, e['payload']! as String),
];

/// The protocol: frame 00 after creation, then one per step, each drawn after
/// `invalidatePaths`; every drain is checked.
List<Uint8List> run(String name, Map<String, Object?> s) {
  final inst = NativeInstance.load(
    File('$fixtures/${s['fixture']! as String}').readAsBytesSync(),
    artboard: s['artboard'] as String?,
    stateMachine: s['stateMachine'] as String?,
  );
  try {
    final view = s['view']! as Map<String, Object?>;
    final fit = VbieFit.values.byName(view['fit']! as String);
    final (w, h) = ((view['width']! as num).toDouble(), (view['height']! as num).toDouble());
    Uint8List frame() {
      inst.invalidatePaths();
      return Uint8List.fromList(inst.drawList(w, h, fit)); // the view dies at the next draw
    }

    final out = [frame()];
    expect(inst.events(), want(s['initialEvents']), reason: '$name 00');
    final steps = s['steps']! as List<Object?>;
    for (var i = 1; i <= steps.length; i++) {
      final step = steps[i - 1]! as Map<String, Object?>;
      for (final a in (step['actions'] ?? const []) as List<Object?>) {
        expect(act(inst, a! as Map<String, Object?>), isTrue, reason: '$name step $i: $a failed');
      }
      inst.advance(switch (step['advance']) {
        final num v => v.toDouble(),
        _ => 0,
      }); // like Rust: as_f64().unwrap_or(0)
      out.add(frame());
      expect(inst.events(), want(step['events']), reason: '$name step $i');
    }
    return out;
  } finally {
    inst.dispose();
  }
}

void main() {
  final names = scenarioNames();

  test('scenarios include button', () => expect(names, contains('button')));

  for (final name in names) {
    test('scenario $name matches the Rust goldens', () {
      final frames = run(name, scenario(name));
      final dir = '$fixtures/golden-scenario/$name';
      // Exactly NN.{bin,png,txt} per frame, like the Rust runner: no stale or missing golden.
      final files = Directory(dir).listSync().map((f) => f.uri.pathSegments.last).toList()..sort();
      final want = [
        for (var i = 0; i < frames.length; i++)
          for (final x in ['bin', 'png', 'txt']) '${'$i'.padLeft(2, '0')}.$x',
      ]..sort();
      expect(files, want);
      for (var i = 0; i < frames.length; i++) {
        final nn = '$i'.padLeft(2, '0');
        expect(
          debugDump(frames[i]),
          File('$dir/$nn.txt').readAsStringSync(),
          reason: '$name/$nn.txt',
        );
        expect(frames[i], File('$dir/$nn.bin').readAsBytesSync(), reason: '$name/$nn.bin');
      }
    }, skip: skip);
  }

  test('a wrong event fails the runner', () {
    final s = scenario('button');
    ((s['steps']! as List<Object?>)[3]! as Map<String, Object?>)['events'] = <Object?>[];
    expect(
      () => run('button', s),
      throwsA(
        isA<TestFailure>().having((e) => e.message, 'message', matches(RegExp(r'button step 4\b'))),
      ),
    );
  }, skip: skip);
}
