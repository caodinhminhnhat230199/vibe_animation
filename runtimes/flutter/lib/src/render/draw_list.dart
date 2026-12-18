import 'dart:typed_data';

/// Reused by the walker for every path; valid only during the sink call.
final class PathView {
  late ByteData _view;
  late Uint8List _bytes;
  int _verbsAt = 0;
  int _verbCount = 0;
  int _pointsAt = 0;
  int _pointCount = 0;

  /// 0 = MOVE (1 point), 1 = LINE (1), 2 = CUBIC (3), 3 = CLOSE (0).
  int get verbCount => _verbCount;
  int verb(int i) => _bytes[_verbsAt + i];
  int get pointCount => _pointCount;
  double x(int i) => _view.getFloat32(_pointsAt + i * 8, Endian.little);
  double y(int i) => _view.getFloat32(_pointsAt + i * 8 + 4, Endian.little);
}

/// Reused for every paint. kind 0 solid (argb); 1 linear (x0, y0, x1, y1);
/// 2 radial (x0, y0 = center, radius). Fields a kind does not use are 0.
final class PaintView {
  late ByteData _view;
  int _stopsAt = 0;
  int _kind = 0;
  int _argb = 0;
  double _x0 = 0, _y0 = 0, _x1 = 0, _y1 = 0, _radius = 0;
  int _stopCount = 0;

  int get kind => _kind;
  int get argb => _argb;
  double get x0 => _x0;
  double get y0 => _y0;
  double get x1 => _x1;
  double get y1 => _y1;
  double get radius => _radius;
  int get stopCount => _stopCount;
  double stopPosition(int i) => _view.getFloat32(_stopsAt + i * 8, Endian.little);
  int stopArgb(int i) => _view.getUint32(_stopsAt + i * 8 + 4, Endian.little);

  void _reset(int kind) {
    _kind = kind;
    _argb = _stopCount = 0;
    _x0 = _y0 = _x1 = _y1 = _radius = 0;
  }
}

/// One entry of `OP_EFFECT_STACK_BEGIN` (draw list v1.6).
final class EffectStackEntry {
  const EffectStackEntry({
    required this.kind,
    required this.sigma,
    required this.offsetX,
    required this.offsetY,
    required this.spread,
    required this.color,
  });

  final int kind;
  final double sigma;
  final double offsetX;
  final double offsetY;
  final double spread;
  final int color;
}

abstract interface class DrawListSink {
  void definePath(int id, PathView path);
  void updatePath(int id, PathView path);
  void freePath(int id);
  void save();
  void restore();
  void transform(double a, double b, double c, double d, double tx, double ty);
  void clipPath(int pathId, int rule, double a, double b, double c, double d, double tx, double ty);
  void fill(int pathId, int rule, PaintView paint);
  void stroke(int pathId, double thickness, int cap, int join, double miterLimit, PaintView paint);

  /// [singleDraw]: the next command is one FILL_SOLID, FILL_LINEAR, FILL_RADIAL, STROKE or IMAGE
  /// and the one after it is LAYER_END (ADR-0004 layer collapse).
  void layerBegin(double opacity, int blend, bool singleDraw);
  void effectBegin(double opacity, int blend, int effect, double sigma, int tint);
  void effectStackBegin(double opacity, int blend, List<EffectStackEntry> effects);
  void layerEnd();

  /// [bytes] is a view into the input: copy to keep.
  void defineImage(int id, int mime, Uint8List bytes);
  void image(int id, double x, double y, double width, double height, double opacity);

  /// Masking opcodes (draw list v1.1): mode 0 alpha, 1 luminance, 2 alpha-inverted, 3 luminance-inverted.
  void maskBegin(int mode);
  void maskContent();
  void maskEnd();

  /// Triangle mesh vertices (`0x14`, draw list v1.7): [xyuv] length = nv * 4, indices = triCount * 3.
  void vertices(int imageId, Float32List xyuv, Uint16List indices, PaintView paint);
}

/// Calls [sink] once per command of a draw list v1 (little-endian, no padding).
/// Throws [FormatException] whose message is the Rust `DecodeError` Display;
/// commands before the malformed one have been delivered.
void walkDrawList(Uint8List bytes, DrawListSink sink) {
  final view = ByteData.sublistView(bytes);
  final path = PathView()
    .._view = view
    .._bytes = bytes;
  final paint = PaintView().._view = view;
  var p = 0;
  FormatException err(String m) => FormatException(m);
  // Every read goes through here, in Rust's read order, so offsets match.
  int take(int n) {
    if (n > bytes.length - p) throw err('buffer truncated at offset $p');
    final at = p;
    p += n;
    return at;
  }

  int u8() => bytes[take(1)];
  int u16() => view.getUint16(take(2), Endian.little);
  int u32() => view.getUint32(take(4), Endian.little);
  double f32() => view.getFloat32(take(4), Endian.little);
  int enumU8(String field, int count) {
    final at = p;
    final v = u8();
    if (v >= count) throw err('unknown $field $v at offset $at');
    return v;
  }

  int rule() {
    final at = p;
    final v = u8();
    if (v > 1) throw err('unknown fill rule $v at offset $at');
    return v;
  }

  void pathBody() {
    final verbCount = u32();
    final at = take(verbCount);
    for (var i = 0; i < verbCount; i++) {
      if (bytes[at + i] > 3) throw err('unknown path verb ${bytes[at + i]} at offset ${at + i}');
    }
    final pointCount = u32();
    path
      .._verbsAt = at
      .._verbCount = verbCount
      .._pointCount = pointCount
      .._pointsAt = take(pointCount * 8);
  }

  void solid() => paint
    .._reset(0)
    .._argb = u32();

  void gradient(int kind) {
    paint
      .._reset(kind)
      .._x0 = f32()
      .._y0 = f32();
    if (kind == 1) {
      paint
        .._x1 = f32()
        .._y1 = f32();
    } else {
      paint._radius = f32();
    }
    final n = u32();
    paint
      .._stopCount = n
      .._stopsAt = take(n * 8);
  }

  void readPaint() {
    final at = p;
    final kind = u8();
    switch (kind) {
      case 0:
        solid();
      case 1 || 2:
        gradient(kind);
      default:
        throw err('unknown paint $kind at offset $at');
    }
  }

  while (p < bytes.length) {
    final start = p;
    final opcode = u8();
    switch (opcode) {
      case 0x01:
        final id = u32();
        pathBody();
        sink.definePath(id, path);
      case 0x02:
        sink.save();
      case 0x03:
        sink.restore();
      case 0x04:
        final (a, b, c, d, tx, ty) = (f32(), f32(), f32(), f32(), f32(), f32());
        sink.transform(a, b, c, d, tx, ty);
      case 0x05:
        final pathId = u32();
        solid();
        sink.fill(pathId, rule(), paint);
      case 0x06:
        final id = u32();
        pathBody();
        sink.updatePath(id, path);
      case 0x07:
        sink.freePath(u32());
      case 0x08:
        final pathId = u32();
        final r = rule();
        final (a, b, c, d, tx, ty) = (f32(), f32(), f32(), f32(), f32(), f32());
        sink.clipPath(pathId, r, a, b, c, d, tx, ty);
      case 0x09 || 0x0a:
        final pathId = u32();
        final r = rule();
        gradient(opcode == 0x09 ? 1 : 2);
        sink.fill(pathId, r, paint);
      case 0x0b:
        final pathId = u32();
        final thickness = f32();
        final cap = enumU8('cap', 3);
        final join = enumU8('join', 3);
        final miterLimit = f32();
        readPaint();
        sink.stroke(pathId, thickness, cap, join, miterLimit, paint);
      case 0x0c:
        final opacity = f32();
        final blend = enumU8('blend', 12);
        sink.layerBegin(opacity, blend, _drawThenLayerEnd(bytes, view, p));
      case 0x0d:
        sink.layerEnd();
      case 0x0e:
        final id = u32();
        final mime = enumU8('mime', 2);
        final len = u32();
        sink.defineImage(id, mime, Uint8List.sublistView(bytes, take(len), p));
      case 0x0f:
        final id = u32();
        final (x, y, w, h, o) = (f32(), f32(), f32(), f32(), f32());
        sink.image(id, x, y, w, h, o);
      case 0x10:
        sink.maskBegin(enumU8('mask', 4));
      case 0x11:
        sink.maskContent();
      case 0x12:
        sink.maskEnd();
      case 0x13:
        final opacity = f32();
        final blend = enumU8('blend', 12);
        final at = p;
        final effect = u8();
        if (effect != 1 && effect != 2) throw err('unknown effect $effect at offset $at');
        sink.effectBegin(opacity, blend, effect, f32(), u32());
      case 0x14:
        final imageId = u32();
        final nvAt = p;
        final nv = u16();
        if (nv > 4096) throw err('unknown mesh_vertex_count 0 at offset $nvAt');
        final vAt = take(nv * 16);
        final xyuv = Float32List(nv * 4);
        for (var i = 0; i < xyuv.length; i++) {
          xyuv[i] = view.getFloat32(vAt + i * 4, Endian.little);
        }
        final niAt = p;
        final ni = u32();
        if (ni % 3 != 0 || ni > 8192 * 3) {
          throw err('unknown mesh_index_count ${ni & 0xff} at offset $niAt');
        }
        final iAt = take(ni * 2);
        final indices = Uint16List(ni);
        for (var k = 0; k < ni; k++) {
          final idx = view.getUint16(iAt + k * 2, Endian.little);
          if (idx >= nv) throw err('unknown mesh_index ${idx & 0xff} at offset ${iAt + k * 2}');
          indices[k] = idx;
        }
        readPaint();
        sink.vertices(imageId, xyuv, indices, paint);
      case 0x15:
        final opacity = f32();
        final blend = enumU8('blend', 12);
        final countAt = p;
        final count = u8();
        if (count == 0 || count > 8) throw err('unknown effect_count $count at offset $countAt');
        final effects = <EffectStackEntry>[];
        for (var i = 0; i < count; i++) {
          final kindAt = p;
          final kind = u8();
          if (kind < 1 || kind > 5) throw err('unknown effect_kind $kind at offset $kindAt');
          effects.add(
            EffectStackEntry(
              kind: kind,
              sigma: f32(),
              offsetX: f32(),
              offsetY: f32(),
              spread: f32(),
              color: u32(),
            ),
          );
        }
        sink.effectStackBegin(opacity, blend, effects);
      default:
        throw err('unknown opcode 0x${opcode.toRadixString(16).padLeft(2, '0')} at offset $start');
    }
  }
}

/// Whether the command at [at] is a FILL_SOLID, FILL_LINEAR, FILL_RADIAL, STROKE or IMAGE that
/// is directly followed by LAYER_END. Only sizes the command; the walker validates it.
bool _drawThenLayerEnd(Uint8List bytes, ByteData view, int at) {
  // End of a stop list whose u32 count is at [count]; -1 when truncated.
  int stops(int count) =>
      count + 4 <= bytes.length ? count + 4 + view.getUint32(count, Endian.little) * 8 : -1;
  if (at >= bytes.length) return false;
  final end = switch (bytes[at]) {
    0x05 => at + 10, // op, id, argb, rule
    0x09 => stops(at + 22), // op, id, rule, x0 y0 x1 y1
    0x0a => stops(at + 18), // op, id, rule, cx cy radius
    0x0b when at + 15 < bytes.length => switch (bytes[at + 15]) {
      // op, id, thickness, cap, join, miterLimit, then paint kind
      0 => at + 20,
      1 => stops(at + 32),
      2 => stops(at + 28),
      _ => -1,
    },
    0x0f => at + 25, // op, id, x y w h opacity
    _ => -1,
  };
  return end >= 0 && end < bytes.length && bytes[end] == 0x0d;
}
