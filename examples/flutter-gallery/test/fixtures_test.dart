import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_gallery/fixtures.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('lists every fixture as a .vbie file', () async {
    final expected = [
      for (final f in Directory('../../fixtures').listSync().whereType<File>())
        if (f.path.endsWith('.vbie.json'))
          'assets/animations/${f.uri.pathSegments.last.replaceFirst('.vbie.json', '.vbie')}',
    ]..sort();
    expect(expected, hasLength(24));
    // Missing one? Run scripts/build-gallery-assets.sh.
    expect(await fixtureAssets(rootBundle), expected);
  });

  test('stateMachineFor names the state machine each file has', () {
    for (final f in Directory('../../fixtures').listSync().whereType<File>()) {
      if (!f.path.endsWith('.vbie.json')) continue;
      final objects = (jsonDecode(f.readAsStringSync()) as Map)['objects'] as List;
      final machines = [
        for (final o in objects)
          if ((o as Map)['type'] == 'StateMachine') o['name'],
      ];
      final name = f.uri.pathSegments.last.replaceFirst('.vbie.json', '.vbie');
      expect(stateMachineFor('assets/animations/$name'), machines.firstOrNull, reason: name);
    }
  });
}
