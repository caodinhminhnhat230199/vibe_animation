import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import '../bridge/native_instance.dart';
import '../render/image_cache.dart';
import '../render/path_cache.dart';
import '../render/replay_painter.dart';
import 'codegen_bindings.dart';
import 'vbie_source.dart';

part 'vbie_controller.dart';

/// Plays a vbie animation. The ticker follows [TickerMode] and [controller].
///
/// Pointers over the view drive the state machine's listeners (primary pointer and primary
/// button only; a paused view only lets hover end). [onEvent] gets the fired events in order,
/// once per frame.
class VbieView extends StatefulWidget {
  const VbieView({
    super.key,
    required this.source,
    this.controller,
    this.artboard,
    this.stateMachine,
    this.fit = VbieFit.contain,
    this.onEvent,
  });

  final VbieSource source;
  final VbieController? controller;
  final String? artboard;
  final String? stateMachine;
  final VbieFit fit;
  final ValueChanged<VbieEvent>? onEvent;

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
  int? _down; // the pointer that pressed the primary button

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
      old.controller?._detach(_instance);
      widget.controller?.addListener(_syncTicker);
      if (_instance case final inst?) {
        widget.controller?._attach(inst, _afterReset, _repaint, _snapshot);
      }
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
    // Calls made while the new file loads queue for it, not for the file on screen.
    widget.controller?._detach(_instance);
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
        _down = null;
        _resetCache();
        widget.controller?._attach(
          inst,
          _afterReset,
          _repaint,
          _snapshot,
        ); // replays the calls made before load
      });
    } catch (e, s) {
      // A failed reload keeps the old file on screen, so the controller drives it again.
      if (mounted && id == _loadId && _instance != null) {
        widget.controller?._attach(_instance!, _afterReset, _repaint, _snapshot);
      }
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

  void _repaint() => _frame.value++;

  Future<ui.Image> _snapshot(int width, int height) async {
    final inst = _instance;
    ui.Picture paint(Size size) {
      final recorder = ui.PictureRecorder();
      ReplayPainter(
        drawList: (s) => inst!.drawList(s.width, s.height, widget.fit),
        paths: _cache,
        images: _images,
        repaint: null,
      ).paint(Canvas(recorder, Offset.zero & size), size);
      return recorder.endRecording();
    }

    ui.Picture record() {
      if (!mounted || inst == null) throw StateError('vbie: the VbieView is gone');
      if (!identical(inst, _instance)) throw StateError('vbie: the VbieView shows another file now');
      final picture = paint(Size(width.toDouble(), height.toDouble()));
      // Pointers map through the view of the last draw: put the on-screen one back at once.
      if (context.findRenderObject() case RenderBox box when box.hasSize && !box.size.isEmpty) {
        paint(box.size).dispose();
      }
      _repaint();
      return picture;
    }

    record().dispose(); // sends the image definitions
    await _images.ready;
    final picture = record();
    try {
      return await picture.toImage(width, height);
    } finally {
      picture.dispose();
    }
  }

  void _afterReset() {
    _down = null;
    _repaint();
  }

  /// Decode completion repaints, also while paused.
  VbieImageCache _newImages() => VbieImageCache(onDecoded: _repaint);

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
    final inst = _instance;
    if (inst == null) return;
    // advance() is false when nothing changed (dt == 0, finished one-shot): skip the repaint.
    // ponytail: the ticker keeps running after a one-shot ends; stop it if battery matters.
    if (inst.advance(dt * (widget.controller?.speed ?? 1))) _repaint();
    // Drained every frame so the core queue never fills.
    for (final e in inst.events()) {
      if (!mounted || !identical(inst, _instance)) return; // a handler disposed or reloaded us
      // A throw must not escape: the ticker would never schedule its next frame.
      try {
        widget.onEvent?.call(e);
      } catch (err, stack) {
        FlutterError.reportError(
          FlutterErrorDetails(
            exception: err,
            stack: stack,
            library: 'vbie_flutter',
            context: ErrorDescription('while delivering a VbieView event'),
          ),
        );
      }
    }
  }

  /// Logical px relative to the view: the size `drawList` gets, so the core's fit maps them.
  void _pointer(VbiePointer kind, Offset p) {
    if (kind != VbiePointer.leave && !(widget.controller?.isPlaying ?? true)) return;
    _instance?.pointer(kind, p.dx, p.dy);
  }

  void _onDown(PointerDownEvent e) {
    if (_down != null || e.buttons & kPrimaryButton == 0) return; // second finger, other button
    _down = e.pointer;
    _pointer(VbiePointer.down, e.localPosition);
  }

  void _onMove(PointerMoveEvent e) {
    if (e.pointer == _down) _pointer(VbiePointer.move, e.localPosition);
  }

  void _onHover(PointerHoverEvent e) {
    if (_down == null) _pointer(VbiePointer.move, e.localPosition);
  }

  /// A finger or pen that lifts has no hover, so it also leaves.
  void _onUp(PointerUpEvent e) {
    if (e.pointer != _down) return;
    _down = null;
    _pointer(VbiePointer.up, e.localPosition);
    if (e.kind != PointerDeviceKind.mouse) _pointer(VbiePointer.leave, e.localPosition);
  }

  void _onCancel(PointerCancelEvent e) {
    if (e.pointer != _down) return;
    _down = null;
    _pointer(VbiePointer.leave, e.localPosition);
  }

  @override
  void reassemble() {
    super.reassemble();
    _resetCache(); // hot reload: treat the path cache as lost
  }

  @override
  void dispose() {
    widget.controller?.removeListener(_syncTicker);
    widget.controller?._detach(_instance);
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
    return MouseRegion(
      onExit: (e) => _pointer(VbiePointer.leave, e.localPosition),
      child: Listener(
        behavior: HitTestBehavior.opaque,
        onPointerDown: _onDown,
        onPointerUp: _onUp,
        onPointerMove: _onMove,
        onPointerHover: _onHover,
        onPointerCancel: _onCancel,
        child: RepaintBoundary(
          child: CustomPaint(
            size: Size.infinite,
            painter: ReplayPainter(
              drawList: (size) => inst.drawList(size.width, size.height, widget.fit),
              paths: _cache,
              images: _images,
              repaint: _frame,
              devicePixelRatio: View.of(context).devicePixelRatio,
            ),
          ),
        ),
      ),
    );
  }
}
