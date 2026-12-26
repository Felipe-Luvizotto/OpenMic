import 'dart:math';
import 'dart:typed_data';

/// Decides how much sound to keep waiting on the phone: enough to ride out
/// the WiFi's hiccups, and no more, as all of it is delay.
///
/// The phone and the computer never agree exactly on how long a second is, so
/// without this the delay would also grow, or the sound skip, by itself.
class PlayoutPacer {
  PlayoutPacer({int floorMs = 40, Duration Function()? clock})
      : _floor = min(max(floorMs, 40), _maxReserve),
        _clock = clock ?? _monotonic() {
    _reserve = _floor;
  }

  static const int _samplesPerMs = 48;
  static const int _channels = 2;
  static const int _maxReserve = 200;
  static const int _step = 20;

  /// Frames between decisions: 2 s, and 20 s to dare a smaller reserve.
  static const int _window = 100;
  static const int _calm = 1000;

  /// This much too late, sound is thrown away rather than squeezed.
  static const int _tooLate = 250;

  final int _floor;
  final Duration Function() _clock;
  late int _reserve;

  int _written = 0;
  int _played = 0;
  Duration _playedAt = Duration.zero;
  bool _started = false;

  int _lowest = 1 << 30;
  int _inWindow = 0;
  int _sinceDry = 0;
  bool _squeeze = false;
  Int16List? _half;

  int get reserveMs => _reserve;

  static Duration Function() _monotonic() {
    final Stopwatch stopwatch = Stopwatch()..start();
    return () => stopwatch.elapsed;
  }

  /// The phone says how many samples per channel it has played so far.
  void onPlayed(int samples) {
    _played = samples;
    _playedAt = _clock();
  }

  /// Sound handed over and not played yet, in ms.
  int get waitingMs {
    if (!_started) return 0;
    final int since = (_clock() - _playedAt).inMilliseconds;
    return max(0, (_written - _played) ~/ _samplesPerMs - since);
  }

  /// What to hand over now that [frame] is ready: usually just that.
  List<Int16List> add(Int16List frame) {
    final int waiting = waitingMs;
    if (waiting == 0) return _restart(frame);
    if (waiting > _reserve + _tooLate) return const <Int16List>[];

    _lowest = min(_lowest, waiting);
    if (++_inWindow >= _window) {
      _squeeze = _lowest >= _reserve + frame.length ~/ _channels ~/ _samplesPerMs;
      _lowest = 1 << 30;
      _inWindow = 0;
    }
    if (++_sinceDry >= _calm) {
      _reserve = max(_floor, _reserve - _step);
      _sinceDry = 0;
    }

    final Int16List? half = _half;
    if (half != null) {
      _half = null;
      return _handOver(<Int16List>[crossfade(half, frame)]);
    }
    if (_squeeze) {
      _squeeze = false;
      _half = frame;
      return const <Int16List>[];
    }
    return _handOver(<Int16List>[frame]);
  }

  /// Ran dry, or only starting: build the reserve again, bigger if it was not
  /// enough.
  List<Int16List> _restart(Int16List frame) {
    if (_started) {
      _reserve = min(_maxReserve, _reserve + _step);
    } else {
      _started = true;
      _playedAt = _clock();
    }
    _half = null;
    _squeeze = false;
    _lowest = 1 << 30;
    _inWindow = 0;
    _sinceDry = 0;
    return _handOver(<Int16List>[Int16List(_reserve * _samplesPerMs * _channels), frame]);
  }

  List<Int16List> _handOver(List<Int16List> frames) {
    for (final Int16List frame in frames) {
      _written += frame.length ~/ _channels;
    }
    return frames;
  }

  /// Two frames in the time of one. Starts like the first and ends like the
  /// second, so both neighbours still join without a click.
  static Int16List crossfade(Int16List first, Int16List second) {
    final int length = min(first.length, second.length);
    final int last = max(1, length ~/ _channels - 1);
    final Int16List mixed = Int16List(length);
    for (int i = 0; i < length; i++) {
      final double fade = (i ~/ _channels) / last;
      mixed[i] = (first[i] * (1 - fade) + second[i] * fade).round();
    }
    return mixed;
  }
}
