import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';

// Hand-written bindings for core/crates/vbie-ffi/include/vbie.h (no ffigen in P0).

final class VbieFile extends Opaque {}

final class VbieInstance extends Opaque {}

final class VbieBuffer extends Struct {
  external Pointer<Uint8> ptr;
  @Size()
  external int len;
}

/// Host tests point `VBIE_FFI_LIB` at the built library; Android loads the bundled .so;
/// iOS links the static library into the app, so its symbols are in the process.
DynamicLibrary _open() {
  final path = Platform.environment['VBIE_FFI_LIB'];
  if (path != null) return DynamicLibrary.open(path);
  if (Platform.isAndroid) return DynamicLibrary.open('libvbie_ffi.so');
  if (Platform.isIOS) return DynamicLibrary.process();
  throw UnsupportedError('vbie_flutter: set VBIE_FFI_LIB on ${Platform.operatingSystem}');
}

final _lib = _open();

final vbieFileLoad = _lib
    .lookupFunction<
      Pointer<VbieFile> Function(Pointer<Uint8>, Size, Pointer<Int32>),
      Pointer<VbieFile> Function(Pointer<Uint8>, int, Pointer<Int32>)
    >('vbie_file_load');

final vbieFileFree = _lib
    .lookupFunction<Void Function(Pointer<VbieFile>), void Function(Pointer<VbieFile>)>(
      'vbie_file_free',
    );

final vbieInstanceNew = _lib
    .lookupFunction<
      Pointer<VbieInstance> Function(
        Pointer<VbieFile>,
        Pointer<Utf8>,
        Pointer<Utf8>,
        Pointer<Int32>,
      ),
      Pointer<VbieInstance> Function(
        Pointer<VbieFile>,
        Pointer<Utf8>,
        Pointer<Utf8>,
        Pointer<Int32>,
      )
    >('vbie_instance_new');

/// Raw pointer to `vbie_instance_free`, for [NativeFinalizer] and direct calls.
final vbieInstanceFreePtr = _lib.lookup<NativeFunction<Void Function(Pointer<VbieInstance>)>>(
  'vbie_instance_free',
);

final vbieInstanceFree = vbieInstanceFreePtr.asFunction<void Function(Pointer<VbieInstance>)>();

final vbieAdvance = _lib
    .lookupFunction<
      Bool Function(Pointer<VbieInstance>, Float),
      bool Function(Pointer<VbieInstance>, double)
    >('vbie_advance', isLeaf: true);

final vbieDrawList = _lib
    .lookupFunction<
      VbieBuffer Function(Pointer<VbieInstance>, Float, Float, Uint32),
      VbieBuffer Function(Pointer<VbieInstance>, double, double, int)
    >('vbie_draw_list', isLeaf: true);

final vbieInvalidatePaths = _lib
    .lookupFunction<Void Function(Pointer<VbieInstance>), void Function(Pointer<VbieInstance>)>(
      'vbie_invalidate_paths',
      isLeaf: true,
    );

final vbieErrorMessage = _lib
    .lookupFunction<Pointer<Utf8> Function(Int32), Pointer<Utf8> Function(int)>(
      'vbie_error_message',
      isLeaf: true,
    );
