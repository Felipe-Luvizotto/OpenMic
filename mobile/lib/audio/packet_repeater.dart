import 'dart:typed_data';

/// Sends every packet twice, the copy together with the next one, so a packet
/// the WiFi loses still arrives, 20 ms later. The desktop ignores the copies
/// it doesn't need, and at voice bitrates the extra traffic is negligible.
class PacketRepeater {
  Uint8List? _previous;

  /// What to send now that [packet] is ready, in order.
  List<Uint8List> add(Uint8List packet) {
    final Uint8List? previous = _previous;
    _previous = packet;
    return <Uint8List>[packet, if (previous != null) previous];
  }

  /// A new stream starts: nothing of the old one may leak into it.
  void clear() => _previous = null;
}
