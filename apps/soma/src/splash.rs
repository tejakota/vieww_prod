//! The launch splash: a figure inside a ring that draws itself round, and one
//! coral point on the body, which is what the app is for.

use vieww::foundation::{Offset, Rect};
use vieww_ui_kit::splash::{arrive, faded, tile, Splash};

use crate::{ACCENT, CORAL, GROUND, INK};

#[must_use]
pub fn splash() -> Splash {
    Splash::new("Soma", GROUND, INK, |book, side, t| {
        let u = side / 24.0;
        let center = Offset::new(12.0 * u, 12.0 * u);
        let round = arrive(t, 0.0, 0.8);
        if round > 0.0 {
            let top = -std::f32::consts::FRAC_PI_2;
            book.arc(center, 11.0 * u, u, top, std::f32::consts::TAU * round, faded(ACCENT, 0.45));
        }
        let body = arrive(t, 0.15, 0.75);
        tile(book, Rect::new(9.6 * u, 4.4 * u, 14.4 * u, 9.2 * u), 2.4 * u, ACCENT, body);
        tile(book, Rect::new(7.4 * u, 10.2 * u, 16.6 * u, 19.0 * u), 4.0 * u, ACCENT, body);
        let point = arrive(t, 0.55, 1.0);
        if point > 0.0 {
            book.circle(Offset::new(13.8 * u, 13.6 * u), 1.5 * u * point, CORAL);
        }
    })
}
