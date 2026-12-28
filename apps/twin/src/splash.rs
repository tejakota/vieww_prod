//! The launch splash: two pixel faces, the person's and then the twin's,
//! filling in row by row.

use vieww::foundation::{Color, Offset, Path};
use vieww_ui_kit::splash::Splash;

use crate::{GROUND, INK, MINT};

/// The app's blue, set back towards the ground.
const BEHIND: Color = Color::rgb(0x48, 0x5F, 0x8D);

const FACE: [&str; 8] = [
    ".######.",
    "########",
    "##.##.##",
    "##.##.##",
    "########",
    "##....##",
    "########",
    ".######.",
];

#[must_use]
pub fn splash() -> Splash {
    Splash::new("twin", GROUND, INK, |book, side, t| {
        let cell = (side / 12.0).floor().max(1.0);
        let left = ((side - cell * 12.0) / 2.0).round();
        for (at, color, from) in [(0.0, BEHIND, 0.0), (4.0, MINT, 0.3)] {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let rows = (((t - from) / 0.7).clamp(0.0, 1.0) * 8.0).round() as usize;
            // One shape a face: cells drawn one by one show a seam wherever
            // two meet off a whole pixel.
            let (mut lit, mut dark) = (Path::new(), Path::new());
            for (y, row) in FACE.iter().enumerate().take(rows) {
                for (x, c) in row.chars().enumerate() {
                    #[allow(clippy::cast_precision_loss)]
                    let (px, py) = (left + (x as f32 + at) * cell, left + (y as f32 + at) * cell);
                    // Eyes and mouth, but not the corners: the twin stands in
                    // front, and what is behind must not look through.
                    let path = match c {
                        '#' => &mut lit,
                        _ if (1..7).contains(&y) => &mut dark,
                        _ => continue,
                    };
                    path.move_to(Offset::new(px, py))
                        .line_to(Offset::new(px + cell, py))
                        .line_to(Offset::new(px + cell, py + cell))
                        .line_to(Offset::new(px, py + cell))
                        .close();
                }
            }
            book.fill(dark, GROUND);
            book.fill(lit, color);
        }
    })
}
