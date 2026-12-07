import 'package:flutter/foundation.dart';

/// Plays or pauses a `VbieView`. Starts playing.
class VbieController extends ChangeNotifier {
  bool _playing = true;

  bool get isPlaying => _playing;

  void play() => _set(true);

  void pause() => _set(false);

  void _set(bool playing) {
    if (_playing == playing) return;
    _playing = playing;
    notifyListeners();
  }
}
