import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

import 'benchmark_grid.dart';
import 'fixtures.dart';
import 'fps_overlay.dart';
import 'interaction.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  if (Platform.isAndroid) {
    // Ask for the highest refresh rate; iOS uses CADisableMinimumFrameDurationOnPhone.
    try {
      final applied = await const MethodChannel('dev.vbie.gallery/display')
          .invokeMethod<bool>('setHighRefresh');
      debugPrint('setHighRefresh applied: $applied');
    } on PlatformException catch (e) {
      debugPrint('setHighRefresh failed: $e');
    }
  }
  const benchmark = int.fromEnvironment('VBIE_BENCHMARK');
  runApp(MaterialApp(
    debugShowCheckedModeBanner: false,
    home: benchmark == 10 || benchmark == 50 ? const BenchmarkGrid(count: benchmark) : const GalleryPage(),
  ));
}

class GalleryPage extends StatefulWidget {
  const GalleryPage({super.key});

  @override
  State<GalleryPage> createState() => _GalleryPageState();
}

class _GalleryPageState extends State<GalleryPage> {
  static const _counts = [1, 10, 50];
  int _count = 1;
  String _selected = 'assets/fixtures/bounce.vbie.json';
  late final Future<List<String>> _fixtures = fixtureAssets(rootBundle);
  // Empty = play the first animation. Applied on submit or focus loss, so typing does not
  // reload per key.
  late final _stateMachine = TextEditingController(text: stateMachineFor(_selected) ?? '');
  late String _machine = _stateMachine.text;
  List<String> _log = const [];
  // One per player; replaced with the grid (its key), the old ones disposed after the old views.
  late List<VbieController> _controllers = _newControllers();

  List<VbieController> _newControllers() => [for (var i = 0; i < _count; i++) VbieController()];

  @override
  void dispose() {
    _stateMachine.dispose();
    for (final c in _controllers) {
      c.dispose();
    }
    super.dispose();
  }

  /// Changes what the grid shows; new grid key, so new players and controllers.
  void _setGrid({int? count, String? selected, String? machine}) => setState(() {
    _count = count ?? _count;
    _selected = selected ?? _selected;
    _stateMachine.text = _machine = (machine ?? _machine).trim();
    final old = _controllers;
    _controllers = _newControllers();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      for (final c in old) {
        c.dispose();
      }
    });
  });

  void _select(String asset) => _setGrid(selected: asset, machine: stateMachineFor(asset) ?? '');

  @override
  Widget build(BuildContext context) {
    final columns = _count == 1 ? 1 : (_count == 10 ? 2 : 5);
    return Scaffold(
      body: SafeArea(
        child: Stack(
          children: [
            Column(
              children: [
                const SizedBox(height: 40),
                SegmentedButton<int>(
                  segments: [for (final c in _counts) ButtonSegment(value: c, label: Text('$c'))],
                  selected: {_count},
                  onSelectionChanged: (s) => _setGrid(count: s.first),
                ),
                Wrap(
                  alignment: WrapAlignment.center,
                  spacing: 8,
                  children: [
                    FutureBuilder<List<String>>(
                      future: _fixtures,
                      builder: (context, snap) => DropdownMenu<String>(
                        key: ValueKey(snap.data?.length),
                        initialSelection: _selected,
                        dropdownMenuEntries: [
                          for (final a in snap.data ?? const <String>[])
                            DropdownMenuEntry(value: a, label: a.split('/').last),
                        ],
                        onSelected: (v) => _select(v ?? _selected),
                      ),
                    ),
                    SizedBox(
                      width: 140,
                      child: Focus(
                        onFocusChange: (has) {
                          if (!has && _stateMachine.text.trim() != _machine) {
                            _setGrid(machine: _stateMachine.text);
                          }
                        },
                        child: TextField(
                          controller: _stateMachine,
                          decoration: const InputDecoration(labelText: 'State machine'),
                          onSubmitted: (v) => _setGrid(machine: v),
                        ),
                      ),
                    ),
                    FireSuccessButton(stateMachine: _machine, controllers: _controllers),
                  ],
                ),
                Expanded(
                  child: GridView.count(
                    key: ValueKey((_count, _selected, _machine)),
                    crossAxisCount: columns,
                    children: [
                      for (var i = 0; i < _count; i++)
                        VbieView(
                          source: VbieSource.asset(_selected),
                          controller: _controllers[i],
                          stateMachine: _machine.isEmpty ? null : _machine,
                          onEvent: (e) =>
                              setState(() => _log = appendEvent(_log, e, DateTime.now())),
                        ),
                    ],
                  ),
                ),
                SizedBox(
                  height: 120,
                  child: ListView(
                    padding: const EdgeInsets.symmetric(horizontal: 16),
                    children: [for (final line in _log) Text(line, style: logStyle)],
                  ),
                ),
              ],
            ),
            const Positioned(top: 0, left: 0, right: 0, child: FpsOverlay()),
          ],
        ),
      ),
    );
  }
}
