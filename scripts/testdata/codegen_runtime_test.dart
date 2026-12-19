import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

import 'button.g.dart' as button;
import 'components-vm.g.dart' as components;

void main() {
  testWidgets('generated wrappers use real Flutter controllers including pre-load writes', (tester) async {
    final player = VbieController();
    addTearDown(player.dispose);
    final typed = button.ButtonController.fromBindings(player.codegenBindings);
    typed.setHover(true);
    expect(typed.getHover(), isNull);
    await tester.pumpWidget(Directionality(
      textDirection: TextDirection.ltr,
      child: VbieView(
        source: VbieSource.bytes(File('../../fixtures/button.vbie.json').readAsBytesSync()),
        controller: player,
        stateMachine: 'Button',
      ),
    ));
    await tester.pump();
    expect(typed.getHover(), true);
    typed.setHover(false);
    expect(typed.getHover(), false);

    final badge = VbieController();
    addTearDown(badge.dispose);
    final vm = components.ComponentsVmController.fromBindings(badge.codegenBindings);
    vm.setVmLeftRadius(24);
    expect(vm.getVmLeftRadius(), isNull);
    await tester.pumpWidget(Directionality(
      textDirection: TextDirection.ltr,
      child: VbieView(
        source: VbieSource.bytes(File('../../fixtures/components-vm.vbie.json').readAsBytesSync()),
        controller: badge,
        key: const ValueKey('components'),
      ),
    ));
    await tester.pump();
    expect(vm.getVmLeftRadius(), 24);
    vm.setVmLeftAccent(0xff9123ff);
    expect(badge.viewModel.getColor('left.accent'), 0xff9123ff);
  });
}
