import 'dart:typed_data';

import 'package:flutter/foundation.dart';
import 'package:opus_dart/opus_dart.dart';

import '../native/platform_hooks.dart';
import 'frame_sorter.dart';
import 'playout_pacer.dart';

/// Plays on this phone what the computer sends.
class ComputerSpeaker {
  static const int _channels = 2;

  final FrameSorter _sorter = FrameSorter();
  SimpleOpusDecoder? _decoder;
  PlayoutPacer? _pacer;
  // Which start is current: stopping while one is under way cancels it.
  int _session = 0;

  Future<void> start(int sampleRate) async {
    stop();
    final int session = ++_session;
    final SimpleOpusDecoder decoder = SimpleOpusDecoder(sampleRate: sampleRate, channels: _channels);
    final int floorMs;
    try {
      floorMs = await startSpeaker(sampleRate);
    } catch (_) {
      decoder.destroy();
      rethrow;
    }
    if (session != _session) return decoder.destroy();
    _decoder = decoder;
    _pacer = PlayoutPacer(floorMs: floorMs);
  }

  void add(int sequence, Uint8List data) {
    final SimpleOpusDecoder? decoder = _decoder;
    final PlayoutPacer? pacer = _pacer;
    if (decoder == null || pacer == null) return;
    for (final Uint8List? frame in _sorter.add(sequence, data)) {
      try {
        pacer.add(decoder.decode(input: frame, loss: frame == null ? 20 : null)).forEach(_play);
      } on OpusException catch (error) {
        debugPrint('[OpenMic] Undecodable sound from the computer: $error');
      }
    }
  }

  Future<void> _play(Int16List pcm) async {
    final PlayoutPacer? pacer = _pacer;
    final int? played = await writeSpeaker(pcm.buffer.asUint8List(pcm.offsetInBytes, pcm.lengthInBytes));
    if (played != null && identical(pacer, _pacer)) pacer?.onPlayed(played);
  }

  void stop() {
    _session++;
    _decoder?.destroy();
    _decoder = null;
    _pacer = null;
    _sorter.clear();
    stopSpeaker();
  }
}
