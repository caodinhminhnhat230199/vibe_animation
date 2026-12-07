import 'package:flutter/services.dart';

/// Where a `.vbie.json` file comes from. Asset sources compare by path; byte sources by
/// identity (comparing the contents every rebuild would cost more than a reload saves).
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

  // Equal paths are the same source, so a parent rebuild does not reload it.
  @override
  bool operator ==(Object other) => other is _AssetSource && other.path == path;

  @override
  int get hashCode => path.hashCode;
}

final class _BytesSource extends VbieSource {
  const _BytesSource(this.bytes);
  final Uint8List bytes;

  @override
  Future<Uint8List> load() async => bytes;
}
