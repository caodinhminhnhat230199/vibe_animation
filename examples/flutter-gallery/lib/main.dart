import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'benchmark_grid.dart';
import 'gallery_page.dart';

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
