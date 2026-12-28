//! U's mark: the letter, holding an eye.
//!
//! One stroke that runs from violet to mint — the two colours the app is
//! drawn in — and, in the bowl, the companion's iris. It is the launcher
//! icon (`res/drawable/u_icon.xml`, the same numbers on the same 108-unit
//! canvas) and the sign at the top of home. The companion itself stays what
//! it was, the creature at the centre of the room; this is the name over the
//! door.

use std::f32::consts::PI;

use vieww::prelude::*;
use vieww_foundation::{Color, Offset, Path, Size};

/// The stroke's two ends.
const VIOLET: Color = Color::rgb(167, 139, 250);
const MINT: Color = Color::rgb(94, 234, 212);
/// The eye: its white and its pupil.
const EYE: Color = Color::rgb(244, 241, 255);
const PUPIL: Color = Color::rgb(11, 18, 34);

/// The canvas the geometry is given on, as the launcher icon's.
const CANVAS: f32 = 108.0;
/// The letter: stems at x = 32 and 76 from y = 28, a bowl of radius 22
/// about (54, 54), a stroke 12 wide.
const STEMS: (f32, f32) = (32.0, 76.0);
const TOP: f32 = 28.0;
const BOWL: (f32, f32, f32) = (54.0, 54.0, 22.0);
const WEIGHT: f32 = 12.0;
/// The eye sits a little above the bowl's centre, where the letter holds it.
const EYE_AT: (f32, f32) = (54.0, 50.0);

/// The colour of the stroke at `x` on the canvas: violet at the left stem,
/// mint at the right, as the icon's gradient runs.
fn stroke_at(x: f32) -> Color {
    let t = ((x - 30.0) / 48.0).clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color::rgb(mix(VIOLET.r, MINT.r), mix(VIOLET.g, MINT.g), mix(VIOLET.b, MINT.b))
}

/// The letter's centre line, start to end, as points on the canvas.
fn spine() -> Vec<(f32, f32)> {
    let (left, right) = STEMS;
    let (cx, cy, r) = BOWL;
    let mut points = vec![(left, TOP), (left, cy)];
    // Down the left, round the bowl through its lowest point, up the right.
    let steps = 24;
    for i in 1..=steps {
        let angle = PI - PI * i as f32 / steps as f32;
        points.push((cx + r * angle.cos(), cy + r * angle.sin()));
    }
    points.push((right, TOP));
    points
}

/// The mark, `size` on a side. `time` is the room's clock: the eye blinks
/// on it, briefly, every few seconds, as the companion's does.
#[must_use]
pub fn mark(size: f32, time: f32) -> Painting {
    Painting::sized(
        Size::square(size),
        PaintWith::new(move |book, s| {
            let k = s.width / CANVAS;
            let at = |(x, y): (f32, f32)| Offset::new(x * k, y * k);
            // The stroke, a short piece at a time, each in the colour of
            // where it is: round ends overlap, so the joins do not show.
            let spine = spine();
            for pair in spine.windows(2) {
                let mut piece = Path::new();
                piece.move_to(at(pair[0]));
                piece.line_to(at(pair[1]));
                let colour = stroke_at((pair[0].0 + pair[1].0) / 2.0);
                book.stroke_styled(piece, colour, WEIGHT * k, vieww_foundation::StrokeStyle::rounded());
            }
            // The eye. A blink is a tenth of a second in every five.
            let phase = time.rem_euclid(5.0);
            let open = if phase < 0.1 { (phase / 0.1 - 0.5).abs() * 2.0 } else { 1.0 };
            let centre = at(EYE_AT);
            book.circle(centre, 7.5 * k, EYE);
            book.circle(centre, 3.2 * k * open.max(0.15), PUPIL);
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stroke_runs_from_violet_to_mint() {
        assert_eq!(stroke_at(STEMS.0 - 2.0), VIOLET);
        assert_eq!(stroke_at(STEMS.1 + 2.0), MINT);
        let middle = stroke_at(BOWL.0);
        assert!(middle.r < VIOLET.r && middle.r > MINT.r);
    }

    #[test]
    fn the_letter_is_one_line_from_the_top_of_one_stem_to_the_top_of_the_other() {
        let spine = spine();
        assert_eq!(spine.first(), Some(&(STEMS.0, TOP)));
        assert_eq!(spine.last(), Some(&(STEMS.1, TOP)));
        // Through the lowest point of the bowl, and never off the canvas.
        let lowest = spine.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        assert!((lowest - (BOWL.1 + BOWL.2)).abs() < 0.01);
        assert!(spine.iter().all(|&(x, y)| x > WEIGHT / 2.0 && y < CANVAS - WEIGHT / 2.0));
        // No piece longer than the stroke is wide but the two stems.
        for pair in spine.windows(2).skip(1).take(spine.len() - 3) {
            let length = (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
            assert!(length < WEIGHT, "{length}");
        }
    }
}
