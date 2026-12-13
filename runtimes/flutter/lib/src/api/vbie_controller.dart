part of 'vbie_view.dart';

/// Plays or pauses a `VbieView` and drives its state machine. Starts playing.
///
/// Before the view has loaded, [setBool], [setNumber], [fireTrigger] and [reset] are queued
/// and applied in order once it has; getters return null and [inputs] is empty until then.
class VbieController extends ChangeNotifier {
  bool _playing = true;
  NativeInstance? _instance;
  VoidCallback? _repaint;
  final _pending = <void Function(NativeInstance)>[];
  final _warned = <String>{};

  bool get isPlaying => _playing;

  void play() => _set(true);

  void pause() => _set(false);

  /// Back to the initial state (inputs to defaults, layers to Entry); repaints at once.
  void reset() => _run((i) {
    i.reset();
    _repaint?.call();
  });

  void setBool(String name, bool value) => _run((i) => _known(name, i.setBool(name, value)));

  void setNumber(String name, double value) => _run((i) => _known(name, i.setNumber(name, value)));

  void fireTrigger(String name) => _run((i) => _known(name, i.fireTrigger(name)));

  bool? getBool(String name) => _instance?.getBool(name);

  double? getNumber(String name) => _instance?.getNumber(name);

  List<VbieInput> get inputs => _instance?.inputs() ?? const [];

  void _set(bool playing) {
    if (_playing == playing) return;
    _playing = playing;
    notifyListeners();
  }

  void _run(void Function(NativeInstance) call) {
    final inst = _instance;
    inst == null ? _pending.add(call) : call(inst);
  }

  void _known(String name, bool ok) {
    if (ok || !kDebugMode || !_warned.add(name)) return;
    debugPrint('vbie: unknown input "$name"');
  }

  void _attach(NativeInstance inst, VoidCallback repaint) {
    _instance = inst;
    _repaint = repaint;
    final calls = List.of(_pending);
    _pending.clear();
    for (final call in calls) {
      call(inst);
    }
  }

  void _detach(NativeInstance? inst) {
    if (inst == null || !identical(inst, _instance)) return;
    _instance = null;
    _repaint = null;
  }
}
