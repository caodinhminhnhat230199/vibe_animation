import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';

import 'draw_list.dart';

const _maxEffectPixels = 4 * 1024 * 1024;
const _maxEffectSide = 8192;
const _maxStackSigma = 64.0;
const _maxOffset = 512.0;

/// Records a device-space offscreen layer. Flutter's native blur operates on the
/// flattened image, including for glow/shadow stacks, so nested effects do not replay child pictures twice.
final class EffectLayer {
  EffectLayer._(
    this.parent,
    this.bounds,
    this.inverse,
    this.opacity,
    this.blend,
    this.stack,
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
  final List<EffectStackEntry> stack;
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
    return openStack(parent, viewport, opacity, blend, [
      EffectStackEntry(
        kind: mode == 1 ? 1 : 2,
        sigma: math.min(sigma, 32),
        offsetX: 0,
        offsetY: 0,
        spread: 0,
        color: tint,
      ),
    ]);
  }

  static EffectLayer? openStack(
    Canvas parent,
    Rect? viewport,
    double opacity,
    BlendMode blend,
    List<EffectStackEntry> rawStack,
  ) {
    if (rawStack.isEmpty) return null;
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
    final clamped = rawStack
        .take(8)
        .map(
          (e) => EffectStackEntry(
            kind: e.kind,
            sigma: e.sigma.isFinite ? e.sigma.clamp(0.0, _maxStackSigma) : 0.0,
            offsetX: e.offsetX.isFinite ? e.offsetX.clamp(-_maxOffset, _maxOffset) : 0.0,
            offsetY: e.offsetY.isFinite ? e.offsetY.clamp(-_maxOffset, _maxOffset) : 0.0,
            spread: e.spread.isFinite ? e.spread.clamp(0.0, _maxStackSigma) : 0.0,
            color: e.color,
          ),
        )
        .toList(growable: false);
    return EffectLayer._(parent, bounds, inverse, opacity, blend, clamped);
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
    final offset = bounds.topLeft;
    final saves = parent.getSaveCount();
    parent.save();
    try {
      parent.transform(inverse.storage);
      parent.saveLayer(bounds, paint);
      var current = image;
      final owned = <ui.Image>[];
      try {
        for (final item in stack) {
          if (item.kind == 1 && item.sigma > 0) {
            current = _renderPass(bounds.size, (c) {
              final p = Paint()
                ..imageFilter = ui.ImageFilter.blur(
                  sigmaX: item.sigma,
                  sigmaY: item.sigma,
                  tileMode: TileMode.decal,
                );
              c.drawImage(current, Offset.zero, p);
            });
            owned.add(current);
          } else if (item.kind == 2 || item.kind == 3) {
            final dx = item.kind == 3 ? item.offsetX : 0.0;
            final dy = item.kind == 3 ? item.offsetY : 0.0;
            final effSigma = item.sigma + item.spread * 0.5;
            current = _renderPass(bounds.size, (c) {
              final p = Paint()
                ..colorFilter = ColorFilter.mode(Color(item.color), BlendMode.srcIn);
              if (effSigma > 0) {
                p.imageFilter = ui.ImageFilter.blur(
                  sigmaX: effSigma,
                  sigmaY: effSigma,
                  tileMode: TileMode.decal,
                );
              }
              c.drawImage(current, Offset(dx, dy), p);
              c.drawImage(current, Offset.zero, Paint());
            });
            owned.add(current);
          } else if (item.kind == 4) {
            final effSigma = item.sigma + item.spread * 0.5;
            current = _renderPass(bounds.size, (c) {
              c.drawImage(current, Offset.zero, Paint());
              final cutout = _renderPass(bounds.size, (mc) {
                mc.drawRect(Offset.zero & bounds.size, Paint()..color = Color(item.color));
                mc.drawImage(
                  current,
                  Offset(item.offsetX, item.offsetY),
                  Paint()..blendMode = BlendMode.dstOut,
                );
              });
              try {
                final p = Paint()..blendMode = BlendMode.srcATop;
                if (effSigma > 0) {
                  p.imageFilter = ui.ImageFilter.blur(
                    sigmaX: effSigma,
                    sigmaY: effSigma,
                    tileMode: TileMode.decal,
                  );
                }
                c.drawImage(cutout, Offset.zero, p);
              } finally {
                cutout.dispose();
              }
            });
            owned.add(current);
          } else if (item.kind == 5 && item.sigma > 0) {
            // Backdrop blur composites the layer over a blurred backdrop; avoid double-drawing `current`.
            continue;
          }
        }
        parent.drawImage(current, offset, Paint());
      } finally {
        for (final img in owned) {
          img.dispose();
        }
      }
    } finally {
      parent.restoreToCount(saves);
    }
  }

  static ui.Image _renderPass(Size size, void Function(Canvas c) draw) {
    final rec = ui.PictureRecorder();
    final c = Canvas(rec, Offset.zero & size);
    draw(c);
    final pic = rec.endRecording();
    try {
      return pic.toImageSync(size.width.toInt(), size.height.toInt());
    } finally {
      pic.dispose();
    }
  }
}
