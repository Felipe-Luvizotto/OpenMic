import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:openmic_mobile/update_check.dart';
import 'package:shared_preferences/shared_preferences.dart';

void main() {
  test('only a higher build number is an update', () {
    expect(isNewer('42\n', 41), isTrue);
    expect(isNewer('42', 42), isFalse);
    expect(isNewer('41', 42), isFalse);
  });

  test('local builds and unreadable answers are ignored', () {
    expect(isNewer('42', 1), isFalse);
    expect(isNewer('42', null), isFalse);
    expect(isNewer('<html>', 41), isFalse);
  });

  test('the permission is explained until there is an answer', () async {
    SharedPreferences.setMockInitialValues(<String, Object>{});
    expect(await isPermissionExplained(), isFalse);
    expect(await isPermissionExplained(), isFalse);
    await rememberPermissionExplained();
    expect(await isPermissionExplained(), isTrue);
  });

  test('an interrupted update goes on once, and only if recent', () async {
    SharedPreferences.setMockInitialValues(<String, Object>{});
    expect(await takeInterruptedUpdate(), isFalse);
    await rememberUpdateStarted();
    expect(await takeInterruptedUpdate(), isTrue);
    expect(await takeInterruptedUpdate(), isFalse);

    final int old = DateTime.now().subtract(const Duration(hours: 1)).millisecondsSinceEpoch;
    SharedPreferences.setMockInitialValues(<String, Object>{'update_started': old});
    expect(await takeInterruptedUpdate(), isFalse);
  });

  test('knows the latest version from no answer', () async {
    final HttpServer server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((HttpRequest request) {
      if (request.uri.path == '/missing') request.response.statusCode = HttpStatus.notFound;
      request.response.write(request.uri.path == '/page' ? '<html>' : '103\n');
      request.response.close();
    });
    final String address = 'http://127.0.0.1:${server.port}';
    expect(await updateAvailable(102, url: '$address/version.txt'), isTrue);
    expect(await updateAvailable(103, url: '$address/version.txt'), isFalse);
    expect(await updateAvailable(102, url: '$address/page'), isNull);
    expect(await updateAvailable(102, url: '$address/missing'), isNull);
    await server.close(force: true);
    expect(await updateAvailable(102, url: '$address/version.txt'), isNull);
  });

  group('downloading', () {
    late HttpServer server;
    late Directory folder;
    int promised = 0;

    setUp(() async {
      folder = await Directory.systemTemp.createTemp('openmic');
      server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      server.listen((HttpRequest request) async {
        if (request.uri.path != '/OpenMic.apk') {
          request.response.statusCode = HttpStatus.notFound;
          return request.response.close();
        }
        // By hand, to be able to stop before what was promised.
        final Socket socket = await request.response.detachSocket(writeHeaders: false);
        socket.write('HTTP/1.1 200 OK\r\nContent-Length: $promised\r\nConnection: close\r\n\r\n');
        socket.add(List<int>.filled(1000, 7));
        await socket.close();
      });
    });

    tearDown(() async {
      await server.close(force: true);
      await folder.delete(recursive: true);
    });

    Future<File> download(String name, [void Function(int)? onProgress]) => downloadUpdate(
          onProgress ?? (_) {},
          url: 'http://127.0.0.1:${server.port}/$name',
          folder: folder,
        );

    test('keeps the file and says how far it is', () async {
      promised = 1000;
      final List<int> progress = <int>[];
      final File file = await download('OpenMic.apk', progress.add);
      expect(await file.length(), 1000);
      expect(progress.last, 100);
    });

    test('half a file or no file is an error', () async {
      promised = 2000;
      await expectLater(download('OpenMic.apk'), throwsA(isA<HttpException>()));
      await expectLater(download('missing'), throwsA(isA<HttpException>()));
    });
  });
}
