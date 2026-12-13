import 'dart:async';
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

final bool skip = Platform.environment['VBIE_FFI_LIB'] == null;

final source = VbieSource.bytes(File('../../fixtures/bounce.vbie.json').readAsBytesSync());

final buttonSource = VbieSource.bytes(File('../../fixtures/button.vbie.json').readAsBytesSync());

bool ticking(WidgetTester tester) => SchedulerBinding.instance.transientCallbackCount > 0;

/// Pumps 16 ms frames for [seconds].
Future<void> frames(WidgetTester tester, double seconds) async {
  for (var t = 0.0; t < seconds; t += 0.016) {
    await tester.pump(const Duration(milliseconds: 16));
  }
}

/// The button state machine in a centered 200 x 200 view, loaded and drawn once.
Future<Offset> pumpButton(
  WidgetTester tester,
  VbieController controller, [
  List<VbieEvent>? events,
]) async {
  await tester.pumpWidget(
    Center(
      child: SizedBox(
        width: 200,
        height: 200,
        child: VbieView(
          source: buttonSource,
          controller: controller,
          stateMachine: 'Button',
          onEvent: events?.add,
        ),
      ),
    ),
  );
  await tester.pump(); // the source finishes loading
  await tester.pump(const Duration(milliseconds: 16)); // first draw: pointers map from here on
  return tester.getCenter(find.byType(VbieView));
}

VbieController newController() {
  final controller = VbieController();
  addTearDown(controller.dispose);
  return controller;
}

void main() {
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

  group('interaction', () {
    testWidgets('hover and press reach the core and onEvent', (tester) async {
      final controller = newController();
      final events = <VbieEvent>[];
      final center = await pumpButton(tester, controller, events);
      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await mouse.addPointer(location: Offset.zero);
      addTearDown(mouse.removePointer);
      await mouse.moveTo(center);
      await frames(tester, 0.1);
      expect(controller.getBool('hover'), isTrue);
      await mouse.down(center);
      await frames(tester, 0.1);
      await mouse.up();
      await frames(tester, 0.1);
      expect(events, contains(const VbieEvent('press', '')));
    }, skip: skip);

    testWidgets('a_touch_tap_ends_in_idle', (tester) async {
      final controller = newController();
      final center = await pumpButton(tester, controller);
      await tester.tapAt(center);
      await frames(tester, 0.5);
      expect(controller.getBool('hover'), isFalse);
      expect(controller.getBool('pressed'), isFalse);
    }, skip: skip);

    testWidgets('fireTrigger plays success and emits it', (tester) async {
      final controller = newController();
      final events = <VbieEvent>[];
      await pumpButton(tester, controller, events);
      controller.fireTrigger('success');
      await frames(tester, 0.7);
      expect(events, contains(const VbieEvent('success', 'done')));
    }, skip: skip);

    testWidgets('controller_calls_before_load_apply_after', (tester) async {
      final controller = newController();
      controller.setBool('hover', true);
      expect(controller.getBool('hover'), isNull);
      expect(controller.inputs, isEmpty);
      await pumpButton(tester, controller);
      expect(controller.getBool('hover'), isTrue);
    }, skip: skip);

    testWidgets('unknown names never throw', (tester) async {
      final controller = newController();
      controller.setBool('nope', true);
      await pumpButton(tester, controller);
      controller.setBool('nope', true);
      controller.setNumber('nope', 1);
      controller.fireTrigger('nope');
      expect(controller.getNumber('nope'), isNull);
      expect(tester.takeException(), isNull);
    }, skip: skip);

    testWidgets('reset restores the inputs', (tester) async {
      final controller = newController();
      await pumpButton(tester, controller);
      controller.setBool('pressed', true);
      controller.reset();
      expect(controller.getBool('pressed'), isFalse);
    }, skip: skip);

    testWidgets('a paused view drops pointers except leave', (tester) async {
      final controller = newController();
      final center = await pumpButton(tester, controller);
      controller.pause();
      await tester.pump();
      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await mouse.addPointer(location: center);
      addTearDown(mouse.removePointer);
      await mouse.moveTo(center + const Offset(1, 1));
      controller.play();
      await frames(tester, 0.1);
      expect(controller.getBool('hover'), isFalse);
    }, skip: skip);

    testWidgets('only the primary pointer and primary button are forwarded', (tester) async {
      final controller = newController();
      final center = await pumpButton(tester, controller);
      final first = await tester.startGesture(center - const Offset(90, 90));
      final second = await tester.startGesture(center, pointer: 7);
      await frames(tester, 0.1);
      expect(controller.getBool('pressed'), isFalse);
      await second.up();
      await first.up();
      final right = await tester.createGesture(
        kind: PointerDeviceKind.mouse,
        buttons: kSecondaryMouseButton,
      );
      await right.addPointer(location: center);
      addTearDown(right.removePointer);
      await right.down(center);
      await frames(tester, 0.1);
      expect(controller.getBool('pressed'), isFalse);
      await right.up();
    }, skip: skip);
  });
}
