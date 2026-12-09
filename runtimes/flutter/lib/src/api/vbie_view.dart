import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import '../bridge/native_instance.dart';
import '../render/image_cache.dart';
import '../render/path_cache.dart';
import '../render/replay_painter.dart';
import 'vbie_controller.dart';
import 'vbie_source.dart';

/// Plays a vbie animation. The ticker follows [TickerMode] and [controller].
class VbieView extends StatefulWidget {
  const VbieView({
    super.key,
    required this.source,
    this.controller,
    this.artboard,
    this.stateMachine,
    this.fit = VbieFit.contain,
  });

  final VbieSource source;
  final VbieController? controller;
  final String? artboard;
  final String? stateMachine;
  final VbieFit fit;

  @override
  State<VbieView> createState() => _VbieViewState();
}

class _VbieViewState extends State<VbieView> with SingleTickerProviderStateMixin {
  late final Ticker _ticker;
  final _frame = ValueNotifier<int>(0);
  NativeInstance? _instance;
  PathCache _cache = PathCache();
  late VbieImageCache _images = _newImages();
  Duration _last = Duration.zero;
  int _loadId = 0;

  @override
  void initState() {
    super.initState();
    // Eager: a lazy ticker would first be created in dispose() if the view unmounts mid-load.
    _ticker = createTicker(_onTick);
    widget.controller?.addListener(_syncTicker);
    _load();
  }

  @override
  void didUpdateWidget(VbieView old) {
    super.didUpdateWidget(old);
    if (old.controller != widget.controller) {
      old.controller?.removeListener(_syncTicker);
      widget.controller?.addListener(_syncTicker);
      _syncTicker();
    }
    if (old.source != widget.source ||
        old.artboard != widget.artboard ||
        old.stateMachine != widget.stateMachine) {
      _load();
    }
  }

  Future<void> _load() async {
    final id = ++_loadId;
    try {
      final bytes = await widget.source.load();
      if (!mounted || id != _loadId) return;
      final inst = NativeInstance.load(
        bytes,
        artboard: widget.artboard,
        stateMachine: widget.stateMachine,
      );
      setState(() {
        _instance?.dispose();
        _instance = inst;
        _resetCache();
      });
    } catch (e, s) {
      FlutterError.reportError(
        FlutterErrorDetails(
          exception: e,
          stack: s,
          library: 'vbie_flutter',
          context: ErrorDescription('while loading a VbieView source'),
        ),
      );
    }
    _syncTicker();
  }

  /// Decode completion repaints, also while paused.
  VbieImageCache _newImages() => VbieImageCache(onDecoded: () => _frame.value++);

  /// Fresh caches have no paths or images, so the native side must re-send them.
  void _resetCache() {
    _cache = PathCache();
    _images.dispose();
    _images = _newImages();
    _instance?.invalidatePaths();
  }

  void _syncTicker() {
    if (!mounted) return;
    final play = _instance != null && (widget.controller?.isPlaying ?? true);
    if (play && !_ticker.isActive) {
      _last = Duration.zero;
      _ticker.start();
    } else if (!play && _ticker.isActive) {
      _ticker.stop();
    }
  }

  void _onTick(Duration elapsed) {
    final dt = ((elapsed - _last).inMicroseconds / 1e6).clamp(0.0, 0.1);
    _last = elapsed;
    // advance() is false when nothing changed (dt == 0, finished one-shot): skip the repaint.
    // ponytail: the ticker keeps running after a one-shot ends; stop it if battery matters.
    if (_instance?.advance(dt) ?? false) _frame.value++;
  }

  @override
  void reassemble() {
    super.reassemble();
    _resetCache(); // hot reload: treat the path cache as lost
  }

  @override
  void dispose() {
    widget.controller?.removeListener(_syncTicker);
    _ticker.dispose();
    _frame.dispose();
    _images.dispose();
    _instance?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final inst = _instance;
    if (inst == null) return const SizedBox.expand();
    return RepaintBoundary(
      child: CustomPaint(
        size: Size.infinite,
        painter: ReplayPainter(
          drawList: (size) => inst.drawList(size.width, size.height, widget.fit),
          paths: _cache,
          images: _images,
          repaint: _frame,
        ),
      ),
    );
  }
}
