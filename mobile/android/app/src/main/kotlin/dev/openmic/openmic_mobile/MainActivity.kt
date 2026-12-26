package dev.openmic.openmic_mobile

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioRecord
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.provider.Settings
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File

/**
 * Native helpers for two problems Android causes for a background audio
 * streamer that Flutter/Dart can't solve on its own:
 *
 * - WifiManager.WifiLock (WIFI_MODE_FULL_HIGH_PERF), held while streaming or
 *   mid-pairing. Without it, the radio can drop to a power-save state during
 *   an idle stretch (e.g. the user reading the pairing PIN dialog before
 *   confirming) that leaves an already-open UDP socket unable to send —
 *   RawDatagramSocket.send() then returns 0 instead of throwing, silently
 *   dropping the packet, observed to persist well past any reasonable retry
 *   window. The lock is the standard Android mechanism VoIP/streaming apps
 *   use for exactly this class of problem.
 * - A foreground service with a persistent notification, running for the
 *   same "while streaming" window. Without it, Android is free to suspend
 *   mic capture once the app is backgrounded (screen off, app switched
 *   away) — recording just silently stops with no exception anywhere.
 */
class MainActivity : FlutterActivity() {
    private val channelName = "dev.openmic/wifi_lock"
    private var wifiLock: WifiManager.WifiLock? = null
    private var speaker: SpeakerPlayer? = null

    override fun onCreate(savedInstanceState: android.os.Bundle?) {
        super.onCreate(savedInstanceState)
        // Notifications need runtime consent on API 33+. Fire-and-forget: if
        // denied, the foreground service still runs, its notification just
        // won't be visible (see StreamingForegroundService).
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            ActivityCompat.requestPermissions(this, arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1001)
        }
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        val channel = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, channelName)
        UpdateReceiver.onFailure = { channel.invokeMethod("updateFailed", null) }
        channel.setMethodCallHandler { call, result ->
            when (call.method) {
                "acquire" -> {
                    acquireWifiLock()
                    result.success(null)
                }
                "release" -> {
                    releaseWifiLock()
                    result.success(null)
                }
                "startForegroundService" -> {
                    startStreamingForegroundService()
                    result.success(null)
                }
                "stopForegroundService" -> {
                    stopStreamingForegroundService()
                    result.success(null)
                }
                "minCaptureBufferBytes" -> {
                    // Zero or negative means the format isn't supported; the
                    // Dart side then leaves the recorder's default alone.
                    result.success(
                        AudioRecord.getMinBufferSize(
                            call.argument<Int>("sampleRate") ?: 48000,
                            AudioFormat.CHANNEL_IN_MONO,
                            AudioFormat.ENCODING_PCM_16BIT
                        )
                    )
                }
                "startSpeaker" -> {
                    speaker?.stop()
                    speaker = null
                    try {
                        val player = SpeakerPlayer(call.argument<Int>("sampleRate") ?: 48000)
                        speaker = player
                        result.success(player.floorMs)
                    } catch (e: Exception) {
                        result.error("no_speaker", e.message, null)
                    }
                }
                "writeSpeaker" -> result.success(speaker?.write(call.arguments as ByteArray))
                "stopSpeaker" -> {
                    speaker?.stop()
                    speaker = null
                    result.success(null)
                }
                "appVersionCode" -> {
                    val info = packageManager.getPackageInfo(packageName, 0)
                    @Suppress("DEPRECATION")
                    result.success(info.versionCode)
                }
                "canInstallUpdates" -> result.success(
                    Build.VERSION.SDK_INT < Build.VERSION_CODES.O || packageManager.canRequestPackageInstalls()
                )
                "openInstallPermission" -> {
                    try {
                        startActivity(
                            Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:$packageName"))
                        )
                        result.success(null)
                    } catch (e: ActivityNotFoundException) {
                        result.error("no_screen", e.message, null)
                    }
                }
                "installUpdate" -> {
                    val apk = File(call.argument<String>("path")!!)
                    val context = applicationContext
                    Thread {
                        try {
                            UpdateReceiver.install(context, apk)
                            runOnUiThread { result.success(null) }
                        } catch (e: Exception) {
                            runOnUiThread { result.error("not_installed", e.message, null) }
                        }
                    }.start()
                }
                "openUrl" -> {
                    try {
                        startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(call.argument<String>("url"))))
                        result.success(null)
                    } catch (e: ActivityNotFoundException) {
                        result.error("no_browser", e.message, null)
                    }
                }
                else -> result.notImplemented()
            }
        }
    }

    private fun acquireWifiLock() {
        if (wifiLock?.isHeld == true) return
        val wifiManager = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        @Suppress("DEPRECATION")
        val lock = wifiManager.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "OpenMic:streaming")
        lock.setReferenceCounted(false)
        lock.acquire()
        wifiLock = lock
    }

    private fun releaseWifiLock() {
        wifiLock?.let { if (it.isHeld) it.release() }
        wifiLock = null
    }

    private fun startStreamingForegroundService() {
        // From Android 14 on, the service would bring the whole app down.
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) !=
            PackageManager.PERMISSION_GRANTED
        ) return
        val intent = Intent(this, StreamingForegroundService::class.java)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            startForegroundService(intent)
        } else {
            startService(intent)
        }
    }

    private fun stopStreamingForegroundService() {
        stopService(Intent(this, StreamingForegroundService::class.java))
    }

    override fun onDestroy() {
        UpdateReceiver.onFailure = null
        speaker?.stop()
        speaker = null
        releaseWifiLock()
        stopStreamingForegroundService()
        super.onDestroy()
    }
}
