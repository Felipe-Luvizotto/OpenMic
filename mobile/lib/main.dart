import 'package:flutter/material.dart';

import 'l10n/strings.dart';
import 'ui/backdrop.dart';
import 'ui/connection_screen.dart';

void main() {
  Strings.initFromPlatform();
  runApp(const OpenMicApp());
}

class OpenMicApp extends StatelessWidget {
  const OpenMicApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'OpenMic',
      theme: ThemeData(
        colorScheme: ColorScheme.fromSeed(
          seedColor: const Color(0xFFE0162B),
          brightness: Brightness.dark,
          primary: const Color(0xFFF0182D),
          onPrimary: Colors.white,
          surface: const Color(0xFF121013),
          onSurfaceVariant: const Color(0xFFD6CBCD),
        ),
        cardTheme: const CardThemeData(color: Color(0xD9121013)),
      ),
      home: const Backdrop(child: ConnectionScreen()),
    );
  }
}
