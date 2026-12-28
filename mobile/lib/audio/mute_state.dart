/// Whether the microphone is muted, which can be changed here and on the
/// computer. Every change counts one up and the highest count wins, so both
/// end up agreeing whatever gets lost on the way.
class MuteState {
  int version = 0;
  bool on = false;

  void toggle() {
    version++;
    on = !on;
  }

  /// What the computer says. Returns whether it knows less than this phone
  /// and has to be told.
  bool hear(int theirVersion, bool theirOn) {
    if (theirVersion > version) {
      version = theirVersion;
      on = theirOn;
    }
    return theirVersion < version;
  }

  void reset() {
    version = 0;
    on = false;
  }
}
