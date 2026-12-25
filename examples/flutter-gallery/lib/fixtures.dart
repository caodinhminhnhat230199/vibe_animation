import 'package:flutter/services.dart';

/// Every bundled animation (`assets/animations/*.vbie`), sorted.
Future<List<String>> fixtureAssets(AssetBundle bundle) async {
  final manifest = await AssetManifest.loadFromAssetBundle(bundle);
  return manifest
      .listAssets()
      .where((a) => a.startsWith('assets/animations/') && a.endsWith('.vbie'))
      .toList()
    ..sort();
}

/// File name of [asset], e.g. `button.vbie`.
String fixtureName(String asset) => asset.split('/').last;

/// The state machine to play for [asset]; null plays the first animation. Add a line for each new
/// file that has one.
String? stateMachineFor(String asset) => switch (fixtureName(asset)) {
  'gato_input_password.vbie' => 'LoginCharacter',
  'lock-toggle.vbie' => 'Lock',
  'nay_nay.vbie' => 'Mascot',
  'year-recap.vbie' => 'Story',
  _ => null,
};
