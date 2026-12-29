import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:bonsoir/bonsoir.dart';
import 'package:flutter/material.dart';
import 'package:opus_dart/opus_dart.dart';
import 'package:opus_flutter/opus_flutter.dart' as opus_flutter;
import 'package:record/record.dart';

import '../audio/computer_speaker.dart';
import '../audio/mic_gain.dart';
import '../audio/mute_state.dart';
import '../audio/opus_framer.dart';
import '../audio/packet_repeater.dart';
import '../audio/vu_level.dart';
import '../l10n/strings.dart';
import '../link_monitor.dart';
import '../models/connection_status.dart';
import '../models/listen_state.dart';
import '../native/platform_hooks.dart';
import '../protocol.dart';
import '../storage/credentials_store.dart';
import '../storage/last_computer.dart';
import '../storage/settings_store.dart';
import '../update_check.dart';
import 'connection_body.dart';
import 'quality_selector.dart';
import 'update_permission_dialog.dart';

const String serviceType = '_openmic._udp';

class ConnectionScreen extends StatefulWidget {
  const ConnectionScreen({super.key});

  @override
  State<ConnectionScreen> createState() => _ConnectionScreenState();
}

class _ConnectionScreenState extends State<ConnectionScreen> {
  final TextEditingController _ipController = TextEditingController();
  final TextEditingController _portController = TextEditingController(text: '45820');
  final AudioRecorder _recorder = AudioRecorder();
  final CredentialsStore _credentialsStore = const CredentialsStore();
  final SettingsStore _settingsStore = SettingsStore();

  /// What the computer calls this phone.
  static const String _deviceName = 'Android';

  RawDatagramSocket? _socket;
  // Set up once per socket and never cancelled until the socket itself
  // closes — repeatedly cancelling/re-listening on a RawDatagramSocket
  // between the HELLO/CHAL and PAIR_RESP/ACK steps was observed to leave the
  // socket permanently unable to send afterwards (send() returns 0 forever,
  // Wifi-radio-sleep and buffer-backpressure theories both ruled out on
  // device). One persistent listener dispatching into a swappable completer
  // avoids ever tearing down the socket's read/write registration mid-flow.
  StreamSubscription<RawSocketEvent>? _socketSubscription;
  Completer<Datagram?>? _pendingResponse;
  StreamSubscription<Uint8List>? _audioSubscription;
  InternetAddress? _serverAddress;
  int _serverPort = 45820;
  int _sequence = 0;
  final PacketRepeater _repeater = PacketRepeater();

  ConnectionStatus _status = ConnectionStatus.disconnected;
  String? _errorMessage;

  // Reconnect state
  int _reconnectAttempt = 0;
  static const int _maxReconnectAttempts = 5;
  static const Duration _baseReconnectDelay = Duration(seconds: 1);
  // A session that had been working is worth much more patience than one that
  // never connected: the computer may be restarting, or the router.
  static const Duration _keepLookingFor = Duration(minutes: 30);
  static const Duration _maxLostDelay = Duration(seconds: 5);
  DateTime? _lostAt;
  Timer? _reconnectTimer;
  final LinkMonitor _link = LinkMonitor();
  Timer? _linkTimer;
  // Name of the computer picked from the list, to follow it if its address
  // changes. Null when the address was typed.
  String? _computerName;
  bool _awake = false;
  // Survives reconnecting: a muted phone must not come back live by itself.
  final MuteState _mute = MuteState();
  bool _autoConnect = true;
  // Set from the app opening until the person does something else.
  LastComputer? _expected;
  // Whether to play the computer's sound, as the last time.
  bool _listenAgain = false;
  // Playing the computer's sound here. Like muting, it survives reconnecting
  // but not disconnecting.
  final ComputerSpeaker _speaker = ComputerSpeaker();
  ListenState _listen = ListenState.off;
  Timer? _listenTimer;
  DateTime _lastRefusal = DateTime(0);
  // What the update button says; null when there is nothing newer.
  String? _updateLabel;
  bool _updating = false;
  // This build's number; null where the app doesn't update itself.
  int? _version;
  // What the last check found, as the name of its text.
  String _versionNote = 'version';
  bool _checking = false;
  Timer? _updateTimer;
  late final AppLifecycleListener _lifecycle;
  bool _updateFailed = false;
  // The person went to Android's settings to allow installing updates.
  bool _awaitingPermission = false;
  bool _userInitiatedDisconnect = false;
  // Which connect attempt is current. One that was cancelled keeps waiting
  // for its reply in the background, and must not touch the next one.
  int _attempt = 0;

  DeviceCredentials? _credentials;

  SimpleOpusEncoder? _opusEncoder;
  final OpusFramer _framer = OpusFramer();
  int _bitrate = Protocol.opusBitrate;
  int _micVolume = MicGain.defaultPercent;

  final VuLevelTracker _vuTracker = VuLevelTracker();
  // A notifier rather than setState: the level changes ~25 times a second and
  // must not rebuild the whole screen each time.
  final ValueNotifier<double> _level = ValueNotifier<double>(0.0);

  BonsoirDiscovery? _discovery;
  StreamSubscription<BonsoirDiscoveryEvent>? _discoverySubscription;
  final Map<String, BonsoirService> _foundDevices = <String, BonsoirService>{};

  @override
  void initState() {
    super.initState();
    _startDiscovery();
    _loadStoredCredentials();
    _loadBitrate();
    _loadMicVolume();
    unawaited(_loadListen());
    _initOpusEncoder();
    unawaited(_expectLastComputer());
    _updateTimer = Timer.periodic(const Duration(minutes: 30), (_) => _checkForUpdate());
    _lifecycle = AppLifecycleListener(onResume: _onResume);
    unawaited(_explainUpdatesOnce());
  }

  /// On the first opening, so that Android's question isn't a surprise later.
  Future<void> _explainUpdatesOnce() async {
    // Whoever built number 1 themselves gets no updates.
    if ((await appVersionCode() ?? 0) <= 1 || await canInstallUpdates()) return;
    if (await isPermissionExplained() || !mounted) return;
    final bool agreed = await _explainUpdates();
    await rememberPermissionExplained();
    if (agreed) await openInstallPermission();
  }

  Future<bool> _explainUpdates() => explainUpdatePermission(context, onSeeCode: () => openUrl(sourceUrl));

  Future<void> _onResume() async {
    _foundDevices.values.toList().forEach(_connectIfExpected);
    if (!_awaitingPermission) return _checkForUpdate();
    _awaitingPermission = false;
    if (await canInstallUpdates()) return _update();
    await takeInterruptedUpdate(); // changed their mind
  }

  /// Connects by itself to the last computer, once it is seen on the network.
  Future<void> _expectLastComputer() async {
    // An update can only be offered while there is no connection.
    await _checkForUpdate().timeout(const Duration(seconds: 3), onTimeout: () {});
    try {
      final bool wanted = await _settingsStore.loadAutoConnect();
      final LastComputer? last = await LastComputer.load();
      if (!mounted) return;
      setState(() => _autoConnect = wanted);
      if (!wanted || _updateLabel != null || _status != ConnectionStatus.disconnected) return;
      _expected = last;
    } catch (error) {
      return _logDebug('Could not read the last computer: $error');
    }
    _foundDevices.values.toList().forEach(_connectIfExpected);
  }

  void _connectIfExpected(BonsoirService found) {
    final LastComputer? expected = _expected;
    if (expected == null || !expected.matches(found.name, found.hostAddress)) return;
    if (_credentials == null || _status != ConnectionStatus.disconnected) return;
    // Android only lets the microphone start while the app is on screen.
    if (WidgetsBinding.instance.lifecycleState != AppLifecycleState.resumed) return;
    _connectToDiscovered(found);
  }

  Future<void> _onAutoConnect(bool on) async {
    setState(() => _autoConnect = on);
    _expected = null;
    try {
      await _settingsStore.saveAutoConnect(on);
    } catch (error) {
      _logDebug('Could not save the choice: $error');
    }
  }

  Future<void> _loadListen() async {
    try {
      _listenAgain = await _settingsStore.loadListen();
    } catch (error) {
      _logDebug('Could not read whether to listen: $error');
    }
  }

  Future<void> _rememberComputer() async {
    try {
      await LastComputer(address: _ipController.text.trim(), name: _computerName).save();
    } catch (error) {
      _logDebug('Could not remember the computer: $error');
    }
  }

  /// Asked again later, as the network may not be up when the app opens, and
  /// the app may stay open for days. Never during a call.
  ///
  /// [byHand] is for the button: it says so when there was no answer, and
  /// goes on to update at once.
  Future<void> _checkForUpdate({bool byHand = false}) async {
    final bool idle = _status == ConnectionStatus.disconnected || _status == ConnectionStatus.error;
    if (_updateLabel != null || !idle) return;
    final int? version = await appVersionCode();
    // Whoever built number 1 themselves gets no updates.
    if (!mounted || version == null || version <= 1) return;
    setState(() {
      _version = version;
      if (byHand) _checking = true;
    });
    final bool? available = await updateAvailable(version);
    if (!mounted) return;
    setState(() {
      if (byHand) _checking = false;
      _versionNote = switch (available) {
        true => 'version',
        false => 'update_none',
        null => byHand ? 'update_no_answer' : 'version',
      };
      if (available == true) _updateLabel ??= Strings.tr('update_available');
    });
    if (available != true) return;
    final bool goOn = await takeInterruptedUpdate() || byHand;
    final bool stillIdle = _status == ConnectionStatus.disconnected || _status == ConnectionStatus.error;
    if (mounted && goOn && !_updating && !_updateFailed && stillIdle) await _update();
  }

  Future<void> _update() async {
    if (_updateFailed) return openUrl(apkUrl);
    if (!await canInstallUpdates()) {
      if (!mounted || !await _explainUpdates()) return;
      // Android may close the app when the switch is turned.
      await rememberUpdateStarted();
      if (await openInstallPermission()) {
        _awaitingPermission = true;
        return;
      }
    }
    if (_updating) return;
    void show(String label) {
      if (mounted) setState(() => _updateLabel = label);
    }

    setState(() => _updating = true);
    show(Strings.tr('update_downloading', <String, Object?>{'percent': 0}));
    try {
      await rememberUpdateStarted();
      final File apk = await downloadUpdate(
        (int percent) => show(Strings.tr('update_downloading', <String, Object?>{'percent': percent})),
      );
      show(Strings.tr('update_installing'));
      await installUpdate(apk.path, _updateDidNotWork);
    } on Exception catch (error) {
      _logDebug('Could not update: $error');
      _updateDidNotWork();
    }
  }

  void _updateDidNotWork() {
    unawaited(takeInterruptedUpdate());
    if (!mounted) return;
    setState(() {
      _updating = false;
      _updateFailed = true;
      _updateLabel = Strings.tr('update_failed');
    });
  }

  /// Keeps the radio, the processor and the microphone usable with the screen
  /// off. Started once per session: Android refuses to start a microphone
  /// service from the background, which is where reconnecting often happens.
  Future<void> _stayAwake() async {
    if (_awake) return;
    _awake = true;
    await acquireWifiLock();
    await startForegroundService();
  }

  Future<void> _letSleep() async {
    _awake = false;
    await releaseWifiLock();
    await stopForegroundService();
  }

  @override
  void dispose() {
    _updateTimer?.cancel();
    _lifecycle.dispose();
    _reconnectTimer?.cancel();
    _listenTimer?.cancel();
    _speaker.stop();
    _disconnect();
    unawaited(_letSleep());
    _discoverySubscription?.cancel();
    _discovery?.stop();
    _ipController.dispose();
    _portController.dispose();
    _recorder.dispose();
    _opusEncoder?.destroy();
    _level.dispose();
    super.dispose();
  }

  // ------------------------------------------------------------- discovery

  Future<void> _startDiscovery() async {
    try {
      await _startDiscoveryUnguarded();
    } catch (error) {
      // mDNS is a convenience: without it the manual IP field still works,
      // so a platform that refuses to browse must not break the screen.
      _logDebug('Discovery unavailable: $error');
    }
  }

  Future<void> _startDiscoveryUnguarded() async {
    final BonsoirDiscovery discovery = BonsoirDiscovery(type: serviceType);
    _discovery = discovery;
    await discovery.initialize();
    _discoverySubscription = discovery.eventStream?.listen((BonsoirDiscoveryEvent event) {
      if (event is BonsoirDiscoveryServiceFoundEvent) {
        event.service.resolve(discovery.serviceResolver);
      } else if (event is BonsoirDiscoveryServiceResolvedEvent) {
        final BonsoirService svc = event.service;
        setState(() => _foundDevices[svc.name] = svc);
        _connectIfExpected(svc);
      } else if (event is BonsoirDiscoveryServiceLostEvent) {
        final BonsoirService svc = event.service;
        setState(() => _foundDevices.remove(svc.name));
      }
    });
    await discovery.start();
  }

  void _connectToDiscovered(BonsoirService service) {
    final String? host = service.hostAddress;
    if (host == null) return;
    _ipController.text = host;
    _portController.text = service.port.toString();
    _computerName = service.name;
    _lostAt = null;
    _connect();
  }

  void _connectManually() {
    _computerName = null;
    _lostAt = null;
    _connect();
  }

  // ------------------------------------------------------------- settings

  Future<void> _loadStoredCredentials() async {
    DeviceCredentials? stored;
    try {
      stored = await _credentialsStore.load();
    } catch (error) {
      // An unreadable keystore means "not paired yet", not a dead app: the
      // user can pair again and overwrite whatever is in there.
      _logDebug('Could not read stored credentials: $error');
      return;
    }
    if (stored == null || !mounted) return;
    setState(() => _credentials = stored);
  }

  Future<void> _saveCredentials(DeviceCredentials credentials) async {
    await _credentialsStore.save(credentials);
    if (!mounted) {
      _credentials = credentials;
      return;
    }
    setState(() => _credentials = credentials);
  }

  Future<void> _loadBitrate() async {
    int stored;
    try {
      stored = await _settingsStore.loadBitrate();
    } catch (error) {
      _logDebug('Could not read the stored quality setting: $error');
      return;  // keep the default preset
    }
    if (!mounted) return;
    setState(() => _bitrate = QualitySelector.snapToPreset(stored));
  }

  Future<void> _loadMicVolume() async {
    try {
      final int stored = await _settingsStore.loadMicVolume();
      if (mounted) setState(() => _micVolume = stored);
    } catch (e) {
      debugPrint('[OpenMic] Could not read the microphone volume: $e');
    }
  }

  Future<void> _saveMicVolume(int percent) async {
    try {
      await _settingsStore.saveMicVolume(percent);
    } catch (e) {
      debugPrint('[OpenMic] Could not save the microphone volume: $e');
    }
  }

  Future<void> _onBitrateChanged(int bitrate) async {
    setState(() => _bitrate = bitrate);
    try {
      await _settingsStore.saveBitrate(bitrate);
    } catch (error) {
      // The choice still applies to this session; it just won't be
      // remembered next launch.
      _logDebug('Could not persist the quality setting: $error');
    }
  }

  Future<void> _initOpusEncoder() async {
    try {
      // No static type here: opus_flutter.load() returns Future<dynamic>
      // because its actual DynamicLibrary type (dart:ffi vs web_ffi) is
      // resolved per-platform inside opus_dart's own conditional export —
      // annotating it dart:ffi's DynamicLibrary here fights that resolution.
      final lib = await opus_flutter.load();
      initOpus(lib);
      _opusEncoder = SimpleOpusEncoder(
        sampleRate: Protocol.sampleRate,
        channels: Protocol.channels,
        application: Application.voip,
      );
    } catch (e) {
      _logDebug('Opus encoder unavailable: $e');
    }
  }

  void _logDebug(String msg) {
    debugPrint('[OpenMic] $msg');
  }

  // ---------------------------------------------------------------- socket

  /// RawDatagramSocket.send() can write 0 bytes instead of throwing when the
  /// OS isn't ready to accept the write. Note: this must NOT attach its own
  /// listener to retry via RawSocketEvent.write — [_socket] carries exactly
  /// one persistent listener ([_socketSubscription]) for its whole lifetime
  /// now, and RawDatagramSocket only allows a single subscription ever. A
  /// plain delayed retry avoids that conflict.
  Future<void> _sendReliable(Uint8List data, InternetAddress address, int port) async {
    final DateTime deadline = DateTime.now().add(const Duration(seconds: 10));
    while (true) {
      final int sent = _socket!.send(data, address, port);
      if (sent == data.length) return;
      if (DateTime.now().isAfter(deadline)) {
        _logDebug('send() gave up after 10s of retrying');
        throw const SocketException('send() kept writing 0 bytes past the retry deadline');
      }
      _logDebug('send() wrote $sent/${data.length} bytes, retrying');
      await Future<void>.delayed(const Duration(milliseconds: 150));
    }
  }

  Future<void> _connect() async {
    final String ip = _ipController.text.trim();
    final int? port = int.tryParse(_portController.text.trim());
    if (ip.isEmpty || port == null) {
      setState(() {
        _status = ConnectionStatus.error;
        _errorMessage = Strings.tr('invalid_address');
      });
      return;
    }
    _expected = null;
    // A fresh connect attempt is never user-cancelled, so auto-reconnect is
    // allowed again.
    _userInitiatedDisconnect = false;
    final int attempt = ++_attempt;
    setState(() {
      _status = ConnectionStatus.connecting;
      _errorMessage = null;
    });

    final bool allowed = await _recorder.hasPermission();
    if (attempt != _attempt) return; // cancelled meanwhile
    if (!allowed) {
      setState(() {
        _status = ConnectionStatus.error;
        _errorMessage = Strings.tr('mic_permission_denied');
      });
      unawaited(_letSleep());
      return;
    }
    // Only now: Android closes an app that starts a microphone service without
    // the permission to use the microphone.
    await _stayAwake();
    if (attempt != _attempt) return;

    try {
      _serverAddress = InternetAddress(ip);
      _serverPort = port;
      // Never leak a prior bind: if a previous attempt's socket wasn't torn
      // down (e.g. a race between a reconnect timer and a manual connect),
      // close it before binding a fresh one.
      await _socketSubscription?.cancel();
      _socket?.close();
      _socket = await RawDatagramSocket.bind(InternetAddress.anyIPv4, 0);
      _socketSubscription = _socket!.listen((RawSocketEvent event) {
        if (event == RawSocketEvent.read) {
          final Datagram? d = _socket?.receive();
          if (d != null && (_handleComputerSound(d) || _handleServerNotice(d))) return;
          if (d != null && _pendingResponse != null && !_pendingResponse!.isCompleted) {
            _pendingResponse!.complete(d);
          }
        }
      });

      // Send HELLO - paired or unpaired
      final DeviceCredentials? credentials = _credentials;
      final Uint8List helloPacket = credentials != null
          ? Protocol.packHelloPaired(
              credentials.deviceId, credentials.authToken, _deviceName)
          : Protocol.packHello(_deviceName);
      await _sendReliable(helloPacket, _serverAddress!, _serverPort);

      // Wait for response (challenge, ack, or pairing challenge)
      final Datagram? response = await _awaitResponse();
      if (response == null) {
        throw Exception(Strings.tr('server_no_reply'));
      }

      final parsed = Protocol.unpack(response.data);
      if (parsed == null) {
        throw Exception(Strings.tr('invalid_response'));
      }

      final int responseType = parsed['type'] as int;
      if (responseType == Protocol.pairChal) {
        // Pairing challenge received - show PIN to user
        await _showPairingDialog(parsed['pin'] as String);
        return; // Will continue after user confirms
      } else if (responseType == Protocol.pairAck) {
        // Pairing confirmed - save credentials and start streaming
        await _saveCredentials(DeviceCredentials(
          deviceId: parsed['deviceId'] as Uint8List,
          authToken: parsed['authToken'] as Uint8List,
        ));
        _startStreaming();
        return;
      } else if (responseType == Protocol.hello) {
        // Legacy or paired response without pairing flow
        if (parsed['version'] as int == Protocol.version &&
            parsed['deviceId'] != null &&
            parsed['authToken'] != null) {
          await _saveCredentials(DeviceCredentials(
            deviceId: parsed['deviceId'] as Uint8List,
            authToken: parsed['authToken'] as Uint8List,
          ));
        }
        _startStreaming();
        return;
      }

      throw Exception(Strings.tr('unexpected_response', <String, Object?>{'type': responseType}));
    } catch (error) {
      // Cancelling closes the socket under the attempt in progress, which
      // lands here; it was already torn down and isn't an error.
      if (attempt != _attempt) return;
      setState(() {
        _status = ConnectionStatus.error;
        _errorMessage = error.toString();
      });
      await _disconnect();
      // Schedule reconnect if not user-initiated
      if (!_userInitiatedDisconnect) {
        _scheduleReconnect();
      }
    }
  }

  /// Handles what the desktop sends on its own initiative, as opposed to in
  /// reply to the handshake. Returns whether [datagram] was one of those.
  bool _handleServerNotice(Datagram datagram) {
    if (datagram.data.isEmpty) return false;
    final int type = datagram.data[0];
    if (type != Protocol.bye && type != Protocol.keepAlive && type != Protocol.mute) return false;
    if (datagram.address != _serverAddress || _status != ConnectionStatus.streaming) return true;
    if (type == Protocol.keepAlive) {
      _link.onKeepAlive();
      _sendVolume(); // every 2 s, in case one got lost
    } else if (type == Protocol.mute) {
      _onComputerMute(datagram.data);
    } else if (Protocol.unpack(datagram.data)['reason'] == Protocol.byeReplaced) {
      unawaited(_stopReplaced());
    } else {
      unawaited(_handleConnectionLost());
    }
    return true;
  }

  // ------------------------------------------------- the computer's sound

  void _onListen(bool on) {
    _listenAgain = on;
    unawaited(_settingsStore.saveListen(on).catchError(
        (Object error) => _logDebug('Could not save whether to listen: $error')));
    setState(() => _listen = on ? ListenState.starting : ListenState.off);
    if (on) {
      unawaited(_startListening());
    } else {
      _stopListening();
    }
    // Headphones change between good sound and a microphone of their own.
    unawaited(_reopenMicrophone());
  }

  Future<void> _startListening() async {
    _listenTimer?.cancel();
    final DateTime asked = DateTime.now();
    void ask() {
      if (_status != ConnectionStatus.streaming) return;
      _sendListen(true);
      if (_listen == ListenState.starting && DateTime.now().difference(asked) > const Duration(seconds: 7)) {
        setState(() => _listen = ListenState.outdated);
      }
    }

    _listenTimer = Timer.periodic(const Duration(seconds: 2), (_) => ask());
    try {
      await _speaker.start(Protocol.sampleRate);
    } catch (error) {
      _logDebug('Could not play here: $error');
      _stopListening();
      if (mounted) setState(() => _listen = ListenState.failed);
      return;
    }
    if (_listen != ListenState.off) ask();
  }

  void _stopListening() {
    _listenTimer?.cancel();
    _listenTimer = null;
    _speaker.stop();
    _sendListen(false);
  }

  void _sendListen(bool on) => _sendNote(Protocol.packListen(on));

  /// For what is said again before long anyway.
  void _sendNote(Uint8List packet) {
    final InternetAddress? address = _serverAddress;
    if (address == null) return;
    try {
      _socket?.send(packet, address, _serverPort);
    } on SocketException {
      // A dead network is noticed elsewhere.
    }
  }

  bool _handleComputerSound(Datagram datagram) {
    if (datagram.data.isEmpty) return false;
    final int type = datagram.data[0];
    if (type != Protocol.speaker && type != Protocol.listening) return false;
    if (datagram.address != _serverAddress || _status != ConnectionStatus.streaming) return true;
    final dynamic parsed = Protocol.unpack(datagram.data);
    if (parsed == null) return true;
    if (_listenTimer == null) {
      // The request to stop got lost, or an earlier one is still being served.
      final DateTime now = DateTime.now();
      if (now.difference(_lastRefusal) > const Duration(seconds: 1)) {
        _lastRefusal = now;
        _sendListen(false);
      }
      return true;
    }
    ListenState state = ListenState.playing;
    if (type == Protocol.speaker) {
      _speaker.add(parsed['sequence'] as int, parsed['data'] as Uint8List);
    } else {
      state = switch (parsed['state'] as int) {
        Protocol.shareOn => ListenState.playing,
        Protocol.shareUnsupported => ListenState.unsupported,
        _ => ListenState.failed,
      };
    }
    if (state != _listen) setState(() => _listen = state);
    return true;
  }

  void _onMute() {
    setState(_mute.toggle);
    _sendMute();
  }

  void _onComputerMute(Uint8List data) {
    final dynamic parsed = Protocol.unpack(data);
    if (parsed == null) return;
    final bool before = _mute.on;
    if (_mute.hear(parsed['version'] as int, parsed['on'] as bool)) _sendMute();
    if (_mute.on != before) setState(() {});
  }

  void _onMicVolume(int percent) {
    setState(() => _micVolume = percent);
    _sendVolume();
  }

  void _sendVolume() => _sendNote(Protocol.packVolume(_micVolume));

  void _sendMute() => _sendNote(Protocol.packMute(_mute.version, _mute.on));

  Future<void> _stopReplaced() async {
    await _disconnectByUser();
    if (!mounted) return;
    setState(() {
      _status = ConnectionStatus.error;
      _errorMessage = Strings.tr('replaced');
    });
  }

  Future<Datagram?> _awaitResponse() {
    final Completer<Datagram?> completer = Completer<Datagram?>();
    _pendingResponse = completer;
    return completer.future.timeout(
      const Duration(seconds: 5),
      onTimeout: () {
        if (!completer.isCompleted) completer.complete(null);
        return null;
      },
    );
  }

  Future<void> _showPairingDialog(String pin) async {
    setState(() {
      _status = ConnectionStatus.pairing;
    });

    final bool? confirmed = await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (BuildContext context) => AlertDialog(
        title: Text(Strings.tr('pair_dialog_title')),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Text(Strings.tr('pair_dialog_body')),
            const SizedBox(height: 16),
            Text(
              pin,
              style: const TextStyle(
                fontSize: 48,
                fontWeight: FontWeight.bold,
                letterSpacing: 8,
                fontFamily: 'monospace',
              ),
            ),
          ],
        ),
        actions: <Widget>[
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(Strings.tr('cancel')),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(Strings.tr('confirm')),
          ),
        ],
      ),
    );

    if (confirmed != true) {
      // User cancelled pairing
      await _disconnect();
      setState(() {
        _status = ConnectionStatus.disconnected;
      });
      return;
    }

    // Send PAIR_RESP, echoing the PIN so the desktop can verify the user
    // really entered the same code on the phone.
    await _sendReliable(Protocol.packPairResponse(pin), _serverAddress!, _serverPort);

    final Datagram? ack = await _awaitResponse();
    if (ack == null) {
      _logDebug('PAIR_ACK wait timed out — no response from server');
    } else {
      final parsed = Protocol.unpack(ack.data);
      if (parsed != null && parsed['type'] == Protocol.pairAck) {
        await _saveCredentials(DeviceCredentials(
          deviceId: parsed['deviceId'] as Uint8List,
          authToken: parsed['authToken'] as Uint8List,
        ));
        _startStreaming();
        return;
      }
      _logDebug('PAIR_ACK response did not parse as expected: $parsed');
    }
    throw Exception(Strings.tr('pair_failed'));
  }

  // -------------------------------------------------------------- streaming

  Future<void> _startStreaming() async {
    _sequence = 0;
    _repeater.clear();
    _reconnectAttempt = 0;
    _reconnectTimer?.cancel();
    _reconnectTimer = null;
    _framer.clear();

    if (_opusEncoder == null) _logDebug('Opus encoder not available, falling back to PCM');

    if (_listenAgain && _listen == ListenState.off) _listen = ListenState.starting;
    final int attempt = _attempt;
    final int? captureBuffer = await minCaptureBufferBytes(Protocol.sampleRate);
    if (attempt != _attempt) return;
    _openMicrophone(captureBuffer).then((Stream<Uint8List> stream) {
      if (mounted) {
        _audioSubscription = stream.listen(_onCapture);
        setState(() {
          _status = ConnectionStatus.streaming;
        });
        unawaited(_rememberComputer());
        _lostAt = null;
        _link.start();
        _linkTimer?.cancel();
        _linkTimer = Timer.periodic(const Duration(seconds: 1), (_) {
          if (_status == ConnectionStatus.streaming && _link.isLost) {
            unawaited(_handleConnectionLost());
          }
        });
        _sendVolume();
        if (_listen != ListenState.off) {
          setState(() => _listen = ListenState.starting);
          unawaited(_startListening());
        }
      }
    }).catchError((Object error) {
      if (mounted) {
        setState(() {
          _status = ConnectionStatus.error;
          _errorMessage = error.toString();
        });
        _disconnect();
        if (!_userInitiatedDisconnect) {
          _scheduleReconnect();
        }
      }
    });
  }

  Future<Stream<Uint8List>> _openMicrophone(int? captureBuffer) => _recorder.startStream(
      RecordConfig(
        encoder: AudioEncoder.pcm16bits,
        sampleRate: Protocol.sampleRate,
        numChannels: Protocol.channels,
        // The computer removes the noise: a second filter, here, would only
        // take away more of the voice.
        noiseSuppress: false,
        // The default pauses for good as soon as anything else on the phone
        // makes a sound.
        audioInterruption: AudioInterruptionMode.none,
        streamBufferSize: captureBuffer,
        // Using the microphone of Bluetooth headphones puts them in call
        // mode, where music sounds like a phone line.
        androidConfig: AndroidRecordConfig(manageBluetooth: _listen == ListenState.off),
      ),
    );

  Future<void>? _reopening;

  /// Applies to a stream in progress what only counts when one starts. One at
  /// a time: quick taps would otherwise start two recordings.
  Future<void> _reopenMicrophone() async {
    final Future<void>? previous = _reopening;
    final Completer<void> done = Completer<void>();
    _reopening = done.future;
    await previous;
    final int attempt = _attempt;
    bool current() => mounted && attempt == _attempt && _status == ConnectionStatus.streaming;
    try {
      if (!current()) return;
      await _audioSubscription?.cancel();
      await _recorder.stop();
      final int? captureBuffer = await minCaptureBufferBytes(Protocol.sampleRate);
      if (!current()) return;
      final Stream<Uint8List> stream = await _openMicrophone(captureBuffer);
      if (current()) {
        _audioSubscription = stream.listen(_onCapture);
      } else {
        await _recorder.stop();
      }
    } catch (error) {
      _logDebug('Could not reopen the microphone: $error');
      if (current()) unawaited(_handleConnectionLost());
    } finally {
      done.complete();
    }
  }

  /// Silence of the same length while muted: the stream keeps flowing, so
  /// neither side takes it for a lost connection.
  void _onCapture(Uint8List chunk) {
    final Uint8List audio =
        _mute.on ? Uint8List(chunk.length) : MicGain.apply(chunk, _micVolume);
    _opusEncoder != null ? _onAudioChunkOpus(audio) : _onAudioChunk(audio);
  }

  void _onAudioChunkOpus(Uint8List pcmChunk) {
    final RawDatagramSocket? socket = _socket;
    final InternetAddress? address = _serverAddress;
    final SimpleOpusEncoder? encoder = _opusEncoder;
    if (socket == null || address == null || encoder == null) return;

    _link.onAudio();
    _level.value = _vuTracker.add(pcmChunk);

    final int maxFrameBytes = Protocol.maxFrameBytesFor(_bitrate);
    final List<Uint8List> frames = _framer.addChunk(
      pcmChunk,
      (Int16List frame) => encoder.encode(input: frame, maxOutputSizeBytes: maxFrameBytes),
    );
    for (final Uint8List frame in frames) {
      try {
        for (final Uint8List packet in _repeater.add(Protocol.packAudioOpus(_sequence, frame))) {
          socket.send(packet, address, _serverPort);
        }
        _sequence = (_sequence + 1) & 0xFFFFFFFF;
      } on SocketException {
        // Network lost — trigger reconnect. Codec errors must NOT take this
        // path: they're transient and the socket is still healthy.
        if (!_userInitiatedDisconnect && _status == ConnectionStatus.streaming) {
          _handleConnectionLost();
        }
        return;
      }
    }
  }

  void _onAudioChunk(Uint8List chunk) {
    final RawDatagramSocket? socket = _socket;
    final InternetAddress? address = _serverAddress;
    if (socket == null || address == null) return;

    _link.onAudio();
    _level.value = _vuTracker.add(chunk);

    try {
      socket.send(Protocol.packAudio(_sequence, chunk), address, _serverPort);
      _sequence = (_sequence + 1) & 0xFFFFFFFF;
    } on SocketException {
      // Socket error (e.g., network lost) — trigger reconnect
      if (!_userInitiatedDisconnect && _status == ConnectionStatus.streaming) {
        _handleConnectionLost();
      }
    }
  }

  // ------------------------------------------------------------- reconnect

  Future<void> _handleConnectionLost() async {
    _lostAt = DateTime.now();
    // Right away, so that nothing else reports the same loss meanwhile.
    setState(() => _status = ConnectionStatus.reconnecting);
    await _disconnect();
    if (!_userInitiatedDisconnect) {
      _scheduleReconnect();
    }
  }

  void _scheduleReconnect() {
    final DateTime? lostAt = _lostAt;
    final bool giveUp = lostAt != null
        ? DateTime.now().difference(lostAt) > _keepLookingFor
        : _reconnectAttempt >= _maxReconnectAttempts;
    if (giveUp) {
      setState(() {
        _status = ConnectionStatus.error;
        _errorMessage = Strings.tr('reconnect_gave_up');
      });
      unawaited(_letSleep());
      return;
    }

    _reconnectAttempt++;
    // Clamped before shifting: a long outage takes hundreds of attempts.
    final Duration delay = _baseReconnectDelay * (1 << (_reconnectAttempt - 1).clamp(0, 5));
    final Duration maxDelay = lostAt != null ? _maxLostDelay : const Duration(seconds: 30);
    final Duration cappedDelay = delay > maxDelay ? maxDelay : delay;

    setState(() {
      _status = ConnectionStatus.reconnecting;
      _errorMessage = lostAt != null
          ? Strings.tr('reconnecting_lost')
          : Strings.tr('reconnecting_attempt', <String, Object?>{
              'attempt': _reconnectAttempt,
              'max': _maxReconnectAttempts,
            });
    });

    _reconnectTimer?.cancel();
    _reconnectTimer = Timer(cappedDelay, () {
      if (mounted && !_userInitiatedDisconnect) {
        final BonsoirService? computer = _foundDevices[_computerName];
        if (computer?.hostAddress != null) {
          _ipController.text = computer!.hostAddress!;
          _portController.text = computer.port.toString();
        }
        _connect();
      }
    });
  }

  /// Pure teardown: stop the recorder + socket and reset state. Does NOT touch
  /// [_userInitiatedDisconnect] or the reconnect timer — that's the caller's
  /// job, because this runs on both user-initiated disconnects and the
  /// internal reconnect path.
  Future<void> _disconnect() async {
    _linkTimer?.cancel();
    _linkTimer = null;
    _listenTimer?.cancel();
    _listenTimer = null;
    _speaker.stop();
    await _audioSubscription?.cancel();
    _audioSubscription = null;
    _framer.clear();
    _vuTracker.reset();
    if (mounted) _level.value = 0.0;

    if (await _recorder.isRecording()) {
      await _recorder.stop();
    }

    if (_socket != null && _serverAddress != null) {
      _socket!.send(Protocol.packBye(), _serverAddress!, _serverPort);
    }
    await _socketSubscription?.cancel();
    _socketSubscription = null;
    _socket?.close();
    _socket = null;
    _serverAddress = null;
    _pendingResponse = null;

    if (mounted) {
      setState(() {
        _status = ConnectionStatus.disconnected;
      });
    }
  }

  /// Disconnect because the user asked: block auto-reconnect.
  Future<void> _disconnectByUser() async {
    _userInitiatedDisconnect = true;
    _mute.reset();
    _listen = ListenState.off;
    _attempt++;
    _reconnectTimer?.cancel();
    _reconnectTimer = null;
    _reconnectAttempt = 0;
    _lostAt = null;
    await _disconnect();
    await _letSleep();
    if (mounted) unawaited(_checkForUpdate());
  }

  // ------------------------------------------------------------------- view

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: Colors.transparent,
      appBar: AppBar(
        backgroundColor: Colors.transparent,
        title: const Text('OpenMic'),
        actions: <Widget>[
          if (_credentials != null)
            PopupMenuButton<String>(
              onSelected: (String value) {
                if (value == 'unpair') {
                  _showUnpairDialog();
                }
              },
              itemBuilder: (BuildContext context) => <PopupMenuEntry<String>>[
                PopupMenuItem<String>(
                  value: 'unpair',
                  child: Text(Strings.tr('unpair_menu')),
                ),
              ],
            ),
        ],
      ),
      body: ConnectionBody(
        foundDevices: _foundDevices.values,
        ipController: _ipController,
        portController: _portController,
        status: _status,
        errorMessage: _errorMessage,
        bitrate: _bitrate,
        level: _level,
        onConnectDiscovered: _connectToDiscovered,
        onConnectManual: _connectManually,
        muted: _mute.on,
        onMute: _onMute,
        autoConnect: _autoConnect,
        onAutoConnect: _onAutoConnect,
        onStop: _disconnectByUser,
        listen: _listen,
        onListen: _onListen,
        micVolume: _micVolume,
        onMicVolume: _onMicVolume,
        onMicVolumeEnd: _saveMicVolume,
        onBitrateChanged: _onBitrateChanged,
        updateReady: _updateLabel != null,
        updateLabel: _updateLabel ??
            (_version == null ? null : Strings.tr(_checking ? 'update_checking' : 'update_check')),
        versionNote:
            _version == null ? null : Strings.tr(_versionNote, <String, Object?>{'version': _version}),
        onUpdate: _updating || _checking
            ? null
            : _updateLabel != null
                ? _update
                : () => _checkForUpdate(byHand: true),
      ),
    );
  }

  Future<void> _showUnpairDialog() async {
    final bool? confirmed = await showDialog<bool>(
      context: context,
      builder: (BuildContext context) => AlertDialog(
        title: Text(Strings.tr('unpair_title')),
        content: Text(Strings.tr('unpair_body')),
        actions: <Widget>[
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(Strings.tr('cancel')),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(Strings.tr('unpair_title')),
          ),
        ],
      ),
    );
    if (confirmed == true) {
      await _credentialsStore.clear();
      if (!mounted) return;
      setState(() => _credentials = null);
    }
  }
}
