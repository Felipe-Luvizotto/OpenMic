import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:shared_preferences/shared_preferences.dart';

/// Another address can be given when building, to test updating.
const String _releaseUrl = String.fromEnvironment(
  'OPENMIC_UPDATES',
  defaultValue: 'https://github.com/Felipe-Luvizotto/OpenMic/releases/download/android-latest',
);

/// Where anyone can read what this app does.
const String sourceUrl = 'https://github.com/Felipe-Luvizotto/OpenMic';

const String apkUrl = '$_releaseUrl/OpenMic.apk';

/// Whether the published build number in [published] is newer than [installed].
///
/// Builds not made by the publishing workflow carry the number 1 and are left
/// alone: whoever built them knows how to build a newer one.
bool isNewer(String published, int? installed) {
  final int? latest = int.tryParse(published.trim());
  return latest != null && installed != null && installed > 1 && latest > installed;
}

/// Asks GitHub whether there is something newer than build [installed]. Null
/// when there was no answer, as when offline.
Future<bool?> updateAvailable(int installed, {String url = '$_releaseUrl/version.txt'}) async {
  final HttpClient client = HttpClient()..connectionTimeout = const Duration(seconds: 5);
  try {
    final HttpClientRequest request = await client.getUrl(Uri.parse(url));
    final HttpClientResponse response = await request.close();
    if (response.statusCode != HttpStatus.ok) return null;
    final String body = await response.timeout(const Duration(seconds: 10)).transform(utf8.decoder).join();
    return int.tryParse(body.trim()) == null ? null : isNewer(body, installed);
  } on Exception {
    return null;
  } finally {
    client.close(force: true);
  }
}

const String _startedKey = 'update_started';

const String _explainedKey = 'install_explained';

/// Whether the person has already answered why this app installs updates.
/// Whoever said "not now" is asked again when updating.
Future<bool> isPermissionExplained() async =>
    (await SharedPreferences.getInstance()).getBool(_explainedKey) ?? false;

/// Only after an answer: Android may start the app over while it is asked.
Future<void> rememberPermissionExplained() async =>
    (await SharedPreferences.getInstance()).setBool(_explainedKey, true);

/// Android may close the app when the person allows it to install updates.
/// Remembering that one had started lets the app go on where it was.
Future<void> rememberUpdateStarted() async {
  final SharedPreferences prefs = await SharedPreferences.getInstance();
  await prefs.setInt(_startedKey, DateTime.now().millisecondsSinceEpoch);
}

/// Whether an update was interrupted just now. True only once, so that one
/// that keeps failing isn't tried again at every start.
Future<bool> takeInterruptedUpdate() async {
  final SharedPreferences prefs = await SharedPreferences.getInstance();
  final int? started = prefs.getInt(_startedKey);
  if (started == null) return false;
  await prefs.remove(_startedKey);
  final int elapsed = DateTime.now().millisecondsSinceEpoch - started;
  return elapsed >= 0 && elapsed < const Duration(minutes: 5).inMilliseconds;
}

/// Downloads the latest APK and returns where it is. Android itself refuses to
/// install one that is damaged or signed by someone else.
Future<File> downloadUpdate(void Function(int percent) onProgress, {String url = apkUrl, Directory? folder}) async {
  final File file = File('${(folder ?? Directory.systemTemp).path}/OpenMic-update.apk');
  final HttpClient client = HttpClient()..connectionTimeout = const Duration(seconds: 15);
  try {
    final HttpClientRequest request = await client.getUrl(Uri.parse(url));
    final HttpClientResponse response = await request.close();
    if (response.statusCode != HttpStatus.ok) {
      throw HttpException('HTTP ${response.statusCode}');
    }
    final IOSink out = file.openWrite();
    int received = 0;
    int shown = -1;
    try {
      // A stalled connection ends here instead of waiting for good.
      await for (final List<int> piece in response.timeout(const Duration(seconds: 30))) {
        out.add(piece);
        received += piece.length;
        final int percent = response.contentLength > 0 ? received * 100 ~/ response.contentLength : 0;
        if (percent != shown) onProgress(shown = percent);
      }
    } finally {
      await out.close();
    }
    if (response.contentLength > 0 && received != response.contentLength) {
      throw const HttpException('the download was cut short');
    }
    return file;
  } finally {
    client.close(force: true);
  }
}
