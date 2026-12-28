import 'package:flutter_test/flutter_test.dart';
import 'package:openmic_mobile/storage/last_computer.dart';
import 'package:shared_preferences/shared_preferences.dart';

void main() {
  setUp(() => SharedPreferences.setMockInitialValues(<String, Object>{}));

  test('is remembered, with or without a name', () async {
    expect(await LastComputer.load(), isNull);
    await const LastComputer(address: '10.0.0.2', name: 'OpenMic on studio').save();
    expect((await LastComputer.load())!.name, 'OpenMic on studio');
    await const LastComputer(address: '10.0.0.3').save();
    final LastComputer typed = (await LastComputer.load())!;
    expect(typed.name, isNull);
    expect(typed.address, '10.0.0.3');
  });

  test('is known by its name wherever it is, or else by its address', () {
    const LastComputer named = LastComputer(address: '10.0.0.2', name: 'studio');
    expect(named.matches('studio', '10.0.0.9'), isTrue);
    expect(named.matches('other', '10.0.0.2'), isFalse);
    const LastComputer typed = LastComputer(address: '10.0.0.2');
    expect(typed.matches('studio', '10.0.0.2'), isTrue);
    expect(typed.matches('studio', null), isFalse);
  });
}
