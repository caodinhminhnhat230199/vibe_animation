import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_gallery/detail_page.dart';
import 'package:flutter_gallery/fixtures.dart';
import 'package:flutter_gallery/gallery_page.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

// Opening a file loads the native core; without the host library those tests are skipped.
final _noNative = Platform.environment['VBIE_FFI_LIB'] == null;

void main() {
  test('fixtureName drops the folder', () {
    expect(fixtureName('assets/animations/button.vbie'), 'button.vbie');
  });

  testWidgets('lists the files by name and plays none of them', (tester) async {
    await tester.pumpWidget(const MaterialApp(home: GalleryPage()));
    await tester.pumpAndSettle();
    expect(find.widgetWithText(ListTile, 'animation.vbie'), findsOneWidget);
    expect(find.textContaining('.json'), findsNothing);
    expect(find.byType(VbieView), findsNothing);
    await tester.scrollUntilVisible(find.text('year-recap.vbie'), 300);
  });

  testWidgets('tapping a file opens its detail page, back returns to the list', (tester) async {
    await tester.pumpWidget(const MaterialApp(home: GalleryPage()));
    await tester.pumpAndSettle();
    await tester.tap(find.text('button.vbie'));
    await _settle(tester);

    expect(tester.widget<DetailPage>(find.byType(DetailPage)).asset, 'assets/animations/button.vbie');
    expect(find.widgetWithText(AppBar, 'button.vbie'), findsOneWidget);
    final view = tester.widget<VbieView>(find.byType(VbieView));
    expect(view.source, const VbieSource.asset('assets/animations/button.vbie'));
    expect(view.stateMachine, 'Button');
    expect(view.controller!.getBool('hover'), isFalse); // loaded for real
    expect(find.text('Fire success'), findsOneWidget);

    await tester.pageBack();
    await _settle(tester);
    expect(find.byType(DetailPage), findsNothing);
    expect(find.text('button.vbie'), findsOneWidget);
  }, skip: _noNative);

  testWidgets('a file without a state machine plays its first animation', (tester) async {
    await tester.pumpWidget(const MaterialApp(home: DetailPage(asset: 'assets/animations/bounce.vbie')));
    await _settle(tester);
    expect(tester.widget<VbieView>(find.byType(VbieView)).stateMachine, isNull);
    expect(find.text('Fire success'), findsNothing);

    await tester.tap(find.text('10'));
    await _settle(tester);
    expect(find.byType(VbieView), findsNWidgets(2)); // the lazy grid builds its first row of two
    expect(tester.takeException(), isNull);
  }, skip: _noNative);
}

/// A playing view never settles, so pump past the page transition instead.
Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 40; i++) {
    await tester.pump(const Duration(milliseconds: 16));
  }
}
