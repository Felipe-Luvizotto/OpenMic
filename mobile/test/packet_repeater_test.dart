import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:openmic_mobile/audio/packet_repeater.dart';

void main() {
  final Uint8List a = Uint8List.fromList(<int>[1]);
  final Uint8List b = Uint8List.fromList(<int>[2]);

  test('each packet goes again with the next one', () {
    final PacketRepeater repeater = PacketRepeater();
    expect(repeater.add(a), <Uint8List>[a]);
    expect(repeater.add(b), <Uint8List>[b, a]);
  });

  test('nothing of an old stream leaks into a new one', () {
    final PacketRepeater repeater = PacketRepeater()..add(a);
    repeater.clear();
    expect(repeater.add(b), <Uint8List>[b]);
  });
}
