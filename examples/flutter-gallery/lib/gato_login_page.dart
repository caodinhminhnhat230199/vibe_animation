import 'package:flutter/material.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

import 'fixtures.dart';

/// A login form that drives the `LoginCharacter` state machine: gato covers its eyes while the
/// password is typed, shakes its head at a wrong one and cheers at [demoPassword].
class GatoLoginPage extends StatefulWidget {
  const GatoLoginPage({super.key, required this.asset});

  static const demoPassword = '123456';

  final String asset;

  @override
  State<GatoLoginPage> createState() => _GatoLoginPageState();
}

class _GatoLoginPageState extends State<GatoLoginPage> {
  final _gato = VbieController();
  final _password = TextEditingController();
  late final _passwordFocus = FocusNode()..addListener(_onFocus);
  bool? _correct; // null until a login, and again once the password field gets focus

  @override
  void dispose() {
    _gato.dispose();
    _password.dispose();
    _passwordFocus.dispose();
    super.dispose();
  }

  void _onFocus() {
    if (_passwordFocus.hasFocus) setState(() => _correct = null);
    _pose();
  }

  void _login() {
    setState(() => _correct = _password.text == GatoLoginPage.demoPassword);
    _passwordFocus.unfocus();
    _pose();
    if (_correct == false) _gato.fireTrigger('headShake');
  }

  /// At most one input is true: with two, the state machine flips between their poses.
  void _pose() {
    _gato.setBool('isPassword', _correct == null && _passwordFocus.hasFocus);
    _gato.setBool('isWrong', _correct == false);
    _gato.setBool('isCorrect', _correct == true);
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    backgroundColor: const Color(0xFFF5F7FB), // the artboard's own background
    appBar: AppBar(
      title: const Text('Đăng nhập cùng Gato'),
      backgroundColor: Colors.transparent,
    ),
    body: SafeArea(
      child: Column(
        children: [
          Expanded(
            child: VbieView(
              source: VbieSource.asset(widget.asset),
              stateMachine: stateMachineFor(widget.asset),
              controller: _gato,
            ),
          ),
          Padding(
            padding: const EdgeInsets.all(24),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: 12,
              children: [
                const TextField(
                  textInputAction: TextInputAction.next,
                  decoration: InputDecoration(
                    labelText: 'Tên đăng nhập',
                    border: OutlineInputBorder(),
                  ),
                ),
                TextField(
                  controller: _password,
                  focusNode: _passwordFocus,
                  obscureText: true,
                  onSubmitted: (_) => _login(),
                  decoration: InputDecoration(
                    labelText: 'Mật khẩu',
                    border: const OutlineInputBorder(),
                    helperText: _correct == true
                        ? 'Đăng nhập thành công'
                        : 'Mật khẩu demo: ${GatoLoginPage.demoPassword}',
                    errorText: _correct == false ? 'Sai mật khẩu, thử lại nhé' : null,
                  ),
                ),
                FilledButton(onPressed: _login, child: const Text('Đăng nhập')),
              ],
            ),
          ),
        ],
      ),
    ),
  );
}
