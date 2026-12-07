import 'package:flutter/services.dart';

/// Where a `.vbie.json` file comes from.
sealed class VbieSource {
  const VbieSource();
  const factory VbieSource.asset(String path) = _AssetSource;
  const factory VbieSource.bytes(Uint8List bytes) = _BytesSource;

  Future<Uint8List> load();
}

final class _AssetSource extends VbieSource {
  const _AssetSource(this.path);
  final String path;

  @override
  Future<Uint8List> load() async => (await rootBundle.load(path)).buffer.asUint8List();
}

final class _BytesSource extends VbieSource {
  const _BytesSource(this.bytes);
  final Uint8List bytes;

  @override
  Future<Uint8List> load() async => bytes;
}
