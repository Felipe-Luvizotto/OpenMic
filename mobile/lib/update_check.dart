import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'native/platform_hooks.dart';

const String _releaseUrl =
    'https://github.com/Felipe-Luvizotto/OpenMic/releases/download/android-latest';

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
