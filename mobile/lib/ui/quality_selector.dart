import 'package:flutter/material.dart';

import '../l10n/strings.dart';
import '../protocol.dart';

/// Picks the Opus bitrate used for streaming.
///
/// Lower settings survive a congested network; higher ones sound noticeably
/// better when the WiFi can carry them.
class QualitySelector extends StatelessWidget {
  const QualitySelector({
    super.key,
    required this.bitrate,
    required this.onChanged,
  });

  final int bitrate;
  final ValueChanged<int> onChanged;

  static const Map<int, String> _labelKeys = <int, String>{
    16000: 'quality_low',
    24000: 'quality_normal',
    48000: 'quality_high',
  };

  static String labelFor(int value) => Strings.tr(_labelKeys[value] ?? 'quality_normal');

  /// Nearest offered preset. A stored value from another build (or a hand
  /// edited preference) must still match one of the options, or none of them
  /// would show as selected.
  static int snapToPreset(int value) {
    int best = Protocol.opusBitratePresets.first;
    for (final int preset in Protocol.opusBitratePresets) {
      if ((preset - value).abs() < (best - value).abs()) best = preset;
    }
    return best;
  }

  @override
  Widget build(BuildContext context) {
    final ThemeData theme = Theme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Text(Strings.tr('quality_title'), style: theme.textTheme.titleSmall),
        const SizedBox(height: 8),
        SegmentedButton<int>(
          showSelectedIcon: false,
          segments: <ButtonSegment<int>>[
            for (final int preset in Protocol.opusBitratePresets)
              ButtonSegment<int>(value: preset, label: Text(labelFor(preset))),
          ],
          selected: <int>{bitrate},
          onSelectionChanged: (Set<int> selection) => onChanged(selection.first),
        ),
        const SizedBox(height: 8),
        Text(
          Strings.tr('quality_hint'),
          style: theme.textTheme.bodySmall?.copyWith(
            color: theme.colorScheme.onSurfaceVariant,
          ),
        ),
      ],
    );
  }
}
