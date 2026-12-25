import 'package:flutter/material.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

import 'fixtures.dart';

/// Gato's poses; [index] is the value of the file's `state` input.
enum _Pose { idle, thinking, password, correct, wrong }

/// A login form that drives the `LoginCharacter` state machine: gato covers its eyes while the
/// password is typed, thinks while [validate] runs, then cheers or shakes its head.
class GatoLoginPage extends StatefulWidget {
  const GatoLoginPage({super.key, required this.asset, this.validate = _demoValidate});

  static const demoPassword = '123456';

  final String asset;

  /// The API call that checks the password; throws an [Exception] when it cannot tell.
  final Future<bool> Function(String password) validate;

  static Future<bool> _demoValidate(String password) =>
      Future.delayed(const Duration(seconds: 3), () => password == demoPassword);

  @override
  State<GatoLoginPage> createState() => _GatoLoginPageState();
}

class _GatoLoginPageState extends State<GatoLoginPage> {
  final _gato = VbieController();
  final _password = TextEditingController();
  late final _passwordFocus = FocusNode()..addListener(_onFocus);
  var _pose = _Pose.idle;
  String? _error;

  @override
  void dispose() {
    _gato.dispose();
    _password.dispose();
    _passwordFocus.dispose();
    super.dispose();
  }

  void _show(_Pose pose, {String? error}) {
    setState(() {
      _pose = pose;
      _error = error;
    });
    _gato.setNumber('state', pose.index.toDouble());
  }

  void _onFocus() {
    if (_passwordFocus.hasFocus) {
      _show(_Pose.password);
    } else if (_pose == _Pose.password) {
      _show(_Pose.idle);
    }
  }

  Future<void> _login() async {
    _show(_Pose.thinking);
    // A fast answer may unlock the form before it rebuilds, so do not wait for that to unfocus.
    _passwordFocus.unfocus();
    try {
      final ok = await widget.validate(_password.text);
      if (!mounted) return;
      ok ? _show(_Pose.correct) : _show(_Pose.wrong, error: 'Sai mật khẩu, thử lại nhé');
    } on Exception {
      if (mounted) _show(_Pose.idle, error: 'Không kết nối được, thử lại nhé');
    }
  }

  @override
  Widget build(BuildContext context) {
    final thinking = _pose == _Pose.thinking;
    return Scaffold(
      appBar: AppBar(title: const Text('Đăng nhập cùng Gato')),
      body: SafeArea(
        child: Column(
          children: [
            Expanded(child: Center(child: _character())),
            Padding(
              padding: const EdgeInsets.all(24),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: 12,
                children: [
                  TextField(
                    enabled: !thinking,
                    textInputAction: TextInputAction.next,
                    decoration: const InputDecoration(
                      labelText: 'Tên đăng nhập',
                      border: OutlineInputBorder(),
                    ),
                  ),
                  TextField(
                    controller: _password,
                    focusNode: _passwordFocus,
                    enabled: !thinking,
                    obscureText: true,
                    onSubmitted: (_) => _login(),
                    decoration: InputDecoration(
                      labelText: 'Mật khẩu',
                      border: const OutlineInputBorder(),
                      helperText: _pose == _Pose.correct
                          ? 'Đăng nhập thành công'
                          : 'Mật khẩu demo: ${GatoLoginPage.demoPassword}',
                      errorText: _error,
                    ),
                  ),
                  FilledButton(
                    onPressed: thinking ? null : _login,
                    child: Text(thinking ? 'Đang kiểm tra…' : 'Đăng nhập'),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }

  /// The 1080 x 1080 artboard without its bottom 180, where the file has its own preview buttons.
  // ponytail: crops by a fixed size; drop this once the file is exported without the buttons.
  Widget _character() => AspectRatio(
    aspectRatio: 1080 / 900,
    child: ClipRect(
      child: OverflowBox(
        alignment: Alignment.topCenter,
        maxHeight: double.infinity,
        child: AspectRatio(
          aspectRatio: 1,
          child: VbieView(
            source: VbieSource.asset(widget.asset),
            stateMachine: stateMachineFor(widget.asset),
            controller: _gato,
          ),
        ),
      ),
    ),
  );
}
