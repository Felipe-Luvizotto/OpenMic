import Flutter
import UIKit

@main
@objc class AppDelegate: FlutterAppDelegate, FlutterImplicitEngineDelegate {
  private var speaker: SpeakerPlayer?

  override func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    return super.application(application, didFinishLaunchingWithOptions: launchOptions)
  }

  func didInitializeImplicitFlutterEngine(_ engineBridge: FlutterImplicitEngineBridge) {
    GeneratedPluginRegistrant.register(with: engineBridge.pluginRegistry)
    // The same names as in MainActivity.kt; the rest there is for Android.
    let channel = FlutterMethodChannel(
      name: "dev.openmic/wifi_lock", binaryMessenger: engineBridge.applicationRegistrar.messenger())
    channel.setMethodCallHandler { [weak self] call, result in
      switch call.method {
      case "startSpeaker":
        self?.speaker?.stop()
        self?.speaker = nil
        let sampleRate = (call.arguments as? [String: Any])?["sampleRate"] as? Int ?? 48000
        do {
          let player = try SpeakerPlayer(sampleRate: Double(sampleRate))
          self?.speaker = player
          result(player.floorMs)
        } catch {
          result(FlutterError(code: "no_speaker", message: error.localizedDescription, details: nil))
        }
      case "writeSpeaker":
        let pcm = (call.arguments as? FlutterStandardTypedData)?.data ?? Data()
        result(self?.speaker?.write(pcm))
      case "stopSpeaker":
        self?.speaker?.stop()
        self?.speaker = nil
        result(nil)
      default:
        result(FlutterMethodNotImplemented)
      }
    }
  }
}
