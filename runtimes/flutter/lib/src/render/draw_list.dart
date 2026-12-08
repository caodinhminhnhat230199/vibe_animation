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
/// 2 radial (x0, y0 = center, radius).
final class PaintView {
  late ByteData _view;
  int _stopsAt = 0;
  int kind = 0;
  int argb = 0;
  double x0 = 0;
  double y0 = 0;
  double x1 = 0;
  double y1 = 0;
  double radius = 0;
  int stopCount = 0;
  double stopPosition(int i) => _view.getFloat32(_stopsAt + i * 8, Endian.little);
  int stopArgb(int i) => _view.getUint32(_stopsAt + i * 8 + 4, Endian.little);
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
  void layerBegin(double opacity, int blend);
  void layerEnd();

  /// [bytes] is a view into the input: copy to keep.
  void defineImage(int id, int mime, Uint8List bytes);
  void image(int id, double x, double y, double width, double height, double opacity);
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

  void stops() {
    final n = u32();
    paint
      ..stopCount = n
      .._stopsAt = take(n * 8);
  }

  void gradient(int kind) {
    paint.kind = kind;
    paint.x0 = f32();
    paint.y0 = f32();
    if (kind == 1) {
      paint.x1 = f32();
      paint.y1 = f32();
    } else {
      paint.radius = f32();
    }
    stops();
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
        paint
          ..kind = 0
          ..argb = u32();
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
        final at = p;
        final kind = u8();
        switch (kind) {
          case 0:
            paint
              ..kind = 0
              ..argb = u32();
          case 1 || 2:
            gradient(kind);
          default:
            throw err('unknown paint $kind at offset $at');
        }
        sink.stroke(pathId, thickness, cap, join, miterLimit, paint);
      case 0x0c:
        final opacity = f32();
        sink.layerBegin(opacity, enumU8('blend', 12));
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
      default:
        throw err('unknown opcode 0x${opcode.toRadixString(16).padLeft(2, '0')} at offset $start');
    }
  }
}
