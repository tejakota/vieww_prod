// Market Watch's screen in Flutter: the phone layout of src/lib.rs, number for
// number (its `compact` branch, which every phone takes).
//
// Written as a Flutter developer would ship it: `ListView.builder` with a fixed
// extent, const where possible, one `ValueListenableBuilder` around the part of
// a row that ticks, and a `CustomPainter` that repaints on identity. Only
// `package:flutter/widgets.dart`, so nothing of Material is in the numbers.

import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import 'model.dart';

const Color _bg = Color(0xFFF3F5F9);
const Color _ink = Color(0xFF141A26);
const Color _muted = Color(0xFF707A8C);
const Color _up = Color(0xFF16A36A);
const Color _down = Color(0xFFDC4048);
const Color _white = Color(0xFFFFFFFF);
const Color _soft = Color.fromARGB(190, 255, 255, 255);

class MarketWatch extends StatelessWidget {
  const MarketWatch({super.key, required this.model, required this.controller});
  final Model model;
  final ScrollController controller;

  @override
  Widget build(BuildContext context) {
    return Directionality(
      textDirection: TextDirection.ltr,
      child: ColoredBox(
        color: _bg,
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Header(model: model),
              const SizedBox(height: 16),
              Expanded(
                child: ValueListenableBuilder(
                  valueListenable: model.quotes,
                  builder: (context, quotes, _) => ListView.builder(
                    controller: controller,
                    padding: EdgeInsets.zero,
                    itemExtent: rowH,
                    itemCount: quotes.length,
                    itemBuilder: (context, i) => TickerRow(quote: quotes[i]),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class Header extends StatelessWidget {
  const Header({super.key, required this.model});
  final Model model;

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: DecoratedBox(
        decoration: const BoxDecoration(
          gradient: LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: [Color(0xFF3A5CF6), Color(0xFF8C48E6)],
          ),
          borderRadius: BorderRadius.all(Radius.circular(20)),
        ),
        child: Padding(
          padding: const EdgeInsets.all(22),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              const Text('Portfolio value', style: TextStyle(color: _soft, fontSize: 13)),
              const SizedBox(height: 6),
              ValueListenableBuilder(
                valueListenable: model.total,
                builder: (context, total, _) => Text(
                  '\$${total.toStringAsFixed(2)}',
                  maxLines: 1,
                  style: const TextStyle(color: _white, fontSize: 32, fontWeight: FontWeight.bold),
                ),
              ),
              const SizedBox(height: 6),
              ValueListenableBuilder(
                valueListenable: model.quotes,
                builder: (context, quotes, _) => Text(
                  '${quotes.length} live tickers · virtualised',
                  style: const TextStyle(color: _soft, fontSize: 12),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class TickerRow extends StatelessWidget {
  const TickerRow({super.key, required this.quote});
  final ValueNotifier<Quote> quote;

  @override
  Widget build(BuildContext context) {
    final q = quote.value; // the still half: replaced with the row, never ticked
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 5),
      child: DecoratedBox(
        decoration: const BoxDecoration(
          color: _white,
          borderRadius: BorderRadius.all(Radius.circular(14)),
          boxShadow: [
            BoxShadow(color: Color.fromARGB(30, 20, 26, 38), offset: Offset(0, 3), blurRadius: 8),
          ],
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
          child: Row(
            children: [
              Container(
                width: 36,
                height: 36,
                alignment: Alignment.center,
                decoration: BoxDecoration(color: q.hue, shape: BoxShape.circle),
                child: Text(
                  q.symbol.substring(0, 2),
                  style: const TextStyle(color: _white, fontSize: 13, fontWeight: FontWeight.bold),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: SizedBox(
                  height: 40,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        q.symbol,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(color: _ink, fontSize: 16, fontWeight: FontWeight.bold),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        q.name,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(color: _muted, fontSize: 12),
                      ),
                    ],
                  ),
                ),
              ),
              const SizedBox(width: 8),
              ValueListenableBuilder(
                valueListenable: quote,
                builder: (context, q, _) => _Live(quote: q),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// The half of a row a tick changes: the sparkline, the price, the pill.
class _Live extends StatelessWidget {
  const _Live({required this.quote});
  final Quote quote;

  @override
  Widget build(BuildContext context) {
    final change = quote.change;
    final tone = change >= 0 ? _up : _down;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        CustomPaint(size: const Size(72, 36), painter: SparkPainter(quote.hist, tone)),
        const SizedBox(width: 8),
        SizedBox(
          width: 96,
          height: 46,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              Text(
                '\$${quote.price.toStringAsFixed(2)}',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(color: _ink, fontSize: 15, fontWeight: FontWeight.bold),
              ),
              const SizedBox(height: 4),
              DecoratedBox(
                decoration: BoxDecoration(
                  color: tone,
                  borderRadius: const BorderRadius.all(Radius.circular(8)),
                ),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
                  child: Text(
                    '${change >= 0 ? '+' : ''}${change.toStringAsFixed(2)}%',
                    maxLines: 1,
                    style: const TextStyle(color: _white, fontSize: 12),
                  ),
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class SparkPainter extends CustomPainter {
  const SparkPainter(this.hist, this.color);
  final List<double> hist;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    var lo = double.infinity;
    var hi = double.negativeInfinity;
    for (final v in hist) {
      lo = math.min(lo, v);
      hi = math.max(hi, v);
    }
    final span = math.max(hi - lo, 1e-3);
    final step = size.width / (hist.length - 1);
    final path = Path();
    for (var i = 0; i < hist.length; i++) {
      final x = i * step;
      final y = size.height - (hist[i] - lo) / span * (size.height - 2) - 1;
      i == 0 ? path.moveTo(x, y) : path.lineTo(x, y);
    }
    canvas.drawPath(
      path,
      Paint()
        ..style = PaintingStyle.stroke
        ..color = color
        ..strokeWidth = 1.6
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );
  }

  @override
  bool shouldRepaint(SparkPainter old) => !identical(old.hist, hist) || old.color != color;
}
