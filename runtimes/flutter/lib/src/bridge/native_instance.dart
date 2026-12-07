import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'bindings.dart';

/// How the artboard fits the view. [index] matches `Fit` in the Rust core.
enum VbieFit { contain, cover, fill }

/// Error from the native core; [code] is a `VBIE_ERR_*` value from `vbie.h`.
class VbieException implements Exception {
  VbieException(this.code, this.message);
  VbieException.fromCode(int code) : this(code, vbieErrorMessage(code).toDartString());

  final int code;
  final String message;

  @override
  String toString() => 'VbieException($code): $message';
}

/// Owns one native `VbieInstance`. Call [dispose]; a finalizer frees it otherwise.
class NativeInstance implements Finalizable {
  NativeInstance._(this._ptr) {
    _finalizer.attach(this, _ptr.cast(), detach: this);
  }

  static final _finalizer = NativeFinalizer(vbieInstanceFreePtr.cast());

  Pointer<VbieInstance> _ptr;

  static NativeInstance load(Uint8List bytes, {String? artboard, String? stateMachine}) =>
      using((arena) {
        final err = arena<Int32>();
        final data = arena<Uint8>(bytes.length);
        data.asTypedList(bytes.length).setAll(0, bytes);
        final file = vbieFileLoad(data, bytes.length, err);
        if (file == nullptr) throw VbieException.fromCode(err.value);
        // Instances keep the file alive, so the handle is freed right away.
        final inst = vbieInstanceNew(
          file,
          artboard?.toNativeUtf8(allocator: arena) ?? nullptr,
          stateMachine?.toNativeUtf8(allocator: arena) ?? nullptr,
          err,
        );
        vbieFileFree(file);
        if (inst == nullptr) throw VbieException.fromCode(err.value);
        return NativeInstance._(inst);
      });

  /// Advances by [dt] seconds; false when the frame did not change (dt <= 0, one-shot ended).
  bool advance(double dt) => vbieAdvance(_ptr, dt);

  /// The current frame's draw list, copied out of the native buffer.
  Uint8List drawList(double width, double height, VbieFit fit) {
    final buf = vbieDrawList(_ptr, width, height, fit.index);
    // An empty or failed frame may carry a null or dangling pointer.
    if (buf.len == 0) return Uint8List(0);
    // The native buffer dies on the next draw_list/free call, so copy it now.
    return Uint8List.fromList(buf.ptr.asTypedList(buf.len));
  }

  /// Makes the next [drawList] re-send every `DEFINE_PATH` (the path cache was lost).
  void invalidatePaths() => vbieInvalidatePaths(_ptr);

  /// Frees the native instance. Later calls are no-ops on a null handle.
  void dispose() {
    if (_ptr == nullptr) return;
    _finalizer.detach(this);
    vbieInstanceFree(_ptr);
    _ptr = nullptr;
  }
}
