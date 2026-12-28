//! The launch splash: Wright's W, one stroke drawing itself. The corners are
//! those of the app's own mark (`wright/app/src/ui/logo.rs`).

use vieww::foundation::{Offset, StrokeStyle};
use vieww::prelude::*;
use vieww_ui_kit::splash::{arrive, Splash};

/// On a 24-unit grid, stroke 2.
const W: [(f32, f32); 5] = [(3.0, 6.0), (7.0, 19.0), (12.0, 9.0), (17.0, 19.0), (21.0, 6.0)];

#[must_use]
pub fn splash() -> Splash {
    let colors = crate::theme().colors;
    Splash::new("Wright Flow", colors.surface, colors.on_surface, move |book, side, t| {
        let u = side / 24.0;
        let points = W.map(|(x, y)| Offset::new(x * u, y * u));
        let length = |a: Offset, b: Offset| (b.dx - a.dx).hypot(b.dy - a.dy);
        let whole: f32 = points.windows(2).map(|w| length(w[0], w[1])).sum();
        let mut left = whole * arrive(t, 0.0, 1.0);
        let mut path = Path::new();
        path.move_to(points[0]);
        for w in points.windows(2) {
            if left <= 0.0 {
                break;
            }
            let part = (left / length(w[0], w[1])).min(1.0);
            path.line_to(Offset::new(
                w[0].dx + (w[1].dx - w[0].dx) * part,
                w[0].dy + (w[1].dy - w[0].dy) * part,
            ));
            left -= length(w[0], w[1]);
        }
        if t > 0.0 {
            book.stroke_styled(path, colors.primary, 2.0 * u, StrokeStyle::rounded());
        }
    })
}
