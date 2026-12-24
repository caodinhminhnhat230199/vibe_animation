import 'package:flutter/material.dart';
import 'package:flutter_gallery/interaction.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

void main() {
  test('stateMachineFor names the button machine only', () {
    expect(stateMachineFor('assets/fixtures/button.vbie'), 'Button');
    expect(stateMachineFor('assets/fixtures/button.vbie.json'), 'Button');
    expect(stateMachineFor('assets/fixtures/year-recap.vbie.json'), 'Story');
    expect(stateMachineFor('assets/fixtures/bounce.vbie.json'), isNull);
  });

  test('appendEvent keeps the newest 20, newest first', () {
    final at = DateTime(2026, 12, 12, 12, 0, 1, 500);
    var log = <String>[];
    for (var i = 0; i < 25; i++) {
      log = appendEvent(log, VbieEvent('e$i', ''), at);
    }
    expect(log, hasLength(20));
    expect(log.first, '12:00:01.500 e24');
    expect(log.last, '12:00:01.500 e5');
    expect(
      appendEvent(log, const VbieEvent('success', 'done'), at).first,
      '12:00:01.500 success done',
    );
    expect(appendEvent(const [], const VbieEvent('press', ''), DateTime(2026, 1, 2, 3, 4, 5, 6)), [
      '03:04:05.006 press',
    ]);
  });

  testWidgets('Fire success fires the trigger on every player, only with a state machine', (
    tester,
  ) async {
    final spies = [_Spy(), _Spy()];
    Widget page(String machine) => MaterialApp(
      home: Scaffold(
        body: FireSuccessButton(stateMachine: machine, controllers: spies),
      ),
    );

    await tester.pumpWidget(page(''));
    expect(find.text('Fire success'), findsNothing);

    await tester.pumpWidget(page('Button'));
    await tester.tap(find.text('Fire success'));
    expect(
      [for (final s in spies) s.fired],
      [
        ['success'],
        ['success'],
      ],
    );
  });
}

class _Spy extends VbieController {
  final fired = <String>[];

  @override
  void fireTrigger(String name) => fired.add(name);
}
