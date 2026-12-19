import 'dart:convert';
import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'bindings.dart';

/// How the artboard fits the view. [index] matches `Fit` in the Rust core.
enum VbieFit { contain, cover, fill, layout }

/// Pointer event kind; [index] matches `PointerKind` in the Rust core.
enum VbiePointer { down, up, move, leave }

/// ViewModel property kind (format 1.8).
enum VbieVmKind { number, boolean, string, color, trigger, enumKind }

/// Metadata + current value of one bound ViewModel property.
class VbieVmProperty {
  const VbieVmProperty({
    required this.name,
    required this.kind,
    this.value,
    this.enumValues = const [],
  });

  final String name;
  final VbieVmKind kind;
  final Object? value;
  final List<String> enumValues;
}

/// An event a state machine fired: an Event object's name and payload.
class VbieEvent {
  const VbieEvent(this.name, this.payload);

  final String name;
  final String payload;

  @override
  bool operator ==(Object other) =>
      other is VbieEvent && other.name == name && other.payload == payload;

  @override
  int get hashCode => Object.hash(name, payload);

  @override
  String toString() => 'VbieEvent($name, $payload)';
}

/// A state machine input and its current value.
sealed class VbieInput {
  const VbieInput(this.name);

  final String name;

  Object? get _value => null;

  @override
  bool operator ==(Object other) =>
      other is VbieInput &&
      other.runtimeType == runtimeType &&
      other.name == name &&
      other._value == _value;

  @override
  int get hashCode => Object.hash(runtimeType, name, _value);

  @override
  String toString() => '$runtimeType($name, $_value)';
}

final class VbieBoolInput extends VbieInput {
  const VbieBoolInput(super.name, this.value);

  final bool value;

  @override
  Object? get _value => value;
}

final class VbieNumberInput extends VbieInput {
  const VbieNumberInput(super.name, this.value);

  final double value;

  @override
  Object? get _value => value;
}

final class VbieTriggerInput extends VbieInput {
  const VbieTriggerInput(super.name);
}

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

  /// The current frame's draw list: a view of the native buffer (no copy), valid until the
  /// next [drawList] or [dispose]. Copy what must outlive it.
  Uint8List drawList(double width, double height, VbieFit fit) {
    final buf = vbieDrawList(_ptr, width, height, fit.index);
    // An empty or failed frame may carry a null or dangling pointer.
    if (buf.len == 0) return Uint8List(0);
    return buf.ptr.asTypedList(buf.len);
  }

  /// Makes the next [drawList] re-send every `DEFINE_PATH` (the path cache was lost).
  void invalidatePaths() => vbieInvalidatePaths(_ptr);

  /// Sets bool input [name]; false for an unknown name or another kind of input.
  bool setBool(String name, bool value) => using((a) => vbieSetBool(_ptr, _str(name, a), value));

  /// Sets number input [name]; false for an unknown name, another kind or a non-finite value.
  bool setNumber(String name, double value) =>
      using((a) => vbieSetNumber(_ptr, _str(name, a), value));

  /// Fires trigger [name] for the next [advance]; false for an unknown name.
  bool fireTrigger(String name) => using((a) => vbieFireTrigger(_ptr, _str(name, a)));

  /// Bool input [name], or null for an unknown name or another kind of input.
  bool? getBool(String name) => using((a) {
    final out = a<Bool>();
    return vbieGetBool(_ptr, _str(name, a), out) ? out.value : null;
  });

  /// Number input [name], or null for an unknown name or another kind of input.
  double? getNumber(String name) => using((a) {
    final out = a<Float>();
    return vbieGetNumber(_ptr, _str(name, a), out) ? out.value : null;
  });

  /// The inputs in file order; empty without a state machine.
  List<VbieInput> inputs() => [
    for (final m in _json(vbieInputs(_ptr)))
      switch (m['type']) {
        'bool' => VbieBoolInput(m['name'] as String, m['value'] as bool),
        'number' => VbieNumberInput(m['name'] as String, (m['value'] as num).toDouble()),
        _ => VbieTriggerInput(m['name'] as String),
      },
  ];

  /// Queues a pointer event at view point ([x], [y]) of the last [drawList] for the next
  /// [advance]. False before any draw, without a state machine or for a full queue.
  bool pointer(VbiePointer kind, double x, double y) => vbiePointer(_ptr, kind.index, x, y);

  /// Delivers a keyboard event ([keyCode], [down]) to active `KeyboardListener`s.
  bool key(String keyCode, bool down) => using((a) => vbieKey(_ptr, _str(keyCode, a), down));

  /// Drains the events queued since the last call.
  List<VbieEvent> events() => [
    for (final m in _json(vbieEvents(_ptr))) VbieEvent(m['name'] as String, m['payload'] as String),
  ];

  /// Back to the state after [load]: inputs to defaults, queues cleared.
  void reset() => vbieReset(_ptr);

  /// Updates every text run named [name] to [value]; false if unknown or empty [name].
  bool setText(String name, String value) =>
      using((a) => vbieSetText(_ptr, _str(name, a), _str(value, a)));

  /// Current text string of run [name], or null if unknown or empty [name].
  String? getText(String name) => using((a) {
    final out = a<VbieBuffer>();
    if (!vbieGetText(_ptr, _str(name, a), out)) return null;
    final buf = out.ref;
    if (buf.len == 0) return '';
    return utf8.decode(buf.ptr.asTypedList(buf.len));
  });

  /// Lists ViewModel properties and current values across root and child components.
  List<VbieVmProperty> vmProperties() => [
    for (final m in _json(vbieVmProperties(_ptr)))
      VbieVmProperty(
        name: m['name'] as String,
        kind: switch (m['kind']) {
          'boolean' => VbieVmKind.boolean,
          'string' => VbieVmKind.string,
          'color' => VbieVmKind.color,
          'trigger' => VbieVmKind.trigger,
          'enumKind' => VbieVmKind.enumKind,
          _ => VbieVmKind.number,
        },
        value: m['value'],
        enumValues: switch (m['enumValues']) {
          final List<Object?> xs => xs.cast<String>(),
          _ => const [],
        },
      ),
  ];

  bool vmSetNumber(String name, double value) =>
      using((a) => vbieVmSetNumber(_ptr, _str(name, a), value));

  double? vmGetNumber(String name) => using((a) {
    final out = a<Float>();
    return vbieVmGetNumber(_ptr, _str(name, a), out) ? out.value : null;
  });

  bool vmSetBool(String name, bool value) =>
      using((a) => vbieVmSetBool(_ptr, _str(name, a), value));

  bool? vmGetBool(String name) => using((a) {
    final out = a<Bool>();
    return vbieVmGetBool(_ptr, _str(name, a), out) ? out.value : null;
  });

  bool vmSetString(String name, String value) =>
      using((a) => vbieVmSetString(_ptr, _str(name, a), _str(value, a)));

  String? vmGetString(String name) => using((a) {
    final out = a<VbieBuffer>();
    if (!vbieVmGetString(_ptr, _str(name, a), out)) return null;
    final buf = out.ref;
    if (buf.len == 0) return '';
    return utf8.decode(buf.ptr.asTypedList(buf.len));
  });

  bool vmSetColor(String name, int argb) =>
      using((a) => vbieVmSetColor(_ptr, _str(name, a), argb));

  int? vmGetColor(String name) => using((a) {
    final out = a<Uint32>();
    return vbieVmGetColor(_ptr, _str(name, a), out) ? out.value : null;
  });

  bool vmFireTrigger(String name) => using((a) => vbieVmFireTrigger(_ptr, _str(name, a)));

  static Pointer<Utf8> _str(String s, Arena a) => s.toNativeUtf8(allocator: a);

  /// Decodes a JSON buffer at once (it is valid only until the next inputs/events call).
  static List<Map<String, Object?>> _json(VbieBuffer buf) {
    if (buf.len <= 2) return const []; // empty (null handle) or "[]"
    final list = jsonDecode(utf8.decode(buf.ptr.asTypedList(buf.len))) as List<Object?>;
    return list.cast<Map<String, Object?>>();
  }

  /// Frees the native instance. Later calls are no-ops on a null handle.
  void dispose() {
    if (_ptr == nullptr) return;
    _finalizer.detach(this);
    vbieInstanceFree(_ptr);
    _ptr = nullptr;
  }
}
