import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_gallery/gallery_page.dart';
import 'package:flutter_gallery/gato_login_page.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

const _asset = 'assets/animations/gato_input_password.vbie';
final _noNative = Platform.environment['VBIE_FFI_LIB'] == null;

// The file's `state` values.
const _idle = 0, _thinking = 1, _password = 2, _correct = 3, _wrong = 4;

void main() {
  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 40; i++) {
      await tester.pump(const Duration(milliseconds: 16));
    }
  }

  double? gato(WidgetTester tester) =>
      tester.widget<VbieView>(find.byType(VbieView)).controller!.getNumber('state');

  final user = find.widgetWithText(TextField, 'Tên đăng nhập');
  final password = find.widgetWithText(TextField, 'Mật khẩu');
  final login = find.byType(FilledButton);

  Future<void> open(WidgetTester tester, {Future<bool> Function(String)? validate}) async {
    await tester.pumpWidget(
      MaterialApp(
        home: validate == null
            ? const GatoLoginPage(asset: _asset)
            : GatoLoginPage(asset: _asset, validate: validate),
      ),
    );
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
    expect(gato(tester), _idle);
    await tester.tap(password);
    await settle(tester);
    expect(gato(tester), _password);
    await tester.tap(user);
    await settle(tester);
    expect(gato(tester), _idle);
  }, skip: _noNative);

  testWidgets('gato thinks while the API validates, and the form is locked', (tester) async {
    final answer = Completer<bool>();
    final calls = <String>[];
    await open(
      tester,
      validate: (p) {
        calls.add(p);
        return answer.future;
      },
    );
    await tester.enterText(password, 'secret');
    await tester.tap(login);
    await settle(tester);
    expect(gato(tester), _thinking);
    expect(tester.widget<FilledButton>(login).onPressed, isNull);
    expect(tester.widget<TextField>(password).enabled, isFalse);
    await tester.tap(login);
    await settle(tester);
    expect(calls, ['secret']);

    answer.complete(true);
    await settle(tester);
    expect(gato(tester), _correct);
    expect(find.text('Đăng nhập thành công'), findsOneWidget);
  }, skip: _noNative);

  testWidgets('a wrong password shakes the head until the field gets focus again', (tester) async {
    await open(tester, validate: (_) async => false);
    await tester.enterText(password, 'nope');
    await tester.tap(login);
    await settle(tester);
    expect(gato(tester), _wrong);
    expect(find.text('Sai mật khẩu, thử lại nhé'), findsOneWidget);
    await tester.tap(password);
    await settle(tester);
    expect(gato(tester), _password);
    expect(find.text('Sai mật khẩu, thử lại nhé'), findsNothing);
  }, skip: _noNative);

  testWidgets('a failed API call puts gato back to rest with an error', (tester) async {
    await open(tester, validate: (_) async => throw const SocketException('offline'));
    await tester.enterText(password, 'secret');
    await tester.tap(login);
    await settle(tester);
    expect(gato(tester), _idle);
    expect(find.text('Không kết nối được, thử lại nhé'), findsOneWidget);
    expect(tester.widget<FilledButton>(login).onPressed, isNotNull);
  }, skip: _noNative);

  testWidgets('leaving the page during the API call is safe', (tester) async {
    final answer = Completer<bool>();
    await open(tester, validate: (_) => answer.future);
    await tester.tap(login);
    await settle(tester);
    await tester.pumpWidget(const SizedBox());
    answer.complete(true);
    await settle(tester);
    expect(tester.takeException(), isNull);
  }, skip: _noNative);

  testWidgets('the demo API accepts the demo password, also from the keyboard', (tester) async {
    await open(tester);
    await tester.enterText(password, GatoLoginPage.demoPassword);
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await settle(tester);
    expect(gato(tester), _thinking);
    await tester.pump(const Duration(seconds: 3));
    await settle(tester);
    expect(gato(tester), _correct);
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
