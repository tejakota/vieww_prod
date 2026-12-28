//! The launch splash: one small square, enlarged twice from the same corner.

use vieww_foundation::Rect;
use vieww_ui_kit::splash::{arrive, faded, Splash};

use crate::theme::scheme;

#[must_use]
pub fn splash() -> Splash {
    let c = scheme();
    Splash::new("upxcale", c.surface, c.on_surface, move |book, side, t| {
        // Largest first: each smaller one lies over it.
        for (size, before, from, strength) in
            [(1.0, 0.62, 0.45, 0.28), (0.62, 0.32, 0.2, 0.55), (0.32, 0.16, 0.0, 1.0)]
        {
            let p = arrive(t, from, from + 0.55);
            if p > 0.0 {
                let s = side * (before + (size - before) * p);
                let rect = Rect::new(0.0, side - s, s, side);
                book.rrect(rect, s * 0.16, faded(c.primary, strength * p));
            }
        }
    })
}
