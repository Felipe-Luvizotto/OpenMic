import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../l10n/strings.dart';
import '../models/connection_status.dart';

/// The microphone, what it is doing, and the one action that applies now.
class StatusHero extends StatelessWidget {
  const StatusHero({
    super.key,
    required this.status,
    required this.computer,
    required this.errorMessage,
    required this.level,
    required this.muted,
    required this.onMute,
    required this.onStop,
  });

  final ConnectionStatus status;

  /// Name or address of the computer being talked to.
  final String computer;
  final String? errorMessage;
  final ValueListenable<double> level;

  /// Whether silence is being sent instead of the microphone.
  final bool muted;
  final VoidCallback onMute;
  final VoidCallback onStop;

  bool get _streaming => status == ConnectionStatus.streaming;

  bool get _cancellable =>
      status == ConnectionStatus.connecting || status == ConnectionStatus.reconnecting;

  String get _title => Strings.tr(switch (status) {
        ConnectionStatus.disconnected => 'status_disconnected',
        ConnectionStatus.connecting => 'status_connecting',
        ConnectionStatus.pairing => 'status_pairing',
        ConnectionStatus.reconnecting => 'status_reconnecting',
        ConnectionStatus.streaming => muted ? 'status_muted' : 'status_streaming',
        ConnectionStatus.error => 'status_error',
      });

  String? get _detail => switch (status) {
        ConnectionStatus.disconnected => Strings.tr('status_disconnected_hint'),
        ConnectionStatus.streaming || ConnectionStatus.connecting => computer,
        ConnectionStatus.pairing => null,
        ConnectionStatus.reconnecting || ConnectionStatus.error => errorMessage,
      };

  @override
  Widget build(BuildContext context) {
    final ThemeData theme = Theme.of(context);
    final ColorScheme colors = theme.colorScheme;
    final bool failed = status == ConnectionStatus.error;
    final String? detail = _detail;
    return Column(
      children: <Widget>[
        MicIndicator(active: _streaming && !muted, muted: _streaming && muted, level: level),
        const SizedBox(height: 8),
        Semantics(
          liveRegion: true,
          child: Text(_title, style: theme.textTheme.headlineSmall, textAlign: TextAlign.center),
        ),
        if (detail != null && detail.isNotEmpty) ...<Widget>[
          const SizedBox(height: 4),
          Text(
            detail,
            textAlign: TextAlign.center,
            style: theme.textTheme.bodyMedium?.copyWith(
              color: failed ? colors.error : colors.onSurfaceVariant,
            ),
          ),
        ],
        if (_streaming || _cancellable) ...<Widget>[
          const SizedBox(height: 20),
          if (_streaming)
            Wrap(
              alignment: WrapAlignment.center,
              spacing: 12,
              runSpacing: 8,
              children: <Widget>[
                FilledButton.icon(
                  onPressed: onMute,
                  icon: Icon(muted ? Icons.mic : Icons.mic_off),
                  label: Text(Strings.tr(muted ? 'unmute' : 'mute')),
                ),
                OutlinedButton.icon(
                  onPressed: onStop,
                  icon: const Icon(Icons.stop),
                  label: Text(Strings.tr('disconnect')),
                ),
              ],
            )
          else
            OutlinedButton(onPressed: onStop, child: Text(Strings.tr('cancel'))),
        ],
      ],
    );
  }
}

/// Microphone whose halo grows with the input level.
class MicIndicator extends StatelessWidget {
  const MicIndicator({
    super.key,
    required this.active,
    required this.muted,
    required this.level,
  });

  final bool active;
  final bool muted;
  final ValueListenable<double> level;

  static const double _size = 168;
  static const double _core = 96;

  @override
  Widget build(BuildContext context) {
    final ColorScheme colors = Theme.of(context).colorScheme;
    return SizedBox.square(
      dimension: _size,
      child: Stack(
        alignment: Alignment.center,
        children: <Widget>[
          if (active)
            // Only this subtree repaints as the level moves.
            ValueListenableBuilder<double>(
              valueListenable: level,
              builder: (BuildContext context, double value, Widget? child) {
                final double size = _core + (_size - _core) * value.clamp(0.0, 1.0);
                return AnimatedContainer(
                  duration: const Duration(milliseconds: 60),
                  width: size,
                  height: size,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: colors.primary.withValues(alpha: 0.25),
                  ),
                );
              },
            ),
          Container(
            width: _core,
            height: _core,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: active ? colors.primary : colors.surfaceContainerHighest,
            ),
            child: Icon(
              muted ? Icons.mic_off : Icons.mic,
              size: 44,
              color: active ? colors.onPrimary : colors.onSurfaceVariant,
            ),
          ),
        ],
      ),
    );
  }
}
