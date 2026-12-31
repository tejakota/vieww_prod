//! U's mark: the letter, holding an eye.
//!
//! One stroke that runs from violet to mint — the two colours the app is
//! drawn in — and, in the bowl, the companion's iris. It is the launcher
//! icon (`examples/icon.rs` draws it from here, on the same 108-unit
//! canvas), the sign at the top of home, the sigil in the sheets and on the
//! lock, and — through [`Letter`] — the companion at the centre of the room:
//! one drawing, wherever U shows itself.

use std::f32::consts::PI;

use vieww::prelude::*;
use vieww_foundation::{Color, Gradient, Offset, Path, Size, Sketchbook, StrokeStyle};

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
/// The bowl's radius, for a caller that sizes the letter by it.
pub const BOWL_RADIUS: f32 = BOWL.2;
/// What a stroke fades towards where it is dimmed: the room's own dark.
const ROOM: Color = Color::rgb(10, 16, 32);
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
    // The stems in four pieces each, so no piece is longer than the stroke
    // is wide and a light can run the letter smoothly.
    let stem = |i: usize| TOP + (cy - TOP) * i as f32 / 4.0;
    let mut points: Vec<(f32, f32)> = (0..=4).map(|i| (left, stem(i))).collect();
    // Down the left, round the bowl through its lowest point, up the right.
    let steps = 48;
    for i in 1..=steps {
        let angle = PI - PI * i as f32 / steps as f32;
        points.push((cx + r * angle.cos(), cy + r * angle.sin()));
    }
    points.extend((0..4).rev().map(|i| (right, stem(i))));
    points
}

/// The letter placed somewhere, at some scale, grown some of the way: what
/// the companion draws at the centre of home, and what the splash grows.
#[derive(Debug)]
pub struct Letter {
    /// The centre line, on the screen.
    points: Vec<Offset>,
    /// Each point's colour, by where it is across the letter.
    colours: Vec<Color>,
    /// Screen units per canvas unit.
    k: f32,
    /// How much of each half is drawn, `0..1`, from the foot of the bowl.
    grown: f32,
}

impl Letter {
    /// The letter with its eye at `eye`, `k` screen units to a canvas unit,
    /// `grown` of the way out from the foot of the bowl.
    #[must_use]
    pub fn about(eye: Offset, k: f32, grown: f32) -> Self {
        let spine = spine();
        let points = spine
            .iter()
            .map(|&(x, y)| Offset::new(eye.dx + (x - EYE_AT.0) * k, eye.dy + (y - EYE_AT.1) * k))
            .collect();
        let colours = spine.iter().map(|&(x, _)| stroke_at(x)).collect();
        Self { points, colours, k, grown: grown.clamp(0.0, 1.0) }
    }

    /// The pieces drawn at this growth: index ranges either side of the
    /// foot, and the two ends reached, part-way along a piece where the
    /// growth stops inside one.
    fn halves(&self) -> [Vec<Offset>; 2] {
        let foot = self.points.len() / 2;
        let half = |indices: Vec<usize>| -> Vec<Offset> {
            let whole: f32 = indices.windows(2).map(|w| dist(self.points[w[0]], self.points[w[1]])).sum();
            let mut left = whole * self.grown;
            let mut out = vec![self.points[indices[0]]];
            for w in indices.windows(2) {
                let (a, b) = (self.points[w[0]], self.points[w[1]]);
                let length = dist(a, b);
                if left >= length {
                    out.push(b);
                    left -= length;
                } else {
                    if left > 0.0 {
                        let t = left / length;
                        out.push(Offset::new(a.dx + (b.dx - a.dx) * t, a.dy + (b.dy - a.dy) * t));
                    }
                    break;
                }
            }
            out
        };
        [half((0..=foot).rev().collect()), half((foot..self.points.len()).collect())]
    }

    /// The colour at a point on the screen, by the nearest point of the
    /// centre line.
    fn colour_at(&self, p: Offset) -> Color {
        let nearest = (0..self.points.len())
            .min_by(|&a, &b| dist(self.points[a], p).total_cmp(&dist(self.points[b], p)))
            .unwrap_or(0);
        self.colours[nearest]
    }

    /// The stroke itself, opaque: `dim` fades it towards the room's dark and
    /// not through, so the round ends of its pieces never show as beads.
    pub fn stroke(&self, book: &mut Sketchbook, dim: f32) {
        if self.grown <= 0.0 {
            return;
        }
        let presence = (self.grown * 1.6).min(1.0) * dim;
        if self.grown >= 1.0 {
            // Whole, the letter is one stroke under one gradient — the same
            // colours the pieces below take one by one, since the colour is
            // a ramp across the letter and nothing else. Fifty-six pieces
            // were fifty-six shapes to plan and draw on every frame the
            // letter moved, in two places on the home screen.
            let mut whole = Path::new();
            whole.move_to(self.points[0]);
            for &p in &self.points[1..] {
                whole.line_to(p);
            }
            // The ramp runs from x = 30 to 78 on the 108 canvas; the path's
            // own box is the stems', 32 to 76.
            let (left, right) = STEMS;
            let ramp = Gradient::linear(Offset::new(0.0, 0.5), Offset::new(1.0, 0.5)).with_stops(&[
                (0.0, blend(ROOM, stroke_at(left), presence)),
                (1.0, blend(ROOM, stroke_at(right), presence)),
            ]);
            book.stroke_styled(whole, ramp, WEIGHT * self.k, StrokeStyle::rounded());
            return;
        }
        for half in self.halves() {
            for pair in half.windows(2) {
                let mid = Offset::new((pair[0].dx + pair[1].dx) / 2.0, (pair[0].dy + pair[1].dy) / 2.0);
                let mut piece = Path::new();
                piece.move_to(pair[0]);
                piece.line_to(pair[1]);
                book.stroke_styled(piece, blend(ROOM, self.colour_at(mid), presence), WEIGHT * self.k, StrokeStyle::rounded());
            }
        }
    }

    /// The companion's own: a small light in each stem end, twinkling on
    /// `time`, once the letter is whole. The mark as a sign has none.
    pub fn tips(&self, book: &mut Sketchbook, time: f32, dim: f32) {
        if self.grown >= 1.0 {
            let ends = [(self.points[0], 0.0_f32), (self.points[self.points.len() - 1], 1.7)];
            for (end, phase) in ends {
                let twinkle = 0.65 + 0.35 * (time * 1.9 + phase).sin();
                let light = blend(self.colour_at(end), Color::rgb(255, 255, 255), 0.4 * twinkle);
                book.circle(end, 0.13 * WEIGHT * self.k, blend(ROOM, light, dim));
            }
        }
    }

    /// The letter's light, for an additive layer: a bloom along the stroke
    /// and a glint that runs it end to end every few seconds (`calm` stills
    /// the glint).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    pub fn glow(&self, book: &mut Sketchbook, time: f32, dim: f32, calm: f32) {
        if self.grown <= 0.0 {
            return;
        }
        let presence = (self.grown * 1.6).min(1.0) * dim;
        for half in self.halves() {
            if half.len() < 2 {
                continue;
            }
            let mut path = Path::new();
            path.move_to(half[0]);
            for &p in &half[1..] {
                path.line_to(p);
            }
            // Five thin washes, each a little wider: a falloff, not an outline.
            for (width, alpha) in [(1.2, 9.0), (1.42, 8.0), (1.66, 7.0), (1.92, 6.0), (2.2, 5.0)] {
                book.stroke_styled(path.clone(), VIOLET.with_alpha((alpha * presence) as u8), WEIGHT * self.k * width, StrokeStyle::rounded());
            }
        }
        if self.grown >= 1.0 && calm < 0.5 {
            // The glint: a short bright run, left stem to right, then a rest.
            let n = self.points.len();
            let phase = (time / 4.6).fract() * 1.5;
            if phase < 1.0 {
                let head = (phase * (n - 1) as f32) as usize;
                let tail = head.saturating_sub(5);
                if head > tail {
                    let mut path = Path::new();
                    path.move_to(self.points[tail]);
                    for &p in &self.points[tail + 1..=head] {
                        path.line_to(p);
                    }
                    let fade = (phase * (1.0 - phase) * 4.0).min(1.0);
                    book.stroke_styled(path, Color::rgb(235, 255, 250).with_alpha((46.0 * fade * dim) as u8), WEIGHT * self.k * 0.3, StrokeStyle::rounded());
                }
            }
        }
    }
}

fn dist(a: Offset, b: Offset) -> f32 {
    (a.dx - b.dx).hypot(a.dy - b.dy)
}

/// `a` towards `b` by `t`.
fn blend(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color::rgb(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b))
}

/// The mark drawn to fill `s`: the letter whole, and the small eye. `time`
/// is the room's clock: the eye blinks on it, briefly, every few seconds, as
/// the companion's does.
pub fn paint(book: &mut Sketchbook, s: Size, time: f32) {
    let k = s.width / CANVAS;
    let eye = Offset::new(EYE_AT.0 * k, EYE_AT.1 * k);
    Letter::about(eye, k, 1.0).stroke(book, 1.0);
    let phase = time.rem_euclid(5.1);
    let open = if phase < 0.1 { (phase / 0.1 - 0.5).abs() * 2.0 } else { 1.0 };
    book.circle(eye, 7.5 * k, EYE);
    book.circle(eye, 3.2 * k * open.max(0.15), PUPIL);
}

/// The mark, `size` on a side.
#[must_use]
pub fn mark(size: f32, time: f32) -> Painting {
    Painting::sized(Size::square(size), PaintWith::new(move |book, s| paint(book, s, time)))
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
        // No piece longer than the stroke is wide.
        for pair in spine.windows(2) {
            let length = (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
            assert!(length < WEIGHT, "{length}");
        }
    }

    #[test]
    fn the_letter_grows_out_from_the_foot_of_the_bowl_both_ways() {
        let eye = Offset::new(100.0, 100.0);
        let none = Letter::about(eye, 2.0, 0.0).halves();
        assert!(none.iter().all(|half| half.len() == 1), "nothing drawn before it starts");
        let some = Letter::about(eye, 2.0, 0.3).halves();
        let whole = Letter::about(eye, 2.0, 1.0).halves();
        // Both halves start at the foot, under the eye, and reach the tops.
        let foot = Offset::new(100.0, 100.0 + (BOWL.1 + BOWL.2 - EYE_AT.1) * 2.0);
        for half in &whole {
            assert!(dist(half[0], foot) < 0.01);
            assert!((half[half.len() - 1].dy - (100.0 + (TOP - EYE_AT.1) * 2.0)).abs() < 0.01);
        }
        assert!(whole[0][whole[0].len() - 1].dx < 100.0 && whole[1][whole[1].len() - 1].dx > 100.0);
        // Part grown is part of the way, on both sides alike.
        let reach = |half: &Vec<Offset>| half.windows(2).map(|w| dist(w[0], w[1])).sum::<f32>();
        for i in 0..2 {
            let ratio = reach(&some[i]) / reach(&whole[i]);
            assert!((ratio - 0.3).abs() < 0.01, "{ratio}");
        }
    }
}
