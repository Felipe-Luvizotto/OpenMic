import 'dart:ui';

import 'package:flutter/material.dart';

/// The artwork behind the app: slightly blurred, and darkened so that text
/// on top of its white areas stays readable.
class Backdrop extends StatelessWidget {
  const Backdrop({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        // On its own layer: the level meter must not redo the blur.
        RepaintBoundary(
          child: ImageFiltered(
            imageFilter: ImageFilter.blur(sigmaX: 3, sigmaY: 3, tileMode: TileMode.clamp),
            child: Image.asset(
              'assets/background.webp',
              fit: BoxFit.cover,
              excludeFromSemantics: true,
            ),
          ),
        ),
        const ColoredBox(color: Color(0xA60B090B)),
        child,
      ],
    );
  }
}
