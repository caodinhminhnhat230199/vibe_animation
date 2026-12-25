import 'package:flutter/services.dart';

/// Every bundled fixture asset (`assets/fixtures/*.vbie` and `*.vbie.json`), sorted.
Future<List<String>> fixtureAssets(AssetBundle bundle) async {
  final manifest = await AssetManifest.loadFromAssetBundle(bundle);
  return manifest
      .listAssets()
      .where((a) =>
          a.startsWith('assets/fixtures/') && (a.endsWith('.vbie') || a.endsWith('.vbie.json')))
      .toList()
    ..sort();
}

/// File name of a fixture [asset], e.g. `button.vbie.json`.
String fixtureName(String asset) => asset.split('/').last;
