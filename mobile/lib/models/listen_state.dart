/// How it is going with playing the computer's sound on this phone.
enum ListenState {
  off,
  starting,
  playing,

  /// The computer, or this phone, could not do it just now.
  failed,

  /// The computer's system can't share its sound yet.
  unsupported,

  /// The computer doesn't know what this is about: its app is too old.
  outdated,
}
