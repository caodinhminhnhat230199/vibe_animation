import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_gallery/fixtures.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('lists every .vbie file in assets/animations', () async {
    final expected = [
      for (final f in Directory('assets/animations').listSync().whereType<File>())
        if (f.path.endsWith('.vbie')) f.path,
    ]..sort();
    expect(expected, isNotEmpty);
    expect(await fixtureAssets(rootBundle), expected);
  });

  test('stateMachineFor picks by file name', () {
    expect(stateMachineFor('assets/animations/gato_input_password.vbie'), 'LoginCharacter');
    expect(stateMachineFor('assets/animations/lock-toggle.vbie'), 'Lock');
    expect(stateMachineFor('assets/animations/nay_nay.vbie'), 'Mascot');
    expect(stateMachineFor('assets/animations/year-recap.vbie'), 'Story');
    expect(stateMachineFor('assets/animations/loading-success.vbie'), isNull);
  });
}
