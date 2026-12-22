import 'package:flutter/material.dart';

import '../audio/mic_gain.dart';
import '../l10n/strings.dart';

/// Slider for how loud the microphone is sent.
class MicVolume extends StatelessWidget {
  const MicVolume({
    super.key,
    required this.percent,
    required this.onChanged,
    required this.onChangeEnd,
  });

  final int percent;
  final ValueChanged<int> onChanged;

  /// The finger left the slider: the moment to save the value.
  final ValueChanged<int> onChangeEnd;

  @override
  Widget build(BuildContext context) {
    final ThemeData theme = Theme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Row(
          children: <Widget>[
            Expanded(child: Text(Strings.tr('mic_volume'), style: theme.textTheme.titleSmall)),
            Text('$percent%', style: theme.textTheme.titleSmall),
          ],
        ),
        Slider(
          value: percent.toDouble(),
          min: MicGain.minPercent.toDouble(),
          max: MicGain.maxPercent.toDouble(),
          divisions: (MicGain.maxPercent - MicGain.minPercent) ~/ MicGain.stepPercent,
          semanticFormatterCallback: (double value) => '${value.round()}%',
          onChanged: (double value) => onChanged(value.round()),
          onChangeEnd: (double value) => onChangeEnd(value.round()),
        ),
      ],
    );
  }
}
