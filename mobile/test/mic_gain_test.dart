import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';

import 'package:openmic_mobile/audio/mic_gain.dart';

Uint8List pcm(List<int> samples) {
  final ByteData data = ByteData(samples.length * 2);
  for (int i = 0; i < samples.length; i++) {
    data.setInt16(i * 2, samples[i], Endian.little);
  }
  return data.buffer.asUint8List();
}

List<int> samplesOf(Uint8List bytes) {
  final ByteData data = ByteData.sublistView(bytes);
  return <int>[for (int i = 0; i + 1 < bytes.length; i += 2) data.getInt16(i, Endian.little)];
}

void main() {
  test('100% leaves the audio untouched', () {
    final Uint8List audio = pcm(<int>[1, -32768, 32767]);
    expect(MicGain.apply(audio, 100), same(audio));
  });

  test('200% doubles and 50% halves an ordinary voice', () {
    final Uint8List audio = pcm(<int>[5000, -5000, 0]);
    final List<int> louder = samplesOf(MicGain.apply(audio, 200));
    expect(louder[0], closeTo(10000, 2));
    expect(louder[1], closeTo(-10000, 2));
    expect(louder[2], 0);
    expect(samplesOf(MicGain.apply(audio, 50))[0], closeTo(2500, 2));
    expect(samplesOf(audio), <int>[5000, -5000, 0]);
  });

  test('loud peaks keep their sign and order instead of wrapping', () {
    final List<int> out =
        samplesOf(MicGain.apply(pcm(<int>[13000, 14000, 16000, 20000, 32767, -32768]), 200));
    for (int i = 1; i < 5; i++) {
      expect(out[i], greaterThan(out[i - 1]));
    }
    expect(out[4], lessThanOrEqualTo(32767));
    expect(out[5], lessThan(-26000));
  });

  test('works on an odd offset and an odd length', () {
    final Uint8List buffer = Uint8List(8)..setRange(1, 5, pcm(<int>[1000, -1000]));
    final Uint8List out = MicGain.apply(Uint8List.sublistView(buffer, 1, 6), 200);
    expect(samplesOf(out)[0], closeTo(2000, 2));
    expect(samplesOf(out)[1], closeTo(-2000, 2));
    expect(out.length, 5);
  });
}
