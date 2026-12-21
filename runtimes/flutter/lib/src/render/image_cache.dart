import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';

import 'image_mip.dart';

Future<ui.Image> _decodeFirstFrame(Uint8List bytes) async {
  final codec = await ui.instantiateImageCodec(bytes);
  try {
    return (await codec.getNextFrame()).image;
  } finally {
    codec.dispose();
  }
}

final class _Held {
  _Held(this.bytes);
  final Uint8List bytes;

  /// Null while decoding or after a failure: IMAGE is skipped.
  ui.Image? image;
  final mips = <ui.Image>[];
  double minWidth = double.infinity;
  double minHeight = double.infinity;
  bool buildingMips = false;
  bool mipFailed = false;

  int level(double width, double height) {
    final base = image;
    if (base == null || base.width > 4096 || base.height > 4096) return 0;
    final scale = math.min(width / base.width, height / base.height);
    if (!scale.isFinite || scale <= 0 || scale > .5) return 0;
    final limit = math.max(base.width, base.height).bitLength - 1;
    return math.min(limit, (-math.log(scale) / math.ln2).floor());
  }

  void dispose() {
    image?.dispose();
    for (final mip in mips) {
      mip.dispose();
    }
    mips.clear();
  }
}

/// Decoded `DEFINE_IMAGE` images keyed by id (ADR-0004 image rules, Call 6).
class VbieImageCache {
  VbieImageCache({this.onDecoded, Future<ui.Image> Function(Uint8List bytes)? decode})
    : _decode = decode ?? _decodeFirstFrame;

  /// Called after an image finished decoding, to request a repaint.
  final void Function()? onDecoded;
  final Future<ui.Image> Function(Uint8List bytes) _decode;
  final _held = <int, _Held>{};
  final _pending = <Future<void>>{};

  /// Copies [bytes]; identical bytes are a no-op, other bytes replace (and dispose) the image.
  /// [mime] is not needed: the codec sniffs the format.
  void define(int id, int mime, Uint8List bytes) {
    final held = _held[id];
    if (held != null && listEquals(held.bytes, bytes)) return;
    held?.dispose();
    final entry = _held[id] = _Held(Uint8List.fromList(bytes));
    late final Future<void> done;
    // Future.sync turns a synchronous throw of the decoder into a failed decode.
    done = Future.sync(() => _decode(entry.bytes))
        .then<void>(
          (image) {
            if (_held[id] != entry) return image.dispose(); // replaced or disposed meanwhile
            entry.image = image;
            _ensureMips(id, entry);
            _notify();
          },
          onError: (Object _) {}, // a decode failure leaves the id undrawable
        )
        .whenComplete(() => _pending.remove(done));
    _pending.add(done);
  }

  ui.Image? sample(int id, double width, double height) {
    final entry = _held[id];
    if (entry == null) return null;
    if (width > 0 && height > 0) {
      entry.minWidth = math.min(width, entry.minWidth);
      entry.minHeight = math.min(height, entry.minHeight);
      _ensureMips(id, entry);
    }
    final level = math.min(entry.level(width, height), entry.mips.length);
    return level == 0 ? entry.image : entry.mips[level - 1];
  }

  void _notify() {
    try {
      onDecoded?.call();
    } catch (e, s) {
      FlutterError.reportError(
        FlutterErrorDetails(exception: e, stack: s, library: 'vbie_flutter'),
      );
    }
  }

  void _ensureMips(int id, _Held entry) {
    if (entry.buildingMips ||
        entry.mipFailed ||
        entry.level(entry.minWidth, entry.minHeight) <= entry.mips.length) {
      return;
    }
    entry.buildingMips = true;
    late final Future<void> done;
    done = _buildMips(id, entry).whenComplete(() {
      entry.buildingMips = false;
      _pending.remove(done);
      if (_held[id] == entry) _notify();
    });
    _pending.add(done);
  }

  Future<void> _buildMips(int id, _Held entry) async {
    try {
      while (_held[id] == entry &&
          entry.level(entry.minWidth, entry.minHeight) > entry.mips.length) {
        final source = (entry.mips.lastOrNull ?? entry.image)!.clone();
        final ui.Image? next;
        try {
          next = await halfImage(source);
        } finally {
          source.dispose();
        }
        if (_held[id] != entry) {
          next?.dispose();
          return;
        }
        if (next == null) {
          entry.mipFailed = true;
          return;
        }
        entry.mips.add(next);
      }
    } catch (_) {
      entry.mipFailed = true;
    }
  }

  /// Null until decoded, after a failure, or for an unknown id.
  ui.Image? operator [](int id) => _held[id]?.image;

  /// Completes when no decode is pending.
  Future<void> get ready async {
    while (_pending.isNotEmpty) {
      await Future.wait(_pending.toList());
    }
  }

  /// Disposes every image; pending decodes are disposed when they finish.
  void dispose() {
    for (final held in _held.values) {
      held.dispose();
    }
    _held.clear();
  }
}
