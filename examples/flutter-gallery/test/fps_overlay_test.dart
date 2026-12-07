import 'dart:ui';

import 'package:flutter_gallery/fps_overlay.dart';
import 'package:flutter_test/flutter_test.dart';

FrameTiming _frame(int startUs, {int buildUs = 3000, int rasterUs = 4000}) => FrameTiming(
  vsyncStart: startUs,
  buildStart: startUs,
  buildFinish: startUs + buildUs,
  rasterStart: startUs + buildUs,
  rasterFinish: startUs + buildUs + rasterUs,
  rasterFinishWallTime: startUs + buildUs + rasterUs,
);

void main() {
  test('120 frames in 1s, build 3ms, raster 4ms', () {
    final frames = [for (var i = 0; i < 120; i++) _frame(i * 1000000 ~/ 120)];
    final stats = FpsStats.from(frames);
    expect(stats.fps, 120);
    expect(stats.buildP90Ms, closeTo(3.0, 1e-9));
    expect(stats.rasterP90Ms, closeTo(4.0, 1e-9));
    expect(stats.toString(), '120 fps  build p90 3.0ms  raster p90 4.0ms');
  });

  test('p90 picks the nearest rank', () {
    final frames = [for (var i = 0; i < 10; i++) _frame(i * 16667, buildUs: (i + 1) * 1000)];
    expect(FpsStats.from(frames).buildP90Ms, closeTo(9.0, 1e-9));
  });

  test('fewer than two frames yields zeros', () {
    expect(FpsStats.from(const []).fps, 0);
    expect(FpsStats.from([_frame(0)]).fps, 0);
  });
}
