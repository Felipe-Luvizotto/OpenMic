import 'dart:math' as math;
import 'dart:typed_data';

/// Makes the captured voice louder or quieter before it is sent.
class MicGain {
  static const int minPercent = 20;
  static const int maxPercent = 200;
  static const int stepPercent = 10;
  static const int defaultPercent = 100;

  /// Above this level peaks are rounded off instead of cut, which crackles.
  static const double _knee = 0.8;

  static int clampPercent(int percent) => percent.clamp(minPercent, maxPercent);

  /// Little-endian PCM16 in and out. The input is never modified.
  static Uint8List apply(Uint8List pcm, int percent) {
    if (percent == defaultPercent) return pcm;
    final double gain = percent / 100;
    final Uint8List louder = Uint8List.fromList(pcm);
    final ByteData samples = ByteData.sublistView(louder);
    for (int i = 0; i + 1 < louder.length; i += 2) {
      final double value = samples.getInt16(i, Endian.little) / 32768 * gain;
      samples.setInt16(i, (_limit(value) * 32767).round(), Endian.little);
    }
    return louder;
  }

  static double _limit(double value) {
    final double size = value.abs();
    if (size <= _knee) return value;
    final double over = (size - _knee) / (1 - _knee);
    // tanh, which dart:math does not have.
    final double rounded = 1 - 2 / (math.exp(2 * over) + 1);
    return value.sign * (_knee + (1 - _knee) * rounded);
  }
}
