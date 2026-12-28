import 'package:shared_preferences/shared_preferences.dart';

import '../audio/mic_gain.dart';
import '../protocol.dart';

/// User preferences that outlive a session. Not secret, unlike the pairing
/// credentials in CredentialsStore.
class SettingsStore {
  static const String _bitrateKey = 'opus_bitrate';
  static const String _micVolumeKey = 'mic_volume';
  static const String _autoConnectKey = 'auto_connect';
  static const String _listenKey = 'listen';

  Future<int> loadBitrate() async {
    final prefs = await SharedPreferences.getInstance();
    return Protocol.clampBitrate(prefs.getInt(_bitrateKey) ?? Protocol.opusBitrate);
  }

  Future<void> saveBitrate(int bitrate) async {
    final prefs = await SharedPreferences.getInstance();
    await prefs.setInt(_bitrateKey, Protocol.clampBitrate(bitrate));
  }

  /// Whether to connect to the last computer when the app opens.
  Future<bool> loadAutoConnect() async =>
      (await SharedPreferences.getInstance()).getBool(_autoConnectKey) ?? true;

  Future<void> saveAutoConnect(bool on) async =>
      (await SharedPreferences.getInstance()).setBool(_autoConnectKey, on);

  /// Whether the computer's sound was playing here the last time.
  Future<bool> loadListen() async =>
      (await SharedPreferences.getInstance()).getBool(_listenKey) ?? false;

  Future<void> saveListen(bool on) async =>
      (await SharedPreferences.getInstance()).setBool(_listenKey, on);

  Future<int> loadMicVolume() async {
    final prefs = await SharedPreferences.getInstance();
    return MicGain.clampPercent(prefs.getInt(_micVolumeKey) ?? MicGain.defaultPercent);
  }

  Future<void> saveMicVolume(int percent) async {
    final prefs = await SharedPreferences.getInstance();
    await prefs.setInt(_micVolumeKey, MicGain.clampPercent(percent));
  }
}
