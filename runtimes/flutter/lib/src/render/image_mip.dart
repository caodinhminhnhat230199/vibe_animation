import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart' show compute;

Uint8List _halve((Uint8List, int, int) image) {
  final (source, width, height) = image;
  final w = math.max<int>(1, width ~/ 2);
  final h = math.max<int>(1, height ~/ 2);
  final target = Uint8List(w * h * 4);
  final area = width * height;
  for (var y = 0; y < h; y++) {
    final top = y * height;
    final bottom = (y + 1) * height;
    for (var x = 0; x < w; x++) {
      final left = x * width;
      final right = (x + 1) * width;
      var r = 0, g = 0, b = 0, a = 0;
      for (var sy = top ~/ h; sy < (bottom + h - 1) ~/ h; sy++) {
        final wy = math.min<int>(bottom, (sy + 1) * h) - math.max<int>(top, sy * h);
        for (var sx = left ~/ w; sx < (right + w - 1) ~/ w; sx++) {
          final weight = wy * (math.min<int>(right, (sx + 1) * w) - math.max<int>(left, sx * w));
          final i = (sy * width + sx) * 4;
          r += source[i] * weight;
          g += source[i + 1] * weight;
          b += source[i + 2] * weight;
          a += source[i + 3] * weight;
        }
      }
      final i = (y * w + x) * 4;
      target[i] = (r + area ~/ 2) ~/ area;
      target[i + 1] = (g + area ~/ 2) ~/ area;
      target[i + 2] = (b + area ~/ 2) ~/ area;
      target[i + 3] = (a + area ~/ 2) ~/ area;
    }
  }
  return target;
}

/// Build the next mip from premultiplied pixels. Large reductions run off the UI isolate.
Future<ui.Image?> halfImage(ui.Image image) async {
  final width = image.width;
  final height = image.height;
  final data = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
  if (data == null) return null;
  final source = data.buffer.asUint8List(data.offsetInBytes, data.lengthInBytes);
  final input = (source, width, height);
  final pixels = width * height > 65536 ? await compute(_halve, input) : _halve(input);
  final buffer = await ui.ImmutableBuffer.fromUint8List(pixels);
  final descriptor = ui.ImageDescriptor.raw(
    buffer,
    width: math.max<int>(1, width ~/ 2),
    height: math.max<int>(1, height ~/ 2),
    pixelFormat: ui.PixelFormat.rgba8888,
  );
  try {
    final codec = await descriptor.instantiateCodec();
    try {
      return (await codec.getNextFrame()).image;
    } finally {
      codec.dispose();
    }
  } finally {
    descriptor.dispose();
    buffer.dispose();
  }
}
