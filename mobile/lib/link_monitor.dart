/// Notices when a stream that looks fine has actually stopped working.
///
/// UDP never reports that nobody is listening, and a recorder can go quiet
/// without an error, so "on air" has to be confirmed from both ends.
class LinkMonitor {
  LinkMonitor({Duration Function()? clock}) : _clock = clock ?? _monotonic();

  static const Duration audioTimeout = Duration(seconds: 5);

  /// The desktop sends one every 2 s, so this is three in a row missing.
  static const Duration keepAliveTimeout = Duration(seconds: 7);

  final Duration Function() _clock;
  Duration _lastAudio = Duration.zero;
  // Null until the first one: older desktops never send any.
  Duration? _lastKeepAlive;

  static Duration Function() _monotonic() {
    final Stopwatch stopwatch = Stopwatch()..start();
    return () => stopwatch.elapsed;
  }

  void start() {
    _lastAudio = _clock();
    _lastKeepAlive = null;
  }

  void onAudio() => _lastAudio = _clock();

  void onKeepAlive() => _lastKeepAlive = _clock();

  bool get isLost {
    final Duration now = _clock();
    final Duration? keepAlive = _lastKeepAlive;
    return now - _lastAudio > audioTimeout ||
        (keepAlive != null && now - keepAlive > keepAliveTimeout);
  }
}
