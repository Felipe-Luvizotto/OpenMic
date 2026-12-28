import 'package:shared_preferences/shared_preferences.dart';

/// The computer last connected to, for connecting by itself the next time.
class LastComputer {
  const LastComputer({required this.address, this.name});

  static const String _addressKey = 'last_address';
  static const String _nameKey = 'last_name';

  final String address;

  /// How it announces itself on the network. Null when its address was typed.
  final String? name;

  /// Whether a computer just found is this one. By name if there is one: the
  /// router may have given the address to another.
  bool matches(String foundName, String? foundAddress) =>
      name != null ? name == foundName : address == foundAddress;

  static Future<LastComputer?> load() async {
    final SharedPreferences prefs = await SharedPreferences.getInstance();
    final String? address = prefs.getString(_addressKey);
    return address == null ? null : LastComputer(address: address, name: prefs.getString(_nameKey));
  }

  Future<void> save() async {
    final SharedPreferences prefs = await SharedPreferences.getInstance();
    await prefs.setString(_addressKey, address);
    final String? name = this.name;
    await (name == null ? prefs.remove(_nameKey) : prefs.setString(_nameKey, name));
  }
}
