import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:openmic_mobile/l10n/strings.dart';
import 'package:openmic_mobile/ui/update_permission_dialog.dart';

void main() {
  for (final String language in <String>['en', 'pt']) {
    testWidgets('explains before asking, and shows the code ($language)', (WidgetTester tester) async {
      Strings.setLanguage(language);
      addTearDown(() => Strings.setLanguage('en'));
      final List<Object> events = <Object>[];
      await tester.pumpWidget(MaterialApp(
        home: Builder(
          builder: (BuildContext context) => TextButton(
            onPressed: () async =>
                events.add(await explainUpdatePermission(context, onSeeCode: () => events.add('code'))),
            child: const Text('open'),
          ),
        ),
      ));

      await tester.tap(find.text('open'));
      await tester.pumpAndSettle();
      expect(find.text(Strings.tr('permission_why')), findsOneWidget);
      await tester.tap(find.text(Strings.tr('permission_see_code')));
      await tester.tap(find.text('OK'));
      await tester.pumpAndSettle();
      expect(events, <Object>['code', true]);

      await tester.tap(find.text('open'));
      await tester.pumpAndSettle();
      await tester.tap(find.text(Strings.tr('permission_later')));
      await tester.pumpAndSettle();
      expect(events.last, false);
    });
  }
}
