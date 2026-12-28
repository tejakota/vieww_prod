//! The launch splash: one tile for each app inside, in its colour on the list.
//! The apps opened from the list show none of their own.

use vieww::foundation::Rect;
use vieww_ui_kit::splash::{arrive, tile, Splash};

use crate::{home, APPS};

#[must_use]
pub fn splash() -> Splash {
    Splash::new("vieww apps", home::GROUND, home::INK, |book, side, t| {
        let (cell, gap) = (side * 0.28, side * 0.08);
        for (i, app) in APPS.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let (col, row, from) = ((i % 3) as f32, (i / 3) as f32, i as f32 * 0.1);
            let (x, y) = (col * (cell + gap), side * 0.18 + row * (cell + gap));
            tile(book, Rect::new(x, y, x + cell, y + cell), side * 0.08, app.color, arrive(t, from, from + 0.5));
        }
    })
}
