import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:marketwatch_flutter/model.dart';
import 'package:marketwatch_flutter/screen.dart';

void main() {
  // The values the Rust test holds Valdi's generator to
  // (`quotes_match_the_valdi_generator` in src/lib.rs).
  test('quotes match the other two apps', () {
    final rng = Lcg();
    final q = List.generate(2000, (i) => makeQuote(i, rng));
    for (final (i, symbol, price) in [
      (0, 'ALWH', 135.65),
      (1, 'HSDO', 268.20),
      (999, 'LWHS', 348.06),
      (1999, 'DOZK', 33.36),
    ]) {
      expect(q[i].symbol, symbol);
      expect(q[i].price, closeTo(price, 0.006));
    }
  });

  test('a tick reverses the last move and replaces the history', () {
    final q = makeQuote(7, Lcg());
    final next = tickQuote(q, 7);
    final rose = q.hist[31] >= q.hist[30];
    expect(identical(next.hist, q.hist), isFalse);
    expect(next.hist.sublist(0, 31), q.hist.sublist(1));
    expect(next.price, closeTo(q.price * (rose ? 0.95 / 1.01 : 1.06 * 1.01), 1e-9));
  });

  test('the schedule is the one the runner keeps', () {
    final s = schedule(thermal: true);
    expect(s.map((p) => '${p.name} ${p.seconds}').toList(), [
      for (final k in ['2k', '20k']) ...[
        'load$k 2', 'idle$k 2', 'tick$k 1', 'jump$k 1', //
        'scroll$k 8', 'live$k 8', 'storm$k 8',
      ],
      'load2k-thermal 2',
      'thermal 60',
    ]);
  });

  // 320 is the narrowest phone, 411 the widest common one: no row may
  // overflow (the test binding fails on an overflow), and all of a row's
  // parts are there. The picture is kept for a person to look at.
  for (final width in [320.0, 393.0, 411.0]) {
    testWidgets('the screen fits a ${width.round()} dp phone', (tester) async {
      await _loadRoboto(tester);
      tester.view.devicePixelRatio = 2;
      tester.view.physicalSize = Size(width * 2, 851 * 2);
      addTearDown(tester.view.reset);
      final model = Model()..load(2000);
      final controller = ScrollController();
      const key = ValueKey('shot');
      await tester.pumpWidget(
        RepaintBoundary(
          key: key,
          // A test draws every unnamed font as boxes; a phone's is Roboto.
          child: DefaultTextStyle(
            style: TextStyle(fontFamily: Platform.environment['MW_FONTS'] == null ? null : 'Roboto'),
            child: MarketWatch(model: model, controller: controller),
          ),
        ),
      );
      expect(find.text('ALWH'), findsOneWidget);
      expect(find.text('\$135.65'), findsOneWidget);
      expect(find.text('Company 0000 Holdings'), findsOneWidget);
      expect(find.text('2000 live tickers · virtualised'), findsOneWidget);

      final out = Platform.environment['MW_SHOTS'];
      if (out != null) {
        await tester.runAsync(() async {
          final boundary = tester.renderObject(find.byKey(key)) as RenderRepaintBoundary;
          final image = await boundary.toImage(pixelRatio: 2);
          final png = await image.toByteData(format: ui.ImageByteFormat.png);
          File('$out/flutter-${width.round()}.png').writeAsBytesSync(png!.buffer.asUint8List());
        });
      }

      // A tick changes the row it touches; a scroll builds the rows it reaches.
      model.tick([0]);
      await tester.pump();
      expect(find.text('\$135.65'), findsNothing);
      model.scrollBy(4000);
      controller.jumpTo(model.offset);
      await tester.pump();
      expect(find.text('Company 0000 Holdings'), findsNothing);
      expect(find.text('Company 0050 Holdings'), findsOneWidget);
    });
  }
}

/// Tests draw with a font of boxes unless given a real one. Roboto comes with
/// the SDK (MW_FONTS names the folder); without it the test still runs, on
/// boxes as wide as they are tall.
Future<void> _loadRoboto(WidgetTester tester) async {
  final dir = Platform.environment['MW_FONTS'];
  if (dir == null) return;
  await tester.runAsync(() async {
    final loader = FontLoader('Roboto');
    for (final face in ['Roboto-Regular.ttf', 'Roboto-Bold.ttf']) {
      final file = File('$dir/$face');
      if (file.existsSync()) {
        loader.addFont(Future.value(ByteData.sublistView(file.readAsBytesSync())));
      }
    }
    await loader.load();
  });
}
