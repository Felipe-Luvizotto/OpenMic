import 'package:flutter/material.dart';

import '../l10n/strings.dart';

/// Says why a microphone app wants to install apps, before Android asks.
/// Returns whether the person agreed to go on.
Future<bool> explainUpdatePermission(BuildContext context, {required VoidCallback onSeeCode}) async {
  final bool? agreed = await showDialog<bool>(
    context: context,
    barrierDismissible: false,
    builder: (BuildContext context) => AlertDialog(
      icon: const Icon(Icons.system_update),
      title: Text(Strings.tr('permission_title'), textAlign: TextAlign.center),
      content: SingleChildScrollView(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Text(Strings.tr('permission_why')),
            const SizedBox(height: 12),
            Text(Strings.tr('permission_only')),
            const SizedBox(height: 12),
            Text(Strings.tr('permission_open_source')),
            TextButton.icon(
              style: TextButton.styleFrom(padding: EdgeInsets.zero),
              onPressed: onSeeCode,
              icon: const Icon(Icons.open_in_new),
              label: Text(Strings.tr('permission_see_code')),
            ),
          ],
        ),
      ),
      actions: <Widget>[
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: Text(Strings.tr('permission_later')),
        ),
        FilledButton(onPressed: () => Navigator.of(context).pop(true), child: const Text('OK')),
      ],
    ),
  );
  return agreed ?? false;
}
