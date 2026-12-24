import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

final bool skip = Platform.environment['VBIE_FFI_LIB'] == null;

final buttonBytes = File('../../fixtures/button.vbie.json').readAsBytesSync();
final buttonSource = VbieSource.bytes(buttonBytes);

bool ticking(WidgetTester tester) => SchedulerBinding.instance.transientCallbackCount > 0;

/// Pumps 16 ms frames for [seconds].
Future<void> frames(WidgetTester tester, double seconds) async {
  for (var t = 0.0; t < seconds; t += 0.016) {
    await tester.pump(const Duration(milliseconds: 16));
  }
}

Widget buttonView(VbieController controller, {ValueChanged<VbieEvent>? onEvent, Size? size}) =>
    Center(
      child: SizedBox.fromSize(
        size: size ?? const Size(200, 200),
        child: VbieView(
          source: buttonSource,
          controller: controller,
          stateMachine: 'Button',
          onEvent: onEvent,
        ),
      ),
    );

/// The button state machine in a centered view (200 x 200 by default), loaded and drawn once.
/// Returns the view's top-left corner.
Future<Offset> pumpButton(
  WidgetTester tester,
  VbieController controller, {
  ValueChanged<VbieEvent>? onEvent,
  Size? size,
}) async {
  await tester.pumpWidget(buttonView(controller, onEvent: onEvent, size: size));
  await tester.pump(); // the source finishes loading
  await tester.pump(const Duration(milliseconds: 16)); // first draw: pointers map from here on
  return tester.getTopLeft(find.byType(VbieView));
}

const center = Offset(100, 100);

VbieController newController() {
  final controller = VbieController();
  addTearDown(controller.dispose);
  return controller;
}

Future<TestGesture> mouseAt(WidgetTester tester, Offset location) async {
  final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
  await mouse.addPointer(location: location);
  addTearDown(mouse.removePointer);
  return mouse;
}

void main() {
  testWidgets('hover and press reach the core and onEvent', (tester) async {
    final controller = newController();
    final events = <VbieEvent>[];
    final o = await pumpButton(tester, controller, onEvent: events.add);
    final mouse = await mouseAt(tester, Offset.zero);
    await mouse.moveTo(o + center);
    await frames(tester, 0.1);
    expect(controller.getBool('hover'), isTrue);
    await mouse.down(o + center);
    await frames(tester, 0.1);
    await mouse.up();
    await frames(tester, 0.1);
    expect(events, contains(const VbieEvent('press', '')));
  }, skip: skip);

  testWidgets('a_touch_tap_ends_in_idle', (tester) async {
    final controller = newController();
    final o = await pumpButton(tester, controller);
    await tester.tapAt(o + center);
    await frames(tester, 0.5);
    expect(controller.getBool('hover'), isFalse);
    expect(controller.getBool('pressed'), isFalse);
  }, skip: skip);

  testWidgets('fireTrigger plays success and emits it', (tester) async {
    final controller = newController();
    final events = <VbieEvent>[];
    await pumpButton(tester, controller, onEvent: events.add);
    controller.fireTrigger('success');
    await frames(tester, 0.7);
    expect(events, contains(const VbieEvent('success', 'done')));
  }, skip: skip);

  testWidgets('a throwing onEvent is reported and the view keeps ticking', (tester) async {
    final controller = newController();
    final events = <VbieEvent>[];
    var thrown = false;
    await pumpButton(
      tester,
      controller,
      onEvent: (e) {
        if (thrown) return events.add(e);
        thrown = true;
        throw StateError('boom');
      },
    );
    controller.fireTrigger('success');
    await frames(tester, 0.7);
    expect(tester.takeException(), isA<StateError>());
    controller.reset();
    controller.fireTrigger('success');
    await frames(tester, 0.7);
    expect(events, [const VbieEvent('success', 'done')]);
    expect(ticking(tester), isTrue);
  }, skip: skip);

  testWidgets('onEvent that removes the view stops it cleanly', (tester) async {
    final controller = newController();
    final events = <VbieEvent>[];
    var show = true;
    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) => show
            ? buttonView(
                controller,
                onEvent: (e) {
                  events.add(e);
                  setState(() => show = false);
                },
              )
            : const SizedBox(),
      ),
    );
    await tester.pump();
    controller.fireTrigger('success');
    await frames(tester, 0.7);
    expect(find.byType(VbieView), findsNothing);
    controller.fireTrigger('success');
    await frames(tester, 0.7);
    expect(events, [const VbieEvent('success', 'done')]);
    expect(ticking(tester), isFalse);
    expect(tester.takeException(), isNull);
  }, skip: skip);

  testWidgets('controller_calls_before_load_apply_after', (tester) async {
    final controller = newController();
    controller.setBool('hover', true);
    expect(controller.getBool('hover'), isNull);
    expect(controller.inputs, isEmpty);
    await pumpButton(tester, controller);
    expect(controller.getBool('hover'), isTrue);
  }, skip: skip);

  testWidgets('queued calls keep the last value and respect a queued reset', (tester) async {
    final controller = newController();
    controller.setBool('hover', true);
    controller.setBool('pressed', true);
    controller.reset();
    controller.setBool('pressed', true);
    controller.setBool('hover', false);
    controller.setBool('hover', true);
    controller.setBool('hover', false);
    await pumpButton(tester, controller);
    expect(controller.getBool('pressed'), isTrue);
    expect(controller.getBool('hover'), isFalse);
  }, skip: skip);

  testWidgets('a source change queues calls for the new file', (tester) async {
    final controller = newController();
    await pumpButton(tester, controller);
    final pending = Completer<ByteData?>();
    tester.binding.defaultBinaryMessenger.setMockMessageHandler(
      'flutter/assets',
      (_) => pending.future,
    );
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMessageHandler('flutter/assets', null),
    );
    final state = tester.state(find.byType(VbieView));
    await tester.pumpWidget(
      Center(
        child: SizedBox(
          width: 200,
          height: 200,
          child: VbieView(
            source: const VbieSource.asset('button.vbie.json'),
            controller: controller,
            stateMachine: 'Button',
          ),
        ),
      ),
    );
    expect(tester.state(find.byType(VbieView)), same(state)); // a reload, not a new view
    expect(controller.getBool('hover'), isNull);
    controller.setBool('hover', true);
    pending.complete(ByteData.sublistView(buttonBytes));
    await tester.pump();
    await tester.pump();
    expect(controller.getBool('hover'), isTrue);
  }, skip: skip);

  testWidgets('unknown names never throw and warn once per name', (tester) async {
    final lines = <String?>[];
    final print = debugPrint;
    debugPrint = (message, {wrapWidth}) => lines.add(message);
    addTearDown(() => debugPrint = print);
    final controller = newController();
    controller.setBool('nope', true);
    await pumpButton(tester, controller);
    controller.setBool('nope', true);
    controller.setNumber('nope', 1);
    controller.fireTrigger('nope');
    controller.fireTrigger('other');
    expect(controller.getNumber('nope'), isNull);
    expect(lines, ['vbie: unknown input "nope"', 'vbie: unknown input "other"']);
    debugPrint = print; // the test binding checks it before tear-down
  }, skip: skip);

  testWidgets('reset restores the inputs and the pointer tracking', (tester) async {
    final controller = newController();
    final o = await pumpButton(tester, controller);
    final first = await tester.startGesture(o + center);
    await frames(tester, 0.1);
    expect(controller.getBool('pressed'), isTrue);
    controller.reset();
    expect(controller.getBool('pressed'), isFalse);
    final second = await tester.startGesture(o + center, pointer: 7);
    await frames(tester, 0.1);
    expect(controller.getBool('pressed'), isTrue);
    await second.up();
    await first.up();
  }, skip: skip);

  testWidgets('a paused view drops pointers except leave', (tester) async {
    final controller = newController();
    final o = await pumpButton(tester, controller);
    controller.pause();
    await tester.pump();
    final mouse = await mouseAt(tester, o + center);
    await mouse.moveTo(o + center + const Offset(1, 1));
    controller.play();
    await frames(tester, 0.1);
    expect(controller.getBool('hover'), isFalse);
  }, skip: skip);

  testWidgets('a paused view still lets hover end', (tester) async {
    final controller = newController();
    final o = await pumpButton(tester, controller);
    final mouse = await mouseAt(tester, o + center);
    await mouse.moveTo(o + center + const Offset(1, 1));
    await frames(tester, 0.1);
    expect(controller.getBool('hover'), isTrue);
    controller.pause();
    await tester.pump();
    await mouse.moveTo(Offset.zero);
    controller.play();
    await frames(tester, 0.1);
    expect(controller.getBool('hover'), isFalse);
  }, skip: skip);

  testWidgets('only the primary pointer and primary button are forwarded', (tester) async {
    final controller = newController();
    final o = await pumpButton(tester, controller);
    final first = await tester.startGesture(o + const Offset(10, 10));
    final second = await tester.startGesture(o + center, pointer: 7);
    await frames(tester, 0.1);
    expect(controller.getBool('pressed'), isFalse);
    await second.up();
    await first.up();
    final right = await tester.createGesture(
      kind: PointerDeviceKind.mouse,
      buttons: kSecondaryMouseButton,
    );
    await right.addPointer(location: o + center);
    addTearDown(right.removePointer);
    await right.down(o + center);
    await frames(tester, 0.1);
    expect(controller.getBool('pressed'), isFalse);
    await right.up();
  }, skip: skip);

  testWidgets('a non-square view maps pointers like the contain fit', (tester) async {
    final controller = newController();
    // 400 x 200 contain: the 200 x 200 artboard sits at x 100..300; Body spans x 30..170 in it.
    final o = await pumpButton(tester, controller, size: const Size(400, 200));
    final mouse = await mouseAt(tester, o + const Offset(129, 100));
    await mouse.moveTo(o + const Offset(128, 100));
    await frames(tester, 0.1);
    expect(controller.getBool('hover'), isFalse);
    await mouse.moveTo(o + const Offset(131, 100));
    await frames(tester, 0.1);
    expect(controller.getBool('hover'), isTrue);
  }, skip: skip);

  testWidgets('text controller queues pre-load calls, resets, and warns once on unknown runs', (
    tester,
  ) async {
    const doc = '''
    {
      "format": "vbie",
      "version": { "major": 1, "minor": 2 },
      "minRuntime": { "major": 1, "minor": 2 },
      "objects": [
        { "type": "Artboard", "id": 1, "name": "Main", "width": 200, "height": 100 },
        { "type": "Text", "id": 2, "parentId": 1, "name": "Title", "width": 160, "height": 40 },
        { "type": "TextRun", "id": 3, "parentId": 2, "name": "label", "text": "Initial", "color": "#FF000000" }
      ]
    }
    ''';
    final source = VbieSource.bytes(Uint8List.fromList(utf8.encode(doc)));
    final lines = <String?>[];
    final prevPrint = debugPrint;
    debugPrint = (message, {wrapWidth}) => lines.add(message);
    addTearDown(() => debugPrint = prevPrint);

    final controller = newController();
    controller.setText('label', 'dropped');
    controller.reset();
    controller.setText('label', 'first');
    controller.setText('label', 'queued');
    expect(controller.getText('label'), isNull);

    await tester.pumpWidget(
      Center(
        child: SizedBox(
          width: 200,
          height: 100,
          child: VbieView(source: source, controller: controller),
        ),
      ),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 16));
    expect(controller.getText('label'), 'queued');

    controller.pause();
    await tester.pump();
    controller.setText('label', 'paused edit');
    expect(controller.getText('label'), 'paused edit');
    controller.setText('unknown_run', 'x');
    controller.setText('unknown_run', 'y');
    expect(lines, ['vbie: unknown text run "unknown_run"']);
    debugPrint = prevPrint;
  }, skip: skip);

  testWidgets('a press right after toImage still maps through the on-screen view', (tester) async {
    final controller = newController();
    final o = await pumpButton(tester, controller);
    await tester.runAsync(() async => (await controller.toImage(20, 20)).dispose());
    // No frame in between: the core still holds the view of the last draw list.
    final mouse = await mouseAt(tester, Offset.zero);
    await mouse.moveTo(o + center);
    await tester.pump(const Duration(milliseconds: 16));
    expect(controller.getBool('hover'), isTrue);
  }, skip: skip);

  testWidgets('toImage fails when another file loads meanwhile', (tester) async {
    final controller = newController();
    Widget view(VbieSource source) => Center(
      child: SizedBox.square(
        dimension: 200,
        child: VbieView(source: source, controller: controller),
      ),
    );
    final withImage = File('../../fixtures/images.vbie.json').readAsBytesSync();
    await tester.pumpWidget(view(VbieSource.bytes(withImage)));
    await tester.pump(); // loaded, and the image has not decoded: that takes real time
    final image = expectLater(controller.toImage(20, 20), throwsStateError);
    await tester.pumpWidget(view(buttonSource));
    await tester.pump();
    await tester.runAsync(() => image);
  }, skip: skip);
}
