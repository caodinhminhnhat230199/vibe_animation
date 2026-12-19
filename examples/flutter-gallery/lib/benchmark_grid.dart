import 'package:flutter/material.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

import 'fps_overlay.dart';
import 'interaction.dart';

class BenchmarkGrid extends StatelessWidget {
  const BenchmarkGrid({super.key, required this.count});

  final int count;

  @override
  Widget build(BuildContext context) {
    const fixture = String.fromEnvironment('VBIE_BENCHMARK_FIXTURE', defaultValue: 'bounce.vbie.json');
    const asset = 'assets/fixtures/$fixture';
    final columns = count == 50 ? 10 : 5;
    final machine = stateMachineFor(asset);
    return Scaffold(
      body: SafeArea(
        child: Column(
          children: [
            Text('$count players · $fixture'),
            FpsOverlay(benchmarkLabel: 'players=$count fixture=$fixture'),
            Expanded(
              child: Column(
                children: [
                  for (var row = 0; row < count ~/ columns; row++)
                    Expanded(
                      child: Row(
                        children: [
                          for (var column = 0; column < columns; column++)
                            Expanded(child: VbieView(source: const VbieSource.asset(asset), stateMachine: machine)),
                        ],
                      ),
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
