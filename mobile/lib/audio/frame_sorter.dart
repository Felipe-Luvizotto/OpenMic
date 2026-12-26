import 'dart:typed_data';

/// Puts the computer's frames back in order. Each one comes twice, the copy
/// right behind the next frame, so a gap usually fills itself at once.
class FrameSorter {
  /// Frames to wait for a missing one before giving it up.
  static const int _patience = 2;

  /// A bigger jump is a computer that started counting again.
  static const int _maxGap = 100;

  final Map<int, Uint8List> _held = <int, Uint8List>{};
  int? _next;

  /// What can be played now that [frame] is here, in order. Null stands for a
  /// frame that never arrived.
  List<Uint8List?> add(int sequence, Uint8List frame) {
    int next = _next ?? sequence;
    if (_ahead(sequence, next).abs() > _maxGap) {
      _held.clear();
      next = sequence;
    }
    _next = next;
    if (_ahead(sequence, next) < 0) return const <Uint8List?>[];
    _held[sequence] = frame;

    final List<Uint8List?> ready = <Uint8List?>[];
    while (_held.containsKey(next) || _held.length > _patience) {
      ready.add(_held.remove(next));
      next = (next + 1) & 0xFFFFFFFF;
    }
    _next = next;
    return ready;
  }

  /// How far [sequence] is after [next], across the 32-bit wraparound.
  static int _ahead(int sequence, int next) => (sequence - next).toSigned(32);

  void clear() {
    _held.clear();
    _next = null;
  }
}
