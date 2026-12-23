import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:shared_preferences/shared_preferences.dart';

import 'native/platform_hooks.dart';

/// Another address can be given when building, to test updating.
const String _releaseUrl = String.fromEnvironment(
  'OPENMIC_UPDATES',
  defaultValue: 'https://github.com/Felipe-Luvizotto/OpenMic/releases/download/android-latest',
);

const String apkUrl = '$_releaseUrl/OpenMic.apk';

/// Whether the published build number in [published] is newer than [installed].
///
/// Builds not made by the publishing workflow carry the number 1 and are left
/// alone: whoever built them knows how to build a newer one.
bool isNewer(String published, int? installed) {
  final int? latest = int.tryParse(published.trim());
  return latest != null && installed != null && installed > 1 && latest > installed;
}

/// Asks GitHub for the latest build number. Quietly false when offline.
Future<bool> updateAvailable() async {
  if (!Platform.isAndroid) return false;
  final HttpClient client = HttpClient()..connectionTimeout = const Duration(seconds: 5);
  try {
    final HttpClientRequest request = await client.getUrl(Uri.parse('$_releaseUrl/version.txt'));
    final HttpClientResponse response = await request.close();
    if (response.statusCode != HttpStatus.ok) return false;
    final String body = await response.transform(utf8.decoder).join();
    return isNewer(body, await appVersionCode());
  } on Exception {
    return false;
  } finally {
    client.close();
  }
}

const String _startedKey = 'update_started';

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
