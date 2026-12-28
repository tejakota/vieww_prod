//! The launch splash: the wordmark's cube, its three faces closing up.

use vieww::foundation::Offset;
use vieww::prelude::*;
use vieww_ui_kit::splash::{arrive, faded, Splash};

use crate::kit::pal;

/// The cube of `kit::icon::cube`, a face at a time on its 24-unit grid: the
/// corners, the way the face comes in from, and how lit it is.
type Face = ([(f32, f32); 4], (f32, f32), f32);
const FACES: [Face; 3] = [
    ([(12.0, 2.5), (20.5, 7.0), (12.0, 11.5), (3.5, 7.0)], (0.0, -1.0), 1.0),
    ([(3.0, 8.3), (11.3, 12.8), (11.3, 21.8), (3.0, 17.3)], (-1.0, 0.6), 0.75),
    ([(12.7, 12.8), (21.0, 8.3), (21.0, 17.3), (12.7, 21.8)], (1.0, 0.6), 0.5),
];

#[must_use]
pub fn splash() -> Splash {
    Splash::new("3", pal::GROUND, pal::INK, |book, side, t| {
        let u = side / 24.0;
        let mut from = 0.0;
        for (corners, (dx, dy), lit) in FACES {
            let p = arrive(t, from, from + 0.7);
            from += 0.15;
            if p <= 0.0 {
                continue;
            }
            let away = (1.0 - p) * 7.0;
            let at = |(x, y): (f32, f32)| Offset::new((x + dx * away) * u, (y + dy * away) * u);
            let mut path = Path::new();
            path.move_to(at(corners[0]));
            for corner in &corners[1..] {
                path.line_to(at(*corner));
            }
            path.close();
            book.fill(path, faded(pal::ACCENT, lit * p));
        }
    })
}
