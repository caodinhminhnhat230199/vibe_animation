import 'dart:ui';

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';

/// Frame statistics over a list of [FrameTiming]s.
class FpsStats {
  const FpsStats({required this.fps, required this.buildP90Ms, required this.rasterP90Ms});

  /// Average frames per second, from the vsync spacing of the first and last frame.
  factory FpsStats.from(List<FrameTiming> frames) {
    if (frames.length < 2) return const FpsStats(fps: 0, buildP90Ms: 0, rasterP90Ms: 0);
    final spanUs =
        frames.last.timestampInMicroseconds(FramePhase.vsyncStart) -
        frames.first.timestampInMicroseconds(FramePhase.vsyncStart);
    return FpsStats(
      fps: spanUs > 0 ? ((frames.length - 1) * 1e6 / spanUs).round() : 0,
      buildP90Ms: _p90Ms(frames.map((f) => f.buildDuration)),
      rasterP90Ms: _p90Ms(frames.map((f) => f.rasterDuration)),
    );
  }

  final int fps;
  final double buildP90Ms;
  final double rasterP90Ms;

  // Nearest-rank 90th percentile.
  static double _p90Ms(Iterable<Duration> durations) {
    final us = durations.map((d) => d.inMicroseconds).toList()..sort();
    return us[(us.length * 0.9).ceil() - 1] / 1000;
  }

  @override
  String toString() =>
      '$fps fps  build p90 ${buildP90Ms.toStringAsFixed(1)}ms  '
      'raster p90 ${rasterP90Ms.toStringAsFixed(1)}ms';
}

/// Shows [FpsStats] for the last two seconds of frames.
class FpsOverlay extends StatefulWidget {
  const FpsOverlay({super.key, this.benchmarkLabel});

  final String? benchmarkLabel;

  @override
  State<FpsOverlay> createState() => _FpsOverlayState();
}

/// A single ten-second sample following a two-second warm-up.
class BenchmarkTiming {
  int? _start;
  final _sample = <FrameTiming>[];
  bool _done = false;

  FpsStats? record(List<FrameTiming> timings) {
    if (_done) return null;
    for (final frame in timings) {
      final time = frame.timestampInMicroseconds(FramePhase.vsyncStart);
      final elapsed = time - (_start ??= time);
      if (elapsed < 2000000) continue;
      if (elapsed <= 12000000) _sample.add(frame);
      if (elapsed >= 12000000) {
        _done = true;
        return FpsStats.from(_sample);
      }
    }
    return null;
  }
}

class _FpsOverlayState extends State<FpsOverlay> with WidgetsBindingObserver {
  static const _windowUs = 2000000;
  final _frames = <FrameTiming>[];
  FpsStats _stats = const FpsStats(fps: 0, buildP90Ms: 0, rasterP90Ms: 0);
  var _benchmark = BenchmarkTiming();
  var _measured = false;
  var _foreground = true;

  @override
  void initState() {
    super.initState();
    SchedulerBinding.instance.addTimingsCallback(_onTimings);
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    SchedulerBinding.instance.removeTimingsCallback(_onTimings);
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _foreground = state == AppLifecycleState.resumed;
    if (!_foreground && !_measured) _benchmark = BenchmarkTiming();
  }

  void _onTimings(List<FrameTiming> timings) {
    if (timings.isEmpty || !mounted) return;
    final label = widget.benchmarkLabel;
    if (label != null) {
      if (!_foreground) return;
      final stats = _benchmark.record(timings);
      if (stats != null) {
        debugPrint('VBIE_BENCHMARK $label $stats');
        setState(() { _stats = stats; _measured = true; });
      }
      return;
    }
    _frames.addAll(timings);
    final cutoff = _frames.last.timestampInMicroseconds(FramePhase.vsyncStart) - _windowUs;
    _frames.removeWhere((f) => f.timestampInMicroseconds(FramePhase.vsyncStart) < cutoff);
    setState(() => _stats = FpsStats.from(_frames));
  }

  @override
  Widget build(BuildContext context) => DecoratedBox(
    decoration: const BoxDecoration(color: Color(0xCC000000)),
    child: Padding(
      padding: const EdgeInsets.all(6),
      child: Text(
        widget.benchmarkLabel != null && !_measured ? 'Measuring after warm-up…' : _stats.toString(),
        style: const TextStyle(color: Colors.white, fontSize: 12, fontFamily: 'Courier'),
      ),
    ),
  );
}
