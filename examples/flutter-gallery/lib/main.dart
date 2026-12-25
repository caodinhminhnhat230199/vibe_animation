import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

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
  runApp(const MaterialApp(debugShowCheckedModeBanner: false, home: GalleryPage()));
}
