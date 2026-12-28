import 'package:flutter_test/flutter_test.dart';
import 'package:openmic_mobile/audio/mute_state.dart';

void main() {
  test('the latest change wins, wherever it was made', () {
    final MuteState phone = MuteState();
    expect(phone.hear(0, false), isFalse);
    expect(phone.hear(1, true), isFalse);
    expect(phone.on, isTrue);

    phone.toggle();
    expect(phone.on, isFalse);
    expect(phone.hear(1, true), isTrue, reason: 'the computer has not heard yet');
    expect(phone.on, isFalse);
    expect(phone.hear(2, false), isFalse);
  });

  test('a computer that restarted is told again', () {
    final MuteState phone = MuteState()..toggle();
    expect(phone.hear(0, false), isTrue);
    expect(phone.on, isTrue);
    phone.reset();
    expect(phone.hear(0, false), isFalse);
    expect(phone.on, isFalse);
  });
}
