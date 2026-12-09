import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

/// Same semantics as runtimes/web/test/pixels.ts (shared contract Call 13).
typedef Tolerance = ({int maxChannelDiff, int maxBeyondPermille});
const defaultTolerance = (maxChannelDiff: 8, maxBeyondPermille: 5);

int _premul(int c, int a) => (c * a + 127) ~/ 255;

/// Straight RGBA8 in; compares premultiplied.
int countBeyond(Uint8List a, Uint8List b, int maxChannelDiff) {
  var beyond = 0;
  for (var i = 0; i < a.length; i += 4) {
    final aa = a[i + 3], ba = b[i + 3];
    var off = (aa - ba).abs() > maxChannelDiff;
    for (var k = 0; k < 3 && !off; k++) {
      off = (_premul(a[i + k], aa) - _premul(b[i + k], ba)).abs() > maxChannelDiff;
    }
    if (off) beyond++;
  }
  return beyond;
}

bool passes(int beyond, int width, int height, Tolerance t) =>
    beyond * 1000 <= t.maxBeyondPermille * width * height;

Map<String, Object?> overrides() =>
    jsonDecode(File('../../fixtures/golden-img/overrides.json').readAsStringSync())
        as Map<String, Object?>;

/// The override entry for [dir] (both fields required, `reason` ignored), else the default.
Tolerance tolerance(String dir, [Map<String, Object?>? all]) {
  final entry = (all ?? overrides())[dir];
  if (entry == null) return defaultTolerance;
  if (entry is! Map<String, Object?> ||
      entry['maxChannelDiff'] is! int ||
      entry['maxBeyondPermille'] is! int) {
    throw FormatException('bad tolerance for $dir');
  }
  return (
    maxChannelDiff: entry['maxChannelDiff']! as int,
    maxBeyondPermille: entry['maxBeyondPermille']! as int,
  );
}
