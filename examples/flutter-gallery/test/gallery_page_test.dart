import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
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
    for (final asset in await fixtureAssets(rootBundle)) {
      await tester.scrollUntilVisible(find.widgetWithText(ListTile, fixtureName(asset)), 100);
    }
    expect(find.byType(VbieView), findsNothing);
  });

  testWidgets('tapping a file opens its detail page, back returns to the list', (tester) async {
    // gato has its own page, see gato_login_page_test.dart.
    final asset = (await fixtureAssets(rootBundle)).firstWhere((a) => !a.contains('gato'));
    await tester.pumpWidget(const MaterialApp(home: GalleryPage()));
    await tester.pumpAndSettle();
    await tester.tap(find.text(fixtureName(asset)));
    await _settle(tester);

    expect(find.widgetWithText(AppBar, fixtureName(asset)), findsOneWidget);
    expect(tester.widget<VbieView>(find.byType(VbieView)).source, VbieSource.asset(asset));
    expect(find.descendant(of: find.byType(DetailPage), matching: find.byType(Text)), findsOneWidget);

    await tester.pageBack();
    await _settle(tester);
    expect(find.byType(DetailPage), findsNothing);
    expect(find.text(fixtureName(asset)), findsOneWidget);
  }, skip: _noNative);

  // A file the core cannot load, or a wrong name in stateMachineFor, reports an exception.
  testWidgets('every bundled file plays', (tester) async {
    for (final asset in await fixtureAssets(rootBundle)) {
      await tester.pumpWidget(MaterialApp(key: ValueKey(asset), home: DetailPage(asset: asset)));
      await _settle(tester);
      expect(tester.takeException(), isNull, reason: asset);
      final view = find.byType(VbieView);
      expect(tester.widget<VbieView>(view).stateMachine, stateMachineFor(asset));
      expect(find.descendant(of: view, matching: find.byType(CustomPaint)), findsOneWidget);
    }
  }, skip: _noNative);
}

/// A playing view never settles, so pump past the page transition instead.
Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 40; i++) {
    await tester.pump(const Duration(milliseconds: 16));
  }
}
