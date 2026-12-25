import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_gallery/gallery_page.dart';
import 'package:flutter_gallery/gato_login_page.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

const _asset = 'assets/animations/gato_input_password.vbie';
final _noNative = Platform.environment['VBIE_FFI_LIB'] == null;

void main() {
  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 40; i++) {
      await tester.pump(const Duration(milliseconds: 16));
    }
  }

  // isPassword, isWrong, isCorrect: at most one may be true, or the state machine flips
  // between two states for ever.
  List<bool?> gato(WidgetTester tester) {
    final c = tester.widget<VbieView>(find.byType(VbieView)).controller!;
    return [c.getBool('isPassword'), c.getBool('isWrong'), c.getBool('isCorrect')];
  }

  final user = find.widgetWithText(TextField, 'Tên đăng nhập');
  final password = find.widgetWithText(TextField, 'Mật khẩu');
  final login = find.widgetWithText(FilledButton, 'Đăng nhập');

  Future<void> open(WidgetTester tester) async {
    await tester.pumpWidget(const MaterialApp(home: GatoLoginPage(asset: _asset)));
    await settle(tester);
  }

  testWidgets('the gallery opens the login demo for gato', (tester) async {
    await tester.pumpWidget(const MaterialApp(home: GalleryPage()));
    await tester.pumpAndSettle();
    await tester.tap(find.text('gato_input_password.vbie'));
    await settle(tester);
    expect(find.byType(GatoLoginPage), findsOneWidget);
    expect(tester.takeException(), isNull);
  }, skip: _noNative);

  testWidgets('gato covers its eyes only while the password field has focus', (tester) async {
    await open(tester);
    expect(gato(tester), [false, false, false]);
    await tester.tap(password);
    await settle(tester);
    expect(gato(tester), [true, false, false]);
    await tester.tap(user);
    await settle(tester);
    expect(gato(tester), [false, false, false]);
  }, skip: _noNative);

  testWidgets('a wrong password makes gato sad until the field gets focus again', (tester) async {
    await open(tester);
    await tester.enterText(password, 'nope');
    await tester.tap(login);
    await settle(tester);
    expect(gato(tester), [false, true, false]);
    expect(find.text('Sai mật khẩu, thử lại nhé'), findsOneWidget);
    await tester.tap(password);
    await settle(tester);
    expect(gato(tester), [true, false, false]);
    expect(find.text('Sai mật khẩu, thử lại nhé'), findsNothing);
  }, skip: _noNative);

  testWidgets('the right password makes gato happy, also from the keyboard', (tester) async {
    await open(tester);
    await tester.enterText(password, GatoLoginPage.demoPassword);
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await settle(tester);
    expect(gato(tester), [false, false, true]);
    expect(find.text('Đăng nhập thành công'), findsOneWidget);
  }, skip: _noNative);

  testWidgets('gato still fits above the keyboard on a small phone', (tester) async {
    tester.view
      ..devicePixelRatio = 1
      ..physicalSize = const Size(375, 667)
      ..viewInsets = const FakeViewPadding(bottom: 260);
    addTearDown(tester.view.reset);
    await open(tester);
    expect(tester.takeException(), isNull); // no overflow
    expect(tester.getSize(find.byType(VbieView)).height, greaterThan(80));
  }, skip: _noNative);
}
