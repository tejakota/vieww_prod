// Market Watch's data and schedule, the Flutter side.
//
// The same generator, tick rule, row choice and schedule as
// vieww_base/examples/market-watch/src/lib.rs and compare/valdi's
// MarketWatch.tsx. test/market_watch_test.dart checks the rows against the
// same values the Rust test checks Valdi's against.

import 'dart:math' as math;
import 'dart:ui' show Color;

import 'package:flutter/foundation.dart';

const double rowH = 80;
const int points = 32;
const int liveRows = 3;
const double scrollStep = 8;
const int phaseSeconds = 8;
const int thermalSeconds = 60;

const List<Color> _palette = [
  Color(0xFF5D78F6),
  Color(0xFFEF6C60),
  Color(0xFFF6AA3C),
  Color(0xFF40B496),
  Color(0xFFA060E6),
];

/// One ticker. [hist] is replaced, never mutated, on a tick, so the sparkline
/// painter answers "did I change" with an identity check.
class Quote {
  const Quote(this.symbol, this.name, this.hue, this.hist);
  final String symbol;
  final String name;
  final Color hue;
  final List<double> hist;

  double get price => hist.last;
  double get change => (price - hist.first) / hist.first * 100;
}

/// The LCG all three apps use, in 32-bit arithmetic.
class Lcg {
  int _s = 0x9e3779b9;
  double next01() {
    _s = (_s * 1664525 + 1013904223) & 0xFFFFFFFF;
    return (_s % 10000) / 10000;
  }
}

Quote makeQuote(int i, Lcg rng) {
  const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ';
  var p = 20 + rng.next01() * 400;
  final hist = List<double>.generate(
    points,
    (_) => p *= 1 + (rng.next01() - 0.48) * 0.04,
    growable: false,
  );
  final symbol = [
    for (var k = 0; k < 4; k++) letters[(i * 7 + k * 11 + i ~/ 26) % 26],
  ].join();
  return Quote(
    symbol,
    'Company ${i.toString().padLeft(4, '0')} Holdings',
    _palette[i % _palette.length],
    hist,
  );
}

/// Reverse the last move, 6% up or 5% down; [index] staggers the size.
Quote tickQuote(Quote q, int index) {
  final h = q.hist;
  final n = h.length;
  final rose = h[n - 1] >= h[n - 2];
  final last = h[n - 1];
  final size = 1 + (index % 3) * 0.01;
  final next = List<double>.filled(n, 0);
  for (var i = 1; i < n; i++) {
    next[i - 1] = h[i];
  }
  next[n - 1] = rose ? last * (0.95 / size) : last * (1.06 * size);
  return Quote(q.symbol, q.name, q.hue, next);
}

/// Everything the screen reads. Each row listens to its own quote, so a price
/// change rebuilds that row's live half and nothing else, as in vieww.
class Model {
  final ValueNotifier<List<ValueNotifier<Quote>>> quotes = ValueNotifier(const []);
  final ValueNotifier<double> total = ValueNotifier(0);
  double offset = 0;
  int _ticks = 0;

  int get rows => quotes.value.length;

  void load(int rows) {
    final rng = Lcg();
    final next = List.generate(
      rows,
      (i) => ValueNotifier(makeQuote(i, rng)),
      growable: false,
    );
    offset = 0;
    _ticks = 0;
    total.value = next.fold(0, (s, q) => s + q.value.price);
    quotes.value = next;
  }

  /// First visible row and one past the last.
  (int, int) visible(double viewport) {
    final first = math.max(0, (offset / rowH).floor());
    return (first, math.min(first + (viewport / rowH).ceil() + 1, rows));
  }

  void tick(Iterable<int> which) {
    final list = quotes.value;
    if (list.isEmpty) return;
    var delta = 0.0;
    for (final raw in which) {
      final i = raw % list.length;
      final before = list[i].value.price;
      final next = tickQuote(list[i].value, i);
      list[i].value = next;
      delta += next.price - before;
    }
    _ticks++;
    total.value += delta;
  }

  void tickLive(double viewport) {
    final first = visible(viewport).$1;
    final k = _ticks * liveRows;
    tick([for (var j = 0; j < liveRows; j++) first + 1 + (k + j * 3) % 9]);
  }

  void tickStorm(double viewport) {
    final (a, b) = visible(viewport);
    tick([for (var i = a; i < b; i++) i]);
  }

  void scrollBy(double px) {
    final max = math.max(0.0, rows * rowH - 1);
    offset = (offset + px).clamp(0.0, max);
  }
}

enum Load { load, idle, tick, jump, scroll, live, storm }

class Phase {
  const Phase(this.name, this.load, this.seconds, [this.rows = 0]);
  final String name;
  final Load load;
  final int seconds;
  final int rows;

  bool get continuous => load == Load.scroll || load == Load.live || load == Load.storm;
}

/// Mirrors `market_watch::schedule`. These names are the protocol.
List<Phase> schedule({required bool thermal}) => [
      for (final rows in const [2000, 20000]) ...[
        Phase('load${rows ~/ 1000}k', Load.load, 2, rows),
        Phase('idle${rows ~/ 1000}k', Load.idle, 2),
        Phase('tick${rows ~/ 1000}k', Load.tick, 1),
        Phase('jump${rows ~/ 1000}k', Load.jump, 1),
        Phase('scroll${rows ~/ 1000}k', Load.scroll, phaseSeconds),
        Phase('live${rows ~/ 1000}k', Load.live, phaseSeconds),
        Phase('storm${rows ~/ 1000}k', Load.storm, phaseSeconds),
      ],
      if (thermal) ...const [
        Phase('load2k-thermal', Load.load, 2, 2000),
        Phase('thermal', Load.live, thermalSeconds),
      ],
    ];

/// Median, p95, p99 and max.
List<double> summary(List<double> samples) {
  if (samples.isEmpty) return const [0, 0, 0, 0];
  final v = [...samples]..sort();
  double at(double p) => v[((v.length - 1) * p).round()];
  return [at(0.5), at(0.95), at(0.99), v.last];
}
