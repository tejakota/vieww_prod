// Market Watch on a phone, the Flutter side: plays the comparison schedule and
// narrates it as `__MW__ {json}` lines (logcat tag `flutter`), the protocol
// device-farm/run-android.sh, firebase/to_farm.py and compare_report.py read.
//
// Pacing: a continuous phase holds a `Ticker` and applies one change per frame
// in its callback, which Flutter runs before that frame builds — the same
// place vieww's `before_frame` is.
//
// Numbers: the engine's own `FrameTiming`. A frame's work is its build on the
// UI thread plus its raster on the raster thread; both are printed alone too,
// because the two threads overlap and either can be the one that is late.
// Timings arrive up to a second after the frame, so a phase's `stats` line is
// printed a little after the phase ends, and a frame is filed under the phase
// it was built in by its frame number.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' show FramePhase, FrameTiming;

import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'model.dart';
import 'screen.dart';

void main(List<String> args) {
  WidgetsFlutterBinding.ensureInitialized();
  final launch = {
    for (final a in args)
      if (a.contains('=')) a.substring(0, a.indexOf('=')): a.substring(a.indexOf('=') + 1),
  };
  final run = Run(launch);
  runApp(MarketWatch(model: run.model, controller: run.controller));
  run.begin();
}

class _Samples {
  final List<double> work = [];
  final List<double> build = [];
  final List<double> raster = [];
  final List<double> interval = [];
  int? lastFinish;
  int? ticksAtStart;
  int? ticksAtEnd;
  int? rssAtEnd;
}

class Run {
  Run(this.launch);

  /// What MainActivity.kt passed: `loop` on a Test Lab launch, the phone's
  /// name, and when the process started.
  final Map<String, String> launch;
  final Model model = Model();
  final ScrollController controller = ScrollController();
  final Stopwatch _clock = Stopwatch()..start();

  late final List<Phase> _phases;
  late final Ticker _ticker = Ticker((_) => _frame());
  final Map<int, int> _frameOf = {};
  final Map<int, _Samples> _samples = {};
  int _current = -1;
  bool _sawFrame = false;
  double _budget = 16.67;

  double get _t => _clock.elapsedMicroseconds / 1000;

  void _emit(Map<String, Object?> event) {
    // One print, one logcat entry. ignore: avoid_print
    print('__MW__ ${jsonEncode({'fw': 'flutter', ...event})}');
  }

  void begin() {
    SchedulerBinding.instance.addPersistentFrameCallback((_) {
      _frameOf[_frameNumber] = _current;
    });
    SchedulerBinding.instance.addTimingsCallback(_timings);
    // The same 1.5 s settle as the other two, then the clock starts.
    Timer(const Duration(milliseconds: 300), _describe);
    Timer(const Duration(milliseconds: 1500), _advance);
  }

  int get _frameNumber => SchedulerBinding.instance.platformDispatcher.frameData.frameNumber;

  /// The launch's facts. After the first frame, so that reading them is not in
  /// the cold start.
  void _describe() {
    final hz = WidgetsBinding.instance.platformDispatcher.views.first.display.refreshRate;
    if (hz > 1) _budget = 1000 / hz;
    _phases = schedule(thermal: _prop('debug.mw.thermal') != '0');
    if (launch.containsKey('loop')) {
      _emit({
        'ev': 'device',
        'scenario': int.tryParse(launch['loop']!) ?? 0,
        'model': launch['model'],
        'android': launch['android'],
        'soc': launch['soc'],
      });
    }
    _emit({'ev': 'start', 'path': 'flutter', 'phases': _phases.length, 'hz': hz});
  }

  static String _prop(String name) {
    try {
      return (Process.runSync('/system/bin/getprop', [name]).stdout as String).trim();
    } on Object {
      return '';
    }
  }

  void _advance() {
    final ended = _current;
    if (ended >= 0) {
      _samples[ended]!
        ..ticksAtEnd = _cpuTicks()
        ..rssAtEnd = _statusKb('VmRSS:');
      if (_ticker.isActive) _ticker.stop();
      Timer(const Duration(milliseconds: 1400), () => _flush(ended));
    }
    if (ended + 1 >= _phases.length) {
      final end = _t;
      _current = _phases.length; // frames from here on belong to no phase
      Timer(const Duration(milliseconds: 1700), () => _finish(end));
      return;
    }
    _current = ended + 1;
    final p = _phases[_current];
    _samples[_current] = _Samples()..ticksAtStart = _cpuTicks();
    _emit({'ev': 'phase', 'phase': p.name, 't': _round(_t)});
    _enter(p);
    if (p.continuous) _ticker.start();
    Timer(Duration(seconds: p.seconds), _advance);
  }

  double get _viewport => controller.hasClients ? controller.position.viewportDimension : 600;

  void _enter(Phase p) {
    switch (p.load) {
      case Load.load:
        model.load(p.rows);
        if (controller.hasClients) controller.jumpTo(0);
      case Load.tick:
        model.tickLive(_viewport);
      case Load.jump:
        _scroll(4000);
      default:
        break;
    }
  }

  void _scroll(double px) {
    model.scrollBy(px);
    controller.jumpTo(model.offset);
  }

  void _frame() {
    if (_current < 0 || _current >= _phases.length) return;
    switch (_phases[_current].load) {
      case Load.scroll:
        _scroll(scrollStep);
      case Load.live:
        _scroll(scrollStep);
        model.tickLive(_viewport);
      case Load.storm:
        model.tickStorm(_viewport);
      default:
        break;
    }
  }

  void _timings(List<FrameTiming> timings) {
    for (final f in timings) {
      if (!_sawFrame) {
        _sawFrame = true;
        // Both are CLOCK_MONOTONIC: the engine's frame clock and Android's
        // `Process.getStartUptimeMillis`.
        final started = int.tryParse(launch['started'] ?? '');
        final done = f.timestampInMicroseconds(FramePhase.rasterFinish) / 1000;
        _emit({
          'ev': 'first_frame',
          'since_process_ms': started == null ? null : _round(done - started),
          't': _round(_t),
        });
      }
      final s = _samples[_frameOf.remove(f.frameNumber)];
      if (s == null) continue;
      final build = f.buildDuration.inMicroseconds / 1000;
      final raster = f.rasterDuration.inMicroseconds / 1000;
      s.build.add(build);
      s.raster.add(raster);
      s.work.add(build + raster);
      final finish = f.timestampInMicroseconds(FramePhase.rasterFinish);
      if (s.lastFinish != null) s.interval.add((finish - s.lastFinish!) / 1000);
      s.lastFinish = finish;
    }
  }

  void _flush(int i) {
    final s = _samples.remove(i)!;
    final name = _phases[i].name;
    List<double> four(List<double> v) => summary(v).map(_round).toList();
    _emit({
      'ev': 'stats',
      'phase': name,
      'frames': s.work.length,
      'work_ms': four(s.work),
      'build_ms': four(s.build),
      'raster_ms': four(s.raster),
      'interval_ms': four(s.interval),
      'jank': s.interval.where((v) => v > _budget * 1.5).length,
      'budget_ms': _round(_budget),
      't': _round(_t),
    });
    final a = s.ticksAtStart, b = s.ticksAtEnd;
    _emit({
      'ev': 'proc',
      'phase': name,
      'cpu_ticks': a == null || b == null ? null : b - a,
      'rss_kb': s.rssAtEnd,
      't': _round(_t),
    });
  }

  void _finish(double end) {
    _emit({'ev': 'mem', 'pss_kb': _pssKb(), 'rss_kb': _statusKb('VmRSS:'), 't': _round(_t)});
    // `end` is when the last phase ended; `t` is later, once its timings
    // had arrived.
    _emit({'ev': 'done', 'end': _round(end), 't': _round(_t)});
    if (!launch.containsKey('loop')) return;
    // Test Lab takes `Activity.finish()` as the end of the test.
    SystemNavigator.pop();
    Timer(const Duration(seconds: 3), () => exit(0));
  }

  static double _round(double v) => double.parse(v.toStringAsFixed(3));

  static String? _read(String path) {
    try {
      return File(path).readAsStringSync();
    } on Object {
      return null;
    }
  }

  static int? _cpuTicks() {
    final stat = _read('/proc/self/stat');
    if (stat == null) return null;
    final f = stat.substring(stat.lastIndexOf(') ') + 2).split(' ');
    return int.parse(f[11]) + int.parse(f[12]);
  }

  static int? _kb(String? text, String key) {
    for (final line in (text ?? '').split('\n')) {
      if (line.startsWith(key)) return int.tryParse(line.split(RegExp(r'\s+'))[1]);
    }
    return null;
  }

  static int? _statusKb(String key) => _kb(_read('/proc/self/status'), key);
  static int? _pssKb() => _kb(_read('/proc/self/smaps_rollup'), 'Pss:');
}
