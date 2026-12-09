import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

import 'fixtures.dart';
import 'fps_overlay.dart';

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
                FutureBuilder<List<String>>(
                  future: _fixtures,
                  builder: (context, snap) => DropdownMenu<String>(
                    key: ValueKey(snap.data?.length),
                    initialSelection: _selected,
                    dropdownMenuEntries: [
                      for (final a in snap.data ?? const <String>[])
                        DropdownMenuEntry(value: a, label: a.split('/').last),
                    ],
                    onSelected: (v) => setState(() => _selected = v ?? _selected),
                  ),
                ),
                Expanded(
                  child: GridView.count(
                    key: ValueKey((_count, _selected)),
                    crossAxisCount: columns,
                    children: [for (var i = 0; i < _count; i++) VbieView(source: VbieSource.asset(_selected))],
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
