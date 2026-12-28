//! The launch splash: a wall of photos arriving, and a ring closing on the
//! one that was asked for.

use vieww::foundation::{Offset, Rect};
use vieww::prelude::*;
use vieww_ui_kit::splash::{arrive, faded, tile, Splash};

const GROUND: Color = Color::rgb(0x12, 0x10, 0x20);
const INK: Color = Color::rgb(0xf2, 0xef, 0xfa);
const PHOTO: Color = Color::rgb(0x3a, 0x34, 0x50);
const FOUND: Color = Color::rgb(0xa7, 0x8b, 0xfa);
const RING: Color = Color::rgb(0xff, 0xb5, 0x45);

#[must_use]
pub fn splash() -> Splash {
    Splash::new("SnapSearch", GROUND, INK, |book, side, t| {
        let (cell, gap) = (side * 0.28, side * 0.08);
        for row in 0..3_u8 {
            for col in 0..3_u8 {
                let (x, y) = (f32::from(col) * (cell + gap), f32::from(row) * (cell + gap));
                let from = f32::from(row + col) * 0.1;
                let color = if (row, col) == (1, 1) { FOUND } else { PHOTO };
                tile(book, Rect::new(x, y, x + cell, y + cell), side * 0.06, color, arrive(t, from, from + 0.4));
            }
        }
        let found = arrive(t, 0.5, 1.0);
        if found > 0.0 {
            let radius = side * (0.5 - 0.25 * found);
            book.ring(Offset::new(side / 2.0, side / 2.0), radius, side * 0.035, faded(RING, found));
        }
    })
}
