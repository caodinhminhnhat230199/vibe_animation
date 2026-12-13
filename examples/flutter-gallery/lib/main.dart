import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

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
  runApp(const MaterialApp(debugShowCheckedModeBanner: false, home: GalleryPage()));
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
  // Empty = play the first animation. Applied on submit, so typing does not reload per key.
  late final _stateMachine = TextEditingController(text: stateMachineFor(_selected) ?? '');
  late String _machine = _stateMachine.text;
  List<String> _log = const [];

  @override
  void dispose() {
    _stateMachine.dispose();
    super.dispose();
  }

  void _select(String asset) => setState(() {
    _selected = asset;
    _stateMachine.text = _machine = stateMachineFor(asset) ?? '';
  });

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
                  onSelectionChanged: (s) => setState(() => _count = s.first),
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
                      child: TextField(
                        controller: _stateMachine,
                        decoration: const InputDecoration(labelText: 'State machine'),
                        onSubmitted: (v) => setState(() => _machine = v.trim()),
                      ),
                    ),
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
                    children: [
                      for (final line in _log)
                        Text(line, style: const TextStyle(fontFamily: 'monospace', fontSize: 12)),
                    ],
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
