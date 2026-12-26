import 'dart:math';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:openmic_mobile/audio/playout_pacer.dart';

/// A phone that plays what it is given, by its own clock.
class FakePhone {
  FakePhone({this.speed = 1.0}) {
    pacer = PlayoutPacer(clock: () => Duration(microseconds: now));
  }

  final double speed;
  late final PlayoutPacer pacer;
  int now = 0;
  double _waiting = 0; // in samples per channel
  double _played = 0;
  int gaps = 0;

  double get waitingMs => _waiting / 48;

  void pass(double ms) {
    now += (ms * 1000).round();
    final double wanted = ms * 48 * speed;
    if (_waiting < wanted) gaps++;
    final double played = min(_waiting, wanted);
    _waiting -= played;
    _played += played;
  }

  void frame() {
    for (final Int16List pcm in pacer.add(Int16List(960 * 2))) {
      _waiting += pcm.length / 2;
    }
    pacer.onPlayed(_played.round());
  }
}

void main() {
  test('a steady network keeps a small reserve and never runs dry', () {
    final FakePhone phone = FakePhone();
    for (int i = 0; i < 3000; i++) {
      phone.frame();
      phone.pass(20);
    }
    expect(phone.gaps, 0);
    expect(phone.waitingMs, inInclusiveRange(20, 80));
  });

  for (final double speed in <double>[0.9995, 1.0005]) {
    test('a phone whose clock runs at $speed keeps up for an hour', () {
      final FakePhone phone = FakePhone(speed: speed);
      double most = 0;
      for (int i = 0; i < 50 * 3600; i++) {
        phone.frame();
        phone.pass(20);
        most = max(most, phone.waitingMs);
      }
      expect(phone.gaps, lessThan(60));
      expect(most, lessThan(160));
    });
  }

  test('a stall leaves no lasting delay, and is ridden out the next time', () {
    final FakePhone phone = FakePhone();
    void stall() {
      phone.pass(100);
      for (int i = 0; i < 5; i++) {
        phone.frame();
      }
    }

    for (int i = 0; i < 100; i++) {
      phone.frame();
      phone.pass(20);
    }
    for (int round = 0; round < 6; round++) {
      stall();
      for (int i = 0; i < 100; i++) {
        phone.pass(20);
        phone.frame();
      }
    }
    phone.gaps = 0;
    stall();
    expect(phone.gaps, 0);
    for (int i = 0; i < 6000; i++) {
      phone.pass(20);
      phone.frame();
    }
    expect(phone.waitingMs, lessThan(100));
  });

  test('very late sound is thrown away', () {
    final FakePhone phone = FakePhone();
    for (int i = 0; i < 100; i++) {
      phone.frame();
    }
    expect(phone.waitingMs, lessThan(340));
  });

  test('squeezing joins both neighbours', () {
    final Int16List mixed = PlayoutPacer.crossfade(
      Int16List.fromList(<int>[10, 20, 10, 20, 10, 20]),
      Int16List.fromList(<int>[30, 40, 30, 40, 30, 40]),
    );
    expect(mixed, <int>[10, 20, 20, 30, 30, 40]);
  });
}
