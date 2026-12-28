import 'package:bonsoir/bonsoir.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:openmic_mobile/l10n/strings.dart';
import 'package:openmic_mobile/models/connection_status.dart';
import 'package:openmic_mobile/models/listen_state.dart';
import 'package:openmic_mobile/ui/connection_body.dart';

void main() {
  setUp(() => Strings.setLanguage('en'));

  Future<List<String>> show(
    WidgetTester tester,
    ConnectionStatus status, {
    String? error,
    bool muted = false,
    Iterable<BonsoirService> devices = const <BonsoirService>[],
    bool updateReady = true,
    String? updateLabel,
    String? versionNote,
    ListenState listen = ListenState.off,
    bool updating = false,
  }) async {
    final List<String> events = <String>[];
    await tester.pumpWidget(MaterialApp(
      home: Scaffold(
        body: ConnectionBody(
          foundDevices: devices,
          ipController: TextEditingController(text: '192.168.0.10'),
          portController: TextEditingController(text: '45820'),
          status: status,
          errorMessage: error,
          bitrate: 24000,
          level: ValueNotifier<double>(0.5),
          onConnectDiscovered: (BonsoirService service) => events.add(service.name),
          onConnectManual: () => events.add('manual'),
          muted: muted,
          onMute: () => events.add('mute'),
          onStop: () => events.add('stop'),
          micVolume: 100,
          onMicVolume: (int value) => events.add('volume $value'),
          onMicVolumeEnd: (int value) => events.add('save $value'),
          onBitrateChanged: (int value) => events.add('$value'),
          updateReady: updateReady,
          updateLabel: updateLabel,
          versionNote: versionNote,
          listen: listen,
          onListen: (bool on) => events.add('listen $on'),
          autoConnect: true,
          onAutoConnect: (bool on) => events.add('auto $on'),
          onUpdate: updating ? null : () => events.add('update'),
        ),
      ),
    ));
    return events;
  }

  testWidgets('streaming shows only the status and a way to stop', (WidgetTester tester) async {
    final List<String> events = await show(tester, ConnectionStatus.streaming);
    expect(find.text('192.168.0.10'), findsOneWidget);
    expect(find.text(Strings.tr('or_manual')), findsNothing);
    await tester.tap(find.text(Strings.tr('disconnect')));
    expect(events, <String>['stop']);
  });

  testWidgets('the microphone can be muted and says so', (WidgetTester tester) async {
    List<String> events = await show(tester, ConnectionStatus.streaming);
    await tester.tap(find.text(Strings.tr('mute')));
    expect(events, <String>['mute']);

    events = await show(tester, ConnectionStatus.streaming, muted: true);
    expect(find.text(Strings.tr('status_muted')), findsOneWidget);
    expect(find.text(Strings.tr('status_streaming')), findsNothing);
    await tester.tap(find.text(Strings.tr('unmute')));
    expect(events, <String>['mute']);
  });

  testWidgets('the microphone volume goes up to 200% while on air', (WidgetTester tester) async {
    final List<String> events = await show(tester, ConnectionStatus.streaming);
    expect(find.text('100%'), findsOneWidget);
    await tester.drag(find.byType(Slider), const Offset(1000, 0));
    expect(events, contains('volume 200'));
    expect(events.last, startsWith('save '));
  });

  testWidgets('the computer can be heard while on air, and why not is said', (WidgetTester tester) async {
    List<String> events = await show(tester, ConnectionStatus.streaming, listen: ListenState.off);
    await tester.tap(find.text(Strings.tr('listen')));
    expect(events, <String>['listen true']);

    events = await show(tester, ConnectionStatus.streaming, listen: ListenState.outdated);
    expect(find.text(Strings.tr('listen_outdated')), findsOneWidget);
    await tester.tap(find.text(Strings.tr('listen')));
    expect(events, <String>['listen false']);

    await show(tester, ConnectionStatus.disconnected, listen: ListenState.off);
    expect(find.text(Strings.tr('listen')), findsNothing);
  });

  testWidgets('a reconnect in progress can be cancelled', (WidgetTester tester) async {
    final List<String> events = await show(tester, ConnectionStatus.reconnecting);
    await tester.tap(find.text(Strings.tr('cancel')));
    expect(events, <String>['stop']);
  });

  testWidgets('tapping a found computer connects to it', (WidgetTester tester) async {
    final BonsoirService service =
        BonsoirService(name: 'OpenMic on studio', type: '_openmic._udp', port: 45820);
    final List<String> events = await show(
      tester,
      ConnectionStatus.disconnected,
      devices: <BonsoirService>[service],
    );
    await tester.tap(find.text('studio'));
    expect(events, <String>['OpenMic on studio']);
  });

  testWidgets('connecting by itself can be turned off', (WidgetTester tester) async {
    final List<String> events = await show(tester, ConnectionStatus.disconnected);
    await tester.ensureVisible(find.text(Strings.tr('auto_connect')));
    await tester.tap(find.text(Strings.tr('auto_connect')));
    expect(events, <String>['auto false']);
  });

  testWidgets('the keyboard can connect to a typed address', (WidgetTester tester) async {
    final List<String> events = await show(tester, ConnectionStatus.disconnected);
    await tester.tap(find.text(Strings.tr('or_manual')));
    await tester.pumpAndSettle();
    for (final Finder field in <Finder>[find.byType(TextField).first, find.byType(TextField).last]) {
      await tester.tap(field);
      await tester.testTextInput.receiveAction(TextInputAction.go);
    }
    expect(events, <String>['manual', 'manual']);
  });

  testWidgets('an update is offered between calls, and only started once', (WidgetTester tester) async {
    List<String> events = await show(tester, ConnectionStatus.disconnected, updateLabel: 'Update');
    await tester.tap(find.text('Update'));
    expect(events, <String>['update']);

    events = await show(tester, ConnectionStatus.disconnected, updateLabel: '40%', updating: true);
    await tester.tap(find.text('40%'));
    expect(events, isEmpty);

    await show(tester, ConnectionStatus.streaming, updateLabel: 'Update');
    expect(find.text('Update'), findsNothing);
  });

  testWidgets('the latest version still offers to check, and says it is the latest', (WidgetTester tester) async {
    final String latest = Strings.tr('update_none', <String, Object?>{'version': 103});
    final List<String> events = await show(
      tester,
      ConnectionStatus.disconnected,
      updateReady: false,
      updateLabel: Strings.tr('update_check'),
      versionNote: latest,
    );
    expect(latest, contains('103'));
    expect(find.text(latest), findsOneWidget);
    await tester.tap(find.text(Strings.tr('update_check')));
    expect(events, <String>['update']);
  });

  testWidgets('an error says why and still offers to connect', (WidgetTester tester) async {
    await show(tester, ConnectionStatus.error, error: 'no reply');
    expect(find.text('no reply'), findsOneWidget);
    expect(find.text(Strings.tr('or_manual')), findsOneWidget);
  });
}
