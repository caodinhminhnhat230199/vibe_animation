part of 'vbie_view.dart';

/// Plays or pauses a `VbieView` and drives its state machine. Starts playing.
///
/// Before the view has loaded (and while it reloads a changed source), [setBool],
/// [setNumber], [fireTrigger] and [reset] are queued and applied in order once the file has
/// loaded; getters return null and [inputs] is empty until then. Queued sets keep only the last
/// value per name (at the place of the first); a queued [reset] drops what was queued before it.
///
/// A controller shared by two live views drives only the most recently loaded one.
class VbieController extends ChangeNotifier {
  bool _playing = true;
  NativeInstance? _instance;
  VoidCallback? _onReset;
  VoidCallback? _onRepaint;
  Future<ui.Image> Function(int width, int height)? _snapshot;
  // Insertion-ordered; re-setting a key keeps its place. Triggers and reset get unique keys.
  final _pending = <Object, void Function(NativeInstance)>{};
  final _warned = <String>{};

  bool get isPlaying => _playing;

  /// Fastest playback rate [speed] accepts.
  static const double maxSpeed = 8;
  double _speed = 1;

  /// Playback rate 0..=[maxSpeed] (0 holds the pose, 0.5 is half speed); default 1.
  /// Other values are ignored with a one-time debug warning.
  double get speed => _speed;

  set speed(double value) {
    if (!value.isFinite || value < 0 || value > maxSpeed) {
      _warn('\u0000speed', 'vbie: speed must be within 0..$maxSpeed; ignored $value');
      return;
    }
    _speed = value;
  }

  void play() => _set(true);

  void pause() => _set(false);

  /// Back to the initial state (inputs to defaults, layers to Entry); repaints at once.
  void reset() {
    if (_instance == null) _pending.clear(); // reset undoes everything queued before it
    _run((i) {
      i.reset();
      _onReset?.call();
    });
  }

  /// Longest side [toImage] accepts, in pixels.
  static const int maxSnapshotSide = 8192;

  /// The current pose as an image of [width] × [height] pixels, once its images have decoded.
  /// The view may be laid out off screen, e.g. in an `Offstage` for a share card.
  /// Throws a [StateError] before the view has loaded and a [RangeError] for a bad size.
  /// The caller disposes the image.
  Future<ui.Image> toImage(int width, int height) async {
    RangeError.checkValueInInterval(width, 1, maxSnapshotSide, 'width');
    RangeError.checkValueInInterval(height, 1, maxSnapshotSide, 'height');
    final snapshot = _snapshot;
    if (snapshot == null) throw StateError('vbie: no loaded VbieView uses this controller');
    return snapshot(width, height);
  }

  void setBool(String name, bool value) =>
      _run((i) => _known(name, i.setBool(name, value)), (bool, name));

  /// A non-finite [value] is ignored (never queued), with its own debug warning.
  void setNumber(String name, double value) {
    if (!value.isFinite) {
      return _warn(
        '\u0000nonfinite $name',
        'vbie: setNumber("$name") ignores a non-finite value ($value)',
      );
    }
    _run((i) => _known(name, i.setNumber(name, value)), (double, name));
  }

  void fireTrigger(String name) => _run((i) => _known(name, i.fireTrigger(name)));

  /// Delivers a keyboard event ([keyCode], [down]) to the state machine.
  void key(String keyCode, bool down) => _run((i) => i.key(keyCode, down));

  bool? getBool(String name) => _instance?.getBool(name);

  double? getNumber(String name) => _instance?.getNumber(name);

  List<VbieInput> get inputs => _instance?.inputs() ?? const [];

  /// Updates every text run named [name] to [value]; queues pre-load and repaints a paused view.
  void setText(String name, String value) => _run((i) {
    if (i.setText(name, value)) {
      _onRepaint?.call();
    } else {
      _warn('\u0000text $name', 'vbie: unknown text run "$name"');
    }
  }, (String, name));

  /// Current text of run [name], or null before load or when no matching run exists.
  String? getText(String name) => _instance?.getText(name);

  /// Handle to ViewModel properties bound on this instance or child components.
  VbieViewModel get viewModel => VbieViewModel._(this);

  /// Connects this controller to a generated Dart wrapper's `fromBindings`.
  VbieControllerCodegenBindings get codegenBindings {
    final model = viewModel;
    return (
      setBool: setBool,
      getBool: getBool,
      setNumber: setNumber,
      getNumber: getNumber,
      fireTrigger: fireTrigger,
      setText: setText,
      getText: getText,
      viewModel: (
        setNumber: model.setNumber,
        getNumber: model.getNumber,
        setBool: model.setBool,
        getBool: model.getBool,
        setString: model.setString,
        getString: model.getString,
        setColor: model.setColor,
        getColor: model.getColor,
        fireTrigger: model.fireTrigger,
      ),
    );
  }

  void _set(bool playing) {
    if (_playing == playing) return;
    _playing = playing;
    notifyListeners();
  }

  void _run(void Function(NativeInstance) call, [Object? key]) {
    final inst = _instance;
    inst == null ? _pending[key ?? Object()] = call : call(inst);
  }

  void _known(String name, bool ok) {
    if (!ok) _warn(name, 'vbie: unknown input "$name"');
  }

  /// `debugPrint`s [message] once per [key], in debug mode only.
  void _warn(String key, String message) {
    if (kDebugMode && _warned.add(key)) debugPrint(message);
  }

  /// [onReset] runs after a [reset] reaches [inst] (the view repaints and drops pointer state).
  void _attach(
    NativeInstance inst,
    VoidCallback onReset,
    VoidCallback onRepaint,
    Future<ui.Image> Function(int width, int height) snapshot,
  ) {
    _instance = inst;
    _snapshot = snapshot;
    _onReset = onReset;
    _onRepaint = onRepaint;
    final calls = List.of(_pending.values);
    _pending.clear();
    for (final call in calls) {
      call(inst);
    }
  }

  void _detach(NativeInstance? inst) {
    if (inst == null || !identical(inst, _instance)) return;
    _instance = null;
    _onReset = null;
    _onRepaint = null;
    _snapshot = null;
  }
}

/// ViewModel handle returned by [VbieController.viewModel].
class VbieViewModel {
  VbieViewModel._(this._c);

  final VbieController _c;

  List<VbieVmProperty> properties() => _c._instance?.vmProperties() ?? const [];

  void setNumber(String name, double value) {
    if (!value.isFinite) {
      return _c._warn(
        '\u0000vm_nonfinite $name',
        'vbie: viewModel.setNumber("$name") ignores a non-finite value ($value)',
      );
    }
    _c._run((i) {
      if (i.vmSetNumber(name, value)) {
        _c._onRepaint?.call();
      } else {
        _c._warn('\u0000vm_num $name', 'vbie: unknown ViewModel number property "$name"');
      }
    }, ('vmNum', name));
  }

  double? getNumber(String name) => _c._instance?.vmGetNumber(name);

  void setBool(String name, bool value) => _c._run((i) {
    if (i.vmSetBool(name, value)) {
      _c._onRepaint?.call();
    } else {
      _c._warn('\u0000vm_bool $name', 'vbie: unknown ViewModel bool property "$name"');
    }
  }, ('vmBool', name));

  bool? getBool(String name) => _c._instance?.vmGetBool(name);

  void setString(String name, String value) => _c._run((i) {
    if (i.vmSetString(name, value)) {
      _c._onRepaint?.call();
    } else {
      _c._warn('\u0000vm_str $name', 'vbie: unknown ViewModel string property "$name"');
    }
  }, ('vmStr', name));

  String? getString(String name) => _c._instance?.vmGetString(name);

  void setColor(String name, int argb) => _c._run((i) {
    if (i.vmSetColor(name, argb)) {
      _c._onRepaint?.call();
    } else {
      _c._warn('\u0000vm_col $name', 'vbie: unknown ViewModel color property "$name"');
    }
  }, ('vmCol', name));

  int? getColor(String name) => _c._instance?.vmGetColor(name);

  void fireTrigger(String name) => _c._run((i) {
    if (i.vmFireTrigger(name)) {
      _c._onRepaint?.call();
    } else {
      _c._warn('\u0000vm_trig $name', 'vbie: unknown ViewModel trigger property "$name"');
    }
  });
}
