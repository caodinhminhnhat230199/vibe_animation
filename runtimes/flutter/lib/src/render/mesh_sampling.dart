import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';

import 'image_cache.dart';

/// Selects the texture level from each triangle's UV-to-device transform.
void drawTexturedMesh(
  Canvas canvas,
  Paint paint,
  VbieImageCache cache,
  int imageId,
  ui.Image base,
  Float32List xyuv,
  Float32List positions,
  Uint16List indices,
  double devicePixelRatio,
) {
  final transform = canvas.getTransform();
  final triangles = indices.length ~/ 3 * 3;
  final identity = Matrix4.identity().storage;
  ui.Image? active;
  FilterQuality? filter;
  var start = 0;
  void draw(int end) {
    final image = active;
    if (image == null) return;
    final wholeMesh = start == 0 && end == triangles;
    final count = wholeMesh ? positions.length ~/ 2 : end - start;
    final xy = wholeMesh ? positions : Float32List(count * 2);
    final uv = Float32List(count * 2);
    for (var i = 0; i < count; i++) {
      final vertex = wholeMesh ? i : indices[start + i];
      final offset = i * 2;
      final source = vertex * 2;
      if (!wholeMesh) {
        xy[offset] = positions[source];
        xy[offset + 1] = positions[source + 1];
      }
      uv[offset] = xyuv[source * 2 + 2] * image.width;
      uv[offset + 1] = xyuv[source * 2 + 3] * image.height;
    }
    paint.shader = ui.ImageShader(
      image,
      TileMode.clamp,
      TileMode.clamp,
      identity,
      filterQuality: filter,
    );
    final vertices = ui.Vertices.raw(
      ui.VertexMode.triangles,
      xy,
      textureCoordinates: uv,
      indices: wholeMesh ? Uint16List.sublistView(indices, 0, end) : null,
    );
    canvas.drawVertices(vertices, BlendMode.modulate, paint);
  }

  for (var offset = 0; offset < triangles; offset += 3) {
    final scale =
        _projectedScale(
          xyuv,
          indices[offset] * 4,
          indices[offset + 1] * 4,
          indices[offset + 2] * 4,
          transform,
          base.width,
          base.height,
        ) *
        devicePixelRatio;
    final image = cache.sample(imageId, base.width * scale, base.height * scale) ?? base;
    final quality = scale < 1 && identical(image, base) ? FilterQuality.medium : FilterQuality.low;
    if (identical(active, image) && filter == quality) continue;
    draw(offset);
    start = offset;
    active = image;
    filter = quality;
  }
  draw(triangles);
}

double _projectedScale(
  Float32List xyuv,
  int a,
  int b,
  int c,
  Float64List transform,
  int width,
  int height,
) {
  final x1 = xyuv[b] - xyuv[a];
  final y1 = xyuv[b + 1] - xyuv[a + 1];
  final x2 = xyuv[c] - xyuv[a];
  final y2 = xyuv[c + 1] - xyuv[a + 1];
  final u1 = xyuv[b + 2] - xyuv[a + 2];
  final v1 = xyuv[b + 3] - xyuv[a + 3];
  final u2 = xyuv[c + 2] - xyuv[a + 2];
  final v2 = xyuv[c + 3] - xyuv[a + 3];
  final determinant = u1 * v2 - u2 * v1;
  if (determinant == 0 || !determinant.isFinite) return 1;
  double length(double x, double y) {
    final dx = x * transform[0] + y * transform[4];
    final dy = x * transform[1] + y * transform[5];
    return math.sqrt(dx * dx + dy * dy);
  }

  final area = determinant.abs();
  return math.min(
    length(x1 * v2 - x2 * v1, y1 * v2 - y2 * v1) / (area * width),
    length(x2 * u1 - x1 * u2, y2 * u1 - y1 * u2) / (area * height),
  );
}
