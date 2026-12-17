import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';

const _maxEffectPixels = 4 * 1024 * 1024;
const _maxEffectSide = 8192;

/// Records a device-space offscreen layer. Flutter's native blur operates on the
/// flattened image, including for glow, so nested glows do not replay child pictures twice.
final class EffectLayer {
  EffectLayer._(
    this.parent,
    this.bounds,
    this.inverse,
    this.opacity,
    this.blend,
    this.mode,
    this.sigma,
    this.tint,
  ) {
    final source = parent.getTransform();
    canvas = Canvas(_recorder, Offset.zero & bounds.size)
      ..translate(-bounds.left, -bounds.top)
      ..transform(source);
  }

  final Canvas parent;
  final Rect bounds;
  final Matrix4 inverse;
  final double opacity;
  final BlendMode blend;
  final int mode;
  final double sigma;
  final int tint;
  final _recorder = ui.PictureRecorder();
  late final Canvas canvas;

  static EffectLayer? open(
    Canvas parent,
    Rect? viewport,
    double opacity,
    BlendMode blend,
    int mode,
    double sigma,
    int tint,
  ) {
    if (!sigma.isFinite || sigma <= 0) return null;
    final rect = viewport ?? parent.getDestinationClipBounds();
    if (!rect.isFinite || rect.isEmpty) return null;
    final bounds = Rect.fromLTRB(
      rect.left.floorToDouble(),
      rect.top.floorToDouble(),
      rect.right.ceilToDouble(),
      rect.bottom.ceilToDouble(),
    );
    if (bounds.width > _maxEffectSide ||
        bounds.height > _maxEffectSide ||
        bounds.width * bounds.height > _maxEffectPixels) {
      return null;
    }
    final inverse = Matrix4.tryInvert(Matrix4.fromFloat64List(parent.getTransform()));
    if (inverse == null || inverse.storage.any((value) => !value.isFinite)) return null;
    return EffectLayer._(parent, bounds, inverse, opacity, blend, mode, math.min(sigma, 32), tint);
  }

  void composite() {
    final picture = _recorder.endRecording();
    try {
      final image = picture.toImageSync(bounds.width.toInt(), bounds.height.toInt());
      try {
        _draw(image);
      } finally {
        image.dispose();
      }
    } finally {
      picture.dispose();
    }
  }

  void _draw(ui.Image image) {
    final paint = Paint()
      ..color = Color.fromRGBO(0, 0, 0, opacity)
      ..blendMode = blend;
    final filtered = Paint()
      ..imageFilter = ui.ImageFilter.blur(sigmaX: sigma, sigmaY: sigma, tileMode: TileMode.decal);
    final offset = bounds.topLeft;
    final saves = parent.getSaveCount();
    parent.save();
    try {
      parent.transform(inverse.storage);
      parent.saveLayer(bounds, paint);
      if (mode == 1) {
        parent.drawImage(image, offset, filtered);
      } else {
        filtered.colorFilter = ColorFilter.mode(Color(tint), BlendMode.srcIn);
        parent.drawImage(image, offset, filtered);
        parent.drawImage(image, offset, Paint());
      }
    } finally {
      parent.restoreToCount(saves);
    }
  }
}
