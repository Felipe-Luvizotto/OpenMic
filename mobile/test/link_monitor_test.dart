import 'package:flutter_test/flutter_test.dart';
import 'package:openmic_mobile/link_monitor.dart';

void main() {
  late Duration now;
  late LinkMonitor monitor;

  setUp(() {
    now = const Duration(minutes: 1);
    monitor = LinkMonitor(clock: () => now)..start();
  });

  void pass(int seconds, {bool audio = true, bool keepAlive = true}) {
    for (int i = 0; i < seconds; i++) {
      now += const Duration(seconds: 1);
      if (audio) monitor.onAudio();
      if (keepAlive) monitor.onKeepAlive();
    }
  }

  test('a healthy stream is never lost', () {
    pass(3600);
    expect(monitor.isLost, isFalse);
  });

  test('a desktop that goes silent is noticed', () {
    pass(10);
    pass(7, keepAlive: false);
    expect(monitor.isLost, isFalse);
    pass(1, keepAlive: false);
    expect(monitor.isLost, isTrue);
  });

  test('a desktop too old to send keep-alives is not mistaken for a dead one', () {
    pass(3600, keepAlive: false);
    expect(monitor.isLost, isFalse);
  });

  test('a recorder that stops delivering audio is noticed', () {
    pass(6, audio: false);
    expect(monitor.isLost, isTrue);
  });

  test('starting again forgets the previous session', () {
    pass(1);
    now += const Duration(minutes: 5);
    monitor.start();
    expect(monitor.isLost, isFalse);
  });
}
