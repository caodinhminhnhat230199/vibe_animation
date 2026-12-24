import 'dart:async';
import 'dart:io';

import 'package:flutter/scheduler.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

final bool skip = Platform.environment['VBIE_FFI_LIB'] == null;

final source = VbieSource.bytes(File('../../fixtures/bounce.vbie.json').readAsBytesSync());

bool ticking(WidgetTester tester) => SchedulerBinding.instance.transientCallbackCount > 0;

void main() {
  test('a non-finite setNumber warns once per name as such', () {
    final lines = <String?>[];
    final print = debugPrint;
    debugPrint = (message, {wrapWidth}) => lines.add(message);
    addTearDown(() => debugPrint = print);
    final controller = VbieController();
    controller.setNumber('level', double.nan);
    controller.setNumber('level', double.infinity);
    controller.setNumber('speed', double.negativeInfinity);
    expect(lines, [
      'vbie: setNumber("level") ignores a non-finite value (NaN)',
      'vbie: setNumber("speed") ignores a non-finite value (-Infinity)',
    ]);
    debugPrint = print;
    controller.dispose();
  });

  test('speed accepts 0..8 and ignores other values with one warning', () {
    final lines = <String?>[];
    final print = debugPrint;
    debugPrint = (message, {wrapWidth}) => lines.add(message);
    addTearDown(() => debugPrint = print);
    final controller = VbieController();
    expect(controller.speed, 1);
    controller.speed = 0.5;
    controller.speed = double.nan;
    controller.speed = 9;
    expect(controller.speed, 0.5);
    controller.speed = 0;
    expect(controller.speed, 0);
    expect(lines, ['vbie: speed must be within 0..8.0; ignored NaN']);
    debugPrint = print;
    controller.dispose();
  });

  testWidgets('plays, pauses and resumes with the controller', (tester) async {
    final controller = VbieController();
    addTearDown(controller.dispose);
    await tester.pumpWidget(
      Center(
        child: SizedBox(
          width: 200,
          height: 200,
          child: VbieView(source: source, controller: controller),
        ),
      ),
    );
    await tester.pump(); // the source finishes loading
    await tester.pump(const Duration(milliseconds: 16));
    expect(ticking(tester), isTrue);
    expect(find.byType(RepaintBoundary), findsWidgets);

    controller.pause();
    await tester.pump();
    expect(controller.isPlaying, isFalse);
    expect(ticking(tester), isFalse);

    controller.play();
    await tester.pump();
    expect(ticking(tester), isTrue);
  }, skip: skip);

  testWidgets('toImage draws the pose at the asked size, also off screen', (tester) async {
    final controller = VbieController();
    addTearDown(controller.dispose);
    await expectLater(controller.toImage(10, 10), throwsStateError);
    await expectLater(controller.toImage(0, 10), throwsRangeError);
    await expectLater(controller.toImage(10, 8193), throwsRangeError);
    await tester.pumpWidget(
      Directionality(
        textDirection: TextDirection.ltr,
        child: Offstage(
          child: VbieView(
            source: VbieSource.bytes(File('../../fixtures/year-recap.vbie.json').readAsBytesSync()),
            controller: controller,
            artboard: 'ShareCard',
          ),
        ),
      ),
    );
    await tester.pump();
    controller.viewModel.setString('name', 'Lan');
    await tester.runAsync(() async {
      final image = await controller.toImage(90, 160);
      expect((image.width, image.height), (90, 160));
      final rgba = (await image.toByteData())!;
      expect(rgba.getUint32(0), 0x3A2BD6FF, reason: 'the card background reaches the corner');
      image.dispose();
    });
    await tester.pumpWidget(const SizedBox());
    await expectLater(controller.toImage(10, 10), throwsStateError);
  }, skip: skip);

  testWidgets('TickerMode(enabled: false) stops the animation', (tester) async {
    await tester.pumpWidget(
      TickerMode(
        enabled: false,
        child: SizedBox(width: 200, height: 200, child: VbieView(source: source)),
      ),
    );
    await tester.pump();
    expect(ticking(tester), isFalse);
  }, skip: skip);

  testWidgets('malformed source reports a VbieException', (tester) async {
    await tester.pumpWidget(VbieView(source: VbieSource.bytes(Uint8List.fromList([123]))));
    await tester.pump();
    expect(tester.takeException().toString(), startsWith('VbieException(1)'));
  }, skip: skip);

  testWidgets('unmounting before the source loads does not throw', (tester) async {
    tester.binding.defaultBinaryMessenger.setMockMessageHandler(
      'flutter/assets',
      (_) => Completer<ByteData?>().future, // never completes
    );
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMessageHandler('flutter/assets', null),
    );
    await tester.pumpWidget(const VbieView(source: VbieSource.asset('pending.vbie.json')));
    await tester.pumpWidget(const SizedBox());
    expect(tester.takeException(), isNull);
  });

  testWidgets('a parent rebuild with an equal source does not reload it', (tester) async {
    final json = File('../../fixtures/bounce.vbie.json').readAsBytesSync();
    var loads = 0;
    tester.binding.defaultBinaryMessenger.setMockMessageHandler('flutter/assets', (_) async {
      loads++;
      return ByteData.sublistView(json);
    });
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMessageHandler('flutter/assets', null),
    );
    late StateSetter rebuild;
    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) {
          rebuild = setState;
          // Not const: every build makes a new, equal VbieSource.
          return VbieView(source: VbieSource.asset('bounce.vbie.json'));
        },
      ),
    );
    await tester.pump();
    expect(loads, 1);
    rebuild(() {});
    await tester.pump();
    await tester.pump();
    expect(loads, 1);
  }, skip: skip);

  testWidgets('image decode repaints a paused view', (tester) async {
    final controller = VbieController();
    addTearDown(controller.dispose);
    final images = VbieSource.bytes(File('../../fixtures/images.vbie.json').readAsBytesSync());
    await tester.pumpWidget(
      SizedBox(
        width: 320,
        height: 160,
        child: VbieView(source: images, controller: controller),
      ),
    );
    await tester.pump(); // the source finishes loading
    await tester.pump(const Duration(milliseconds: 16)); // first frame: decodes start
    controller.pause();
    await tester.pump();
    final boundary = tester.renderObject<RenderRepaintBoundary>(
      find.descendant(of: find.byType(VbieView), matching: find.byType(RepaintBoundary)),
    );
    int paints() => boundary.debugSymmetricPaintCount + boundary.debugAsymmetricPaintCount;
    final before = paints();
    // Decoding is real async work: poll with bounded retries instead of a fixed wait.
    for (var i = 0; i < 100 && paints() <= before; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
    expect(paints(), greaterThan(before));
  }, skip: skip);
}
