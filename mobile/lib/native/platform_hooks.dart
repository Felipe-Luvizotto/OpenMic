import 'dart:io';

import 'package:flutter/services.dart';

/// Native helpers. All but the speaker's are only for Android: see
/// MainActivity.kt for what each does, and AppDelegate.swift for the iPhone.
const MethodChannel _nativeChannel = MethodChannel('dev.openmic/wifi_lock');

/// Keeps the WiFi radio at full power (WIFI_MODE_FULL_HIGH_PERF) while
/// connected/pairing — see MainActivity.kt for why this exists.
Future<void> acquireWifiLock() => _invoke('acquire');

Future<void> releaseWifiLock() => _invoke('release');

/// Runs a foreground service with a persistent notification while streaming.
/// Without this, Android is free to suspend mic capture in the background
/// (screen off, app not visible) with no error surfaced anywhere — audio
/// just silently stops, same failure class the WifiLock above fixes for the
/// network side. Mirrors the WifiLock's lifecycle: held through reconnect
/// attempts, released on dispose, give-up, or user-initiated disconnect.
Future<void> startForegroundService() => _invoke('startForegroundService');

Future<void> stopForegroundService() => _invoke('stopForegroundService');

/// The smallest capture buffer this phone supports, in bytes; null when the
/// platform default should be used.
///
/// The recorder only hands audio over once its whole buffer is full, and by
/// default it asks for twice the minimum — which holds every word back for
/// twice as long as needed and then sends it as a burst.
Future<int?> minCaptureBufferBytes(int sampleRate) async {
  if (!Platform.isAndroid) return null;
  try {
    final int? bytes = await _nativeChannel.invokeMethod<int>(
      'minCaptureBufferBytes',
      <String, int>{'sampleRate': sampleRate},
    );
    return bytes != null && bytes > 0 ? bytes : null;
  } on PlatformException {
    return null;
  } on MissingPluginException {
    return null;
  }
}

/// Gets the phone ready to play the computer's sound, in stereo. Returns the
/// least sound, in ms, that has to be waiting for it to play without gaps.
Future<int> startSpeaker(int sampleRate) async =>
    await _nativeChannel.invokeMethod<int>('startSpeaker', <String, int>{'sampleRate': sampleRate}) ?? 0;

/// Queues 16-bit samples, left and right taking turns. Returns how many per
/// channel have been played so far; null when not started.
Future<int?> writeSpeaker(Uint8List pcm) async {
  try {
    return await _nativeChannel.invokeMethod<int>('writeSpeaker', pcm);
  } on PlatformException {
    return null;
  } on MissingPluginException {
    return null;
  }
}

Future<void> stopSpeaker() async {
  try {
    await _nativeChannel.invokeMethod<void>('stopSpeaker');
  } on PlatformException {
    // Nothing was playing.
  } on MissingPluginException {
    // Not on a phone (e.g. tests).
  }
}

/// This build's number, as given to `flutter build --build-number`.
Future<int?> appVersionCode() async {
  if (!Platform.isAndroid) return null;
  try {
    return await _nativeChannel.invokeMethod<int>('appVersionCode');
  } on PlatformException {
    return null;
  } on MissingPluginException {
    return null;
  }
}

/// Whether Android already lets this app install its own updates.
Future<bool> canInstallUpdates() async {
  if (!Platform.isAndroid) return false;
  try {
    return await _nativeChannel.invokeMethod<bool>('canInstallUpdates') ?? false;
  } on PlatformException {
    return false;
  } on MissingPluginException {
    return false;
  }
}

/// Opens the screen where that is allowed. False if this phone has none; it
/// then asks by itself when installing.
Future<bool> openInstallPermission() async {
  try {
    await _nativeChannel.invokeMethod<void>('openInstallPermission');
    return true;
  } on PlatformException {
    return false;
  }
}

/// Hands the APK at [path] to Android, which closes this app to replace it.
/// [onFailure] is called later if that doesn't happen after all.
Future<void> installUpdate(String path, void Function() onFailure) {
  _nativeChannel.setMethodCallHandler((MethodCall call) async {
    if (call.method == 'updateFailed') onFailure();
  });
  return _nativeChannel.invokeMethod<void>('installUpdate', <String, String>{'path': path});
}

/// Opens [url] in the browser.
Future<void> openUrl(String url) => _invoke('openUrl', <String, String>{'url': url});

Future<void> _invoke(String method, [Object? arguments]) async {
  if (!Platform.isAndroid) return;
  try {
    await _nativeChannel.invokeMethod<void>(method, arguments);
  } on PlatformException {
    // Best-effort: streaming still works without these, it's just more
    // exposed to the radio idling down or the OS suspending capture.
  } on MissingPluginException {
    // Same story when the native side isn't registered (e.g. tests).
  }
}
