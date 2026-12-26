import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:openmic_mobile/audio/frame_sorter.dart';

void main() {
  late FrameSorter sorter;
  setUp(() => sorter = FrameSorter());

  /// Frames are named by their number; null is one that never came.
  List<int?> add(int sequence) => sorter
      .add(sequence, Uint8List.fromList(<int>[sequence & 0xFF]))
      .map((Uint8List? frame) => frame?.first)
      .toList();

  test('copies are played once', () {
    expect(add(5), <int>[5]);
    expect(add(6), <int>[6]);
    expect(add(5), isEmpty);
    expect(add(7), <int>[7]);
    expect(add(6), isEmpty);
  });

  test('a lost packet is filled by its copy', () {
    add(1);
    expect(add(3), isEmpty);
    expect(add(2), <int>[2, 3]);
  });

  test('one that never comes is given up', () {
    add(1);
    expect(add(3), isEmpty);
    expect(add(4), isEmpty);
    expect(add(5), <int?>[null, 3, 4, 5]);
    expect(add(2), isEmpty);
  });

  test('counts across the wraparound, and from the start again', () {
    expect(add(0xFFFFFFFF), <int>[0xFF]);
    expect(add(0), <int>[0]);
    expect(add(1000), <int>[1000 & 0xFF]);
    expect(add(0), <int>[0]);
  });
}
