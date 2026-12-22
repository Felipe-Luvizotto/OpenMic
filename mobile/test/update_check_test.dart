import 'package:flutter_test/flutter_test.dart';
import 'package:openmic_mobile/update_check.dart';

void main() {
  test('only a higher build number is an update', () {
    expect(isNewer('42\n', 41), isTrue);
    expect(isNewer('42', 42), isFalse);
    expect(isNewer('41', 42), isFalse);
  });

  test('local builds and unreadable answers are ignored', () {
    expect(isNewer('42', 1), isFalse);
    expect(isNewer('42', null), isFalse);
    expect(isNewer('<html>', 41), isFalse);
  });
}
