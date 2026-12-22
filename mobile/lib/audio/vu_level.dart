import 'dart:math' as math;
import 'dart:typed_data';

/// Input level for the on-screen meter, computed from raw PCM chunks.
///
/// Rises with the voice immediately and falls back over a few hundred
/// milliseconds, so the meter visibly follows speech.
///
/// Kept separate from the widget so the maths is testable without a
/// microphone: the meter was silently broken once by a RangeError thrown in
/// here, which also killed audio because it ran on the capture path.
class VuLevelTracker {
  VuLevelTracker({this.sampleRate = 48000});

  final int sampleRate;

  /// Time for the level to fall to about a third once the sound stops.
  static const double _releaseSeconds = 0.15;

  double _level = 0.0;

  double get level => _level;

  void reset() => _level = 0.0;

  /// Feed one chunk of little-endian PCM16; returns the level (0..1).
  double add(Uint8List pcmChunk) {
    final int sampleCount = pcmChunk.length >> 1;
    if (sampleCount == 0) return _level;

    int peak = 0;
    // ByteData reads are unaligned, unlike Int16List.view — the record
    // plugin's chunk can start at an odd offsetInBytes into its underlying
    // buffer, which made Int16List.view throw RangeError on every chunk.
    final ByteData samples = ByteData.sublistView(pcmChunk);
    for (int i = 0; i < sampleCount; i++) {
      final int sample = samples.getInt16(i * 2, Endian.little).abs();
      if (sample > peak) peak = sample;
    }
    // Square root: ordinary speech peaks around 0.1-0.3 of full scale and
    // would barely move a linear meter.
    final double instant = math.sqrt(peak / 32768.0);
    // By duration, not per chunk: phones deliver chunks of different sizes.
    final double decay = math.exp(-sampleCount / sampleRate / _releaseSeconds);
    _level = math.max(instant, _level * decay);
    return _level;
  }
}
