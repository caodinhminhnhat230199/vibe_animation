import 'package:flutter/material.dart';
import 'package:vbie_flutter/vbie_flutter.dart';

import 'fixtures.dart';

/// Plays [asset].
class DetailPage extends StatelessWidget {
  const DetailPage({super.key, required this.asset});

  final String asset;

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: Text(fixtureName(asset))),
    body: SafeArea(
      child: VbieView(source: VbieSource.asset(asset), stateMachine: stateMachineFor(asset)),
    ),
  );
}
