import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'detail_page.dart';
import 'fixtures.dart';
import 'gato_login_page.dart';

/// Lists every bundled animation file; a tap opens its [DetailPage], or the login demo for gato.
class GalleryPage extends StatefulWidget {
  const GalleryPage({super.key});

  @override
  State<GalleryPage> createState() => _GalleryPageState();
}

class _GalleryPageState extends State<GalleryPage> {
  late final Future<List<String>> _fixtures = fixtureAssets(rootBundle);

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('vbie gallery')),
    body: FutureBuilder<List<String>>(
      future: _fixtures,
      builder: (context, snap) {
        if (snap.hasError) return Center(child: Text('Cannot list the files: ${snap.error}'));
        final assets = snap.data;
        if (assets == null) return const Center(child: CircularProgressIndicator());
        return ListView.builder(
          itemCount: assets.length,
          itemBuilder: (context, i) => ListTile(
            title: Text(fixtureName(assets[i])),
            trailing: const Icon(Icons.chevron_right),
            onTap: () => Navigator.of(
              context,
            ).push(MaterialPageRoute<void>(builder: (_) => _pageFor(assets[i]))),
          ),
        );
      },
    ),
  );
}

Widget _pageFor(String asset) => switch (fixtureName(asset)) {
  'gato_input_password.vbie' => GatoLoginPage(asset: asset),
  _ => DetailPage(asset: asset),
};
