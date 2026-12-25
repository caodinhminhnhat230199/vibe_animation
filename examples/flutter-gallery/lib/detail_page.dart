import 'package:flutter/material.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

import 'fixtures.dart';
import 'fps_overlay.dart';
import 'interaction.dart';

/// Plays [asset] in 1, 10 or 50 views, with a state machine field and an event log.
class DetailPage extends StatefulWidget {
  const DetailPage({super.key, required this.asset});

  final String asset;

  @override
  State<DetailPage> createState() => _DetailPageState();
}

class _DetailPageState extends State<DetailPage> {
  static const _counts = [1, 10, 50];
  int _count = 1;
  // Empty = play the first animation. Applied on submit or focus loss, so typing does not
  // reload per key.
  late final _stateMachine = TextEditingController(text: stateMachineFor(widget.asset) ?? '');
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
  void _setGrid({int? count, String? machine}) => setState(() {
    _count = count ?? _count;
    _stateMachine.text = _machine = (machine ?? _machine).trim();
    final old = _controllers;
    _controllers = _newControllers();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      for (final c in old) {
        c.dispose();
      }
    });
  });

  @override
  Widget build(BuildContext context) {
    final columns = _count == 1 ? 1 : (_count == 10 ? 2 : 5);
    return Scaffold(
      appBar: AppBar(title: Text(fixtureName(widget.asset))),
      body: SafeArea(
        child: Column(
          children: [
            const SizedBox(width: double.infinity, child: FpsOverlay()),
            const SizedBox(height: 8),
            SegmentedButton<int>(
              segments: [for (final c in _counts) ButtonSegment(value: c, label: Text('$c'))],
              selected: {_count},
              onSelectionChanged: (s) => _setGrid(count: s.first),
            ),
            Wrap(
              alignment: WrapAlignment.center,
              crossAxisAlignment: WrapCrossAlignment.center,
              spacing: 8,
              children: [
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
                key: ValueKey((_count, _machine)),
                crossAxisCount: columns,
                children: [
                  for (var i = 0; i < _count; i++)
                    VbieView(
                      source: VbieSource.asset(widget.asset),
                      controller: _controllers[i],
                      stateMachine: _machine.isEmpty ? null : _machine,
                      onEvent: (e) => setState(() => _log = appendEvent(_log, e, DateTime.now())),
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
      ),
    );
  }
}
