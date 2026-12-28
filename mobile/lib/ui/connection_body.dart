import 'package:bonsoir/bonsoir.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../l10n/strings.dart';
import '../models/connection_status.dart';
import '../models/listen_state.dart';
import 'mic_volume.dart';
import 'quality_selector.dart';
import 'status_hero.dart';

/// The connection screen's layout, with no networking or audio state of its
/// own — everything it shows arrives as parameters and every interaction
/// leaves through a callback.
class ConnectionBody extends StatelessWidget {
  const ConnectionBody({
    super.key,
    required this.foundDevices,
    required this.ipController,
    required this.portController,
    required this.status,
    required this.errorMessage,
    required this.bitrate,
    required this.level,
    required this.onConnectDiscovered,
    required this.onConnectManual,
    required this.muted,
    required this.onMute,
    required this.onStop,
    required this.micVolume,
    required this.onMicVolume,
    required this.onMicVolumeEnd,
    required this.onBitrateChanged,
    required this.listen,
    required this.onListen,
    required this.autoConnect,
    required this.onAutoConnect,
    this.updateReady = false,
    this.updateLabel,
    this.versionNote,
    this.onUpdate,
  });

  final Iterable<BonsoirService> foundDevices;
  final TextEditingController ipController;
  final TextEditingController portController;
  final ConnectionStatus status;
  final String? errorMessage;
  final int bitrate;
  final ValueListenable<double> level;
  final ValueChanged<BonsoirService> onConnectDiscovered;
  final VoidCallback onConnectManual;
  final bool muted;
  final VoidCallback onMute;
  final VoidCallback onStop;
  final int micVolume;
  final ValueChanged<int> onMicVolume;
  final ValueChanged<int> onMicVolumeEnd;
  final ValueChanged<int> onBitrateChanged;

  final ListenState listen;
  final ValueChanged<bool> onListen;

  /// Whether to connect to the last computer when the app opens.
  final bool autoConnect;
  final ValueChanged<bool> onAutoConnect;

  /// Whether there is a newer version, which makes the button stand out.
  final bool updateReady;

  /// What the update button says; null hides it.
  final String? updateLabel;

  /// The installed version, and whether it is the latest.
  final String? versionNote;

  /// Null while checking, downloading or installing.
  final VoidCallback? onUpdate;

  bool get _canConnect =>
      status == ConnectionStatus.disconnected || status == ConnectionStatus.error;

  /// The desktop advertises itself as "OpenMic on" plus its hostname.
  static String displayName(String serviceName) =>
      serviceName.replaceFirst(RegExp(r'^OpenMic on '), '');

  String get _computer {
    final String address = ipController.text.trim();
    for (final BonsoirService service in foundDevices) {
      if (service.hostAddress == address) return displayName(service.name);
    }
    return address;
  }

  @override
  Widget build(BuildContext context) {
    return SafeArea(
      child: SingleChildScrollView(
        padding: const EdgeInsets.fromLTRB(20, 8, 20, 24),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            StatusHero(
              status: status,
              computer: _computer,
              errorMessage: errorMessage,
              level: level,
              muted: muted,
              onMute: onMute,
              onStop: onStop,
            ),
            if (status == ConnectionStatus.streaming) ...<Widget>[
              const SizedBox(height: 28),
              _micVolume(),
              const SizedBox(height: 12),
              _listen(),
            ],
            if (_canConnect) ...<Widget>[
              if (updateLabel != null) ..._update(context),
              const SizedBox(height: 28),
              ..._computers(context),
              const SizedBox(height: 8),
              _manualEntry(),
              const SizedBox(height: 20),
              _micVolume(),
              const SizedBox(height: 12),
              QualitySelector(bitrate: bitrate, onChanged: onBitrateChanged),
              const SizedBox(height: 12),
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(Strings.tr('auto_connect')),
                subtitle: Text(Strings.tr('auto_connect_hint')),
                value: autoConnect,
                onChanged: onAutoConnect,
              ),
            ],
          ],
        ),
      ),
    );
  }

  Widget _listen() {
    return SwitchListTile(
      contentPadding: EdgeInsets.zero,
      secondary: const Icon(Icons.headphones),
      title: Text(Strings.tr('listen')),
      subtitle: Text(Strings.tr(switch (listen) {
        ListenState.off => 'listen_hint',
        ListenState.starting => 'status_connecting',
        ListenState.playing => 'listen_headphones',
        ListenState.failed => 'listen_failed',
        ListenState.unsupported => 'listen_unsupported',
        ListenState.outdated => 'listen_outdated',
      })),
      value: listen != ListenState.off,
      onChanged: onListen,
    );
  }

  List<Widget> _update(BuildContext context) {
    final ThemeData theme = Theme.of(context);
    const Icon icon = Icon(Icons.system_update);
    final Text label = Text(updateLabel!);
    return <Widget>[
      const SizedBox(height: 20),
      if (updateReady)
        FilledButton.tonalIcon(onPressed: onUpdate, icon: icon, label: label)
      else
        OutlinedButton.icon(onPressed: onUpdate, icon: icon, label: label),
      if (versionNote != null) ...<Widget>[
        const SizedBox(height: 4),
        Text(
          versionNote!,
          textAlign: TextAlign.center,
          style: theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.onSurfaceVariant),
        ),
      ],
    ];
  }

  Widget _micVolume() =>
      MicVolume(percent: micVolume, onChanged: onMicVolume, onChangeEnd: onMicVolumeEnd);

  List<Widget> _computers(BuildContext context) {
    final ThemeData theme = Theme.of(context);
    return <Widget>[
      Text(Strings.tr('found_computers'), style: theme.textTheme.titleSmall),
      const SizedBox(height: 8),
      if (foundDevices.isEmpty)
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Text(
            Strings.tr('searching'),
            style: theme.textTheme.bodyMedium?.copyWith(
              color: theme.colorScheme.onSurfaceVariant,
            ),
          ),
        ),
      for (final BonsoirService service in foundDevices)
        Card(
          margin: const EdgeInsets.only(bottom: 8),
          clipBehavior: Clip.antiAlias,
          child: ListTile(
            leading: const Icon(Icons.computer),
            title: Text(displayName(service.name)),
            subtitle: Text(service.hostAddress ?? ''),
            trailing: const Icon(Icons.chevron_right),
            onTap: () => onConnectDiscovered(service),
          ),
        ),
    ];
  }

  Widget _manualEntry() {
    return ExpansionTile(
      title: Text(Strings.tr('or_manual')),
      tilePadding: EdgeInsets.zero,
      childrenPadding: const EdgeInsets.only(top: 8, bottom: 8),
      shape: const Border(),
      children: <Widget>[
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Expanded(
              flex: 5,
              child: TextField(
                controller: ipController,
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                // The keyboard may cover the button below.
                textInputAction: TextInputAction.go,
                onSubmitted: (_) => onConnectManual(),
                decoration: InputDecoration(
                  border: const OutlineInputBorder(),
                  labelText: Strings.tr('computer_ip'),
                  hintText: '192.168.0.10',
                ),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              flex: 3,
              child: TextField(
                controller: portController,
                keyboardType: TextInputType.number,
                textInputAction: TextInputAction.go,
                onSubmitted: (_) => onConnectManual(),
                decoration: InputDecoration(
                  border: const OutlineInputBorder(),
                  labelText: Strings.tr('port'),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 12),
        SizedBox(
          width: double.infinity,
          child: FilledButton(onPressed: onConnectManual, child: Text(Strings.tr('connect'))),
        ),
      ],
    );
  }
}
