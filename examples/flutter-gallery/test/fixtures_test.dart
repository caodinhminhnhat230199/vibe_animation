import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_gallery/fixtures.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('lists every fixture', () async {
    final expected = [
      for (final f in Directory('../../fixtures').listSync().whereType<File>())
        if (f.path.endsWith('.vbie') || f.path.endsWith('.vbie.json'))
          'assets/fixtures/${f.uri.pathSegments.last}',
    ]..sort();
    expect(expected, hasLength(17));
    expect(await fixtureAssets(rootBundle), expected);
  });
}
