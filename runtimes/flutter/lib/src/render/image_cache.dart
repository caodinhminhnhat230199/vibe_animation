import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';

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
    held?.image?.dispose();
    final entry = _held[id] = _Held(Uint8List.fromList(bytes));
    late final Future<void> done;
    // Future.sync turns a synchronous throw of the decoder into a failed decode.
    done = Future.sync(() => _decode(entry.bytes))
        .then<void>(
          (image) {
            if (_held[id] != entry) return image.dispose(); // replaced or disposed meanwhile
            entry.image = image;
            try {
              onDecoded?.call();
            } catch (e, s) {
              // Never fail `ready`.
              FlutterError.reportError(
                FlutterErrorDetails(exception: e, stack: s, library: 'vbie_flutter'),
              );
            }
          },
          onError: (Object _) {}, // a decode failure leaves the id undrawable
        )
        .whenComplete(() => _pending.remove(done));
    _pending.add(done);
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
      held.image?.dispose();
    }
    _held.clear();
  }
}
