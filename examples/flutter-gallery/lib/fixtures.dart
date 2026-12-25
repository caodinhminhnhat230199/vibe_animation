import 'package:flutter/services.dart';

/// Every bundled animation (`assets/animations/*.vbie`), sorted. `scripts/build-gallery-assets.sh`
/// writes them from `fixtures/`.
Future<List<String>> fixtureAssets(AssetBundle bundle) async {
  final manifest = await AssetManifest.loadFromAssetBundle(bundle);
  return manifest
      .listAssets()
      .where((a) => a.startsWith('assets/animations/') && a.endsWith('.vbie'))
      .toList()
    ..sort();
}

/// File name of a fixture [asset], e.g. `button.vbie`.
String fixtureName(String asset) => asset.split('/').last;

/// The state machine to play for [asset]; null plays the first animation.
String? stateMachineFor(String asset) => switch (fixtureName(asset)) {
  'button.vbie' => 'Button',
  'lock-toggle.vbie' => 'Lock',
  'year-recap.vbie' => 'Story',
  _ => null,
};
