//! The pixel layer: the twin's sprite, baked to an image whose every cell is
//! a whole number of device pixels, and the morse strip as filled rectangles. The room and the world are in
//! [`scene`](crate::scene).

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;

use vieww::foundation::{Color, Offset, Rect, Size, ViewMetrics};
use vieww::prelude::*;
use vieww::ImageData;
use vieww::widget::{CustomPaint, CustomPainter, DrawInstruction};

use crate::{AMBER, MINT};

fn rect(x: f32, y: f32, w: f32, h: f32, color: Color) -> DrawInstruction {
    DrawInstruction::FillRect {
        rect: Rect::new(x, y, x + w, y + h),
        color,
    }
}

// ---- the twin ---------------------------------------------------------------

/// The sprite: 20 cells wide, 32 tall. `.` is empty; a capital is a part's
/// own colour, the small letter beside it its shade or highlight, so one
/// setting (a shirt colour) brings its light and dark with it.
///
/// `H h d` hair, light, dark · `S s r m` skin, shade, blush, mouth ·
/// `E w` eye, glint · `C c` collar and the gaps that make it morse ·
/// `T t u` shirt, shade, light · `B b` badge · `P p` trousers · `F f` shoes.
const SPRITE: [&str; ROWS] = [
    "......HHHHHHHH......",
    "....HHhhhhHHHHHH....",
    "...HhhhhhHHHHHHHH...",
    "..HHhhHHHHHHHHHHHd..",
    "..HHHHHHHHHHHHHHHd..",
    "..HHHHHSSSHHHSSSdd..",
    "..HHHSSSSSSHSSSSSd..",
    "..HHSSSSSSSSSSSSSs..",
    "..HdSddSSSSSSddSSs..",
    ".sHSSSSSSSSSSSSSSss.",
    ".sSSwEESSSSSSwEESss.",
    ".sSSEEESSSSSSEEESss.",
    "..SSSSSSSssSSSSSSs..",
    "..SrrSSSSSSSSSSrrs..",
    "...SSSSSmmmmSSSSs...",
    "....SSSSSSSSSSss....",
    ".......SSSSss.......",
    "....CCcCCCcCcCCC....",
    "...TTCCCCCCCCCCtt...",
    "..TTTTTTTTTTTTTTtt..",
    "..TTuTTTTBBBTTTTtt..",
    ".TTTuTTTTBbBTTTTttt.",
    ".SSTTTTTTTTTTTTTtss.",
    ".SSTTTTTTTTTTTTTtss.",
    ".SS.TTTTTTTTTTTt.sSS",
    "....FFFFFFFFFFFF....",
    "....PPPPPppPPPPp....",
    "....PPPPp..PPPPp....",
    "....PPPPp..PPPPp....",
    "....PPPPp..PPPPp....",
    "....PPPPp..PPPPp....",
    "...fFFFFF..fFFFFF...",
];

const COLS: usize = 20;
const ROWS: usize = 32;
/// The head and shoulders: the rows a portrait keeps.
const BUST_ROWS: usize = 20;
/// The two rows the eyes are on.
const EYE_ROWS: (usize, usize) = (10, 11);

/// `a` moved `t` of the way to `b`.
fn mix(a: Color, b: Color, t: f32) -> Color {
    let lerp = |x: u8, y: u8| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
        v
    };
    Color::rgb(lerp(a.r, b.r), lerp(a.g, b.g), lerp(a.b, b.b))
}

const WHITE: Color = Color::rgb(0xFF, 0xFF, 0xFF);
const BLACK: Color = Color::rgb(0x00, 0x00, 0x00);

/// The pixel twin. Its colours are settings on the part (DESIGN: hair, skin,
/// shirt, trousers, collar); each brings its own shade and highlight. The
/// collar and badge carry the morse identity.
#[derive(Debug, Clone, PartialEq)]
pub struct Avatar {
    /// Logical px per two sprite cells: the twin paints `10 × 16` of these,
    /// so an even scale keeps every cell on whole pixels.
    pub scale: f32,
    pub hair: Color,
    pub skin: Color,
    pub shirt: Color,
    pub trousers: Color,
    pub collar: Color,
    /// Cells the sprite is lifted by (the idle bob), 0 when motion is gated.
    pub lift: i32,
    /// Eyes closed: one frame of a blink.
    pub blink: bool,
    /// Head and shoulders only: the portrait a list or a header shows.
    pub bust: bool,
}

impl Avatar {
    /// The default twin, drawn at `scale` logical px per two sprite cells.
    #[must_use]
    pub fn new(scale: f32) -> Self {
        Self {
            scale,
            hair: Color::rgb(0x5A, 0x40, 0x32),
            skin: Color::rgb(0xE6, 0xB8, 0x94),
            shirt: Color::rgb(0x2C, 0x3A, 0x57),
            trousers: Color::rgb(0x1C, 0x24, 0x38),
            collar: MINT,
            lift: 0,
            blink: false,
            bust: false,
        }
    }

    /// The same twin as a portrait: head and shoulders.
    #[must_use]
    pub fn portrait(scale: f32) -> Self {
        Self { bust: true, ..Self::new(scale) }
    }

    fn rows(&self) -> usize {
        if self.bust { BUST_ROWS } else { ROWS }
    }

    /// One cell, in logical px.
    fn cell(&self) -> f32 {
        self.scale / 2.0
    }

    /// The size it paints at.
    #[must_use]
    pub fn size(&self) -> Size {
        #[allow(clippy::cast_precision_loss)]
        Size::new(COLS as f32 * self.cell(), self.rows() as f32 * self.cell())
    }

    fn color(&self, c: char) -> Option<Color> {
        let warm = Color::rgb(0x8A, 0x4A, 0x3A);
        Some(match c {
            'H' => self.hair,
            'h' => mix(self.hair, WHITE, 0.22),
            'd' => mix(self.hair, BLACK, 0.35),
            'S' => self.skin,
            's' => mix(self.skin, warm, 0.32),
            'r' => mix(self.skin, Color::rgb(0xF0, 0x6A, 0x6A), 0.35),
            'm' => mix(self.skin, Color::rgb(0x7A, 0x2A, 0x2A), 0.6),
            'E' => Color::rgb(0x14, 0x16, 0x1C),
            'w' => Color::rgb(0xF4, 0xF6, 0xFA),
            'C' => self.collar,
            'c' => mix(self.collar, BLACK, 0.45),
            'T' => self.shirt,
            't' => mix(self.shirt, BLACK, 0.3),
            'u' => mix(self.shirt, WHITE, 0.16),
            'B' => AMBER,
            'b' => mix(AMBER, BLACK, 0.35),
            'P' => self.trousers,
            'p' => mix(self.trousers, BLACK, 0.35),
            'F' => Color::rgb(0x0A, 0x0C, 0x10),
            'f' => Color::rgb(0x2A, 0x30, 0x3C),
            _ => return None,
        })
    }

    /// The cell at `(row, x)`, with a blink's closed eyes drawn in.
    fn cell_at(&self, row: usize, c: char) -> char {
        if self.blink && matches!(c, 'E' | 'w') {
            // The upper row closes to skin, the lower to a lash line.
            return if row == EYE_ROWS.0 { 'S' } else { 'd' };
        }
        c
    }

    /// The colour of every cell, `None` where the sprite is empty.
    fn cells(&self) -> Vec<Vec<Option<Color>>> {
        SPRITE
            .iter()
            .take(self.rows())
            .enumerate()
            .map(|(row, line)| line.chars().map(|c| self.color(self.cell_at(row, c))).collect())
            .collect()
    }

    /// The sprite as RGBA, each cell `k` pixels square, clear where empty.
    fn bake(&self, k: u32) -> ImageData {
        let cells = self.cells();
        #[allow(clippy::cast_possible_truncation)]
        let (w, h) = (COLS as u32 * k, cells.len() as u32 * k);
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for line in &cells {
            let start = out.len();
            for cell in line {
                let px = cell.map_or([0, 0, 0, 0], |c| [c.r, c.g, c.b, 255]);
                for _ in 0..k {
                    out.extend_from_slice(&px);
                }
            }
            let row = out[start..].to_vec();
            for _ in 1..k {
                out.extend_from_slice(&row);
            }
        }
        ImageData::from_rgba8(out, w, h)
    }

    /// What tells one baked twin from another: its look, not where it stands.
    fn look(&self) -> [u32; 6] {
        let pack = |c: Color| u32::from_be_bytes([c.r, c.g, c.b, c.a]);
        [
            pack(self.hair),
            pack(self.skin),
            pack(self.shirt),
            pack(self.trousers),
            pack(self.collar),
            u32::from(self.blink) | u32::from(self.bust) << 1,
        ]
    }

    /// As a widget.
    #[must_use]
    pub fn widget(self) -> WidgetNode {
        WidgetNode::new(self)
    }
}

thread_local! {
    /// Baked twins, by look and pixels per cell. A few dozen at most: each
    /// twin on screen, eyes open and shut.
    static BAKED: RefCell<HashMap<([u32; 6], u32), ImageData>> = RefCell::new(HashMap::new());
}

/// One picture rather than a hundred rectangles: rows of rectangles leave
/// hairline seams between them wherever the twin lands off the pixel grid,
/// and an image has no seams to show.
impl Widget for Avatar {
    fn debug_name(&self) -> &'static str {
        "Avatar"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let ratio = ctx.inherit_or(ViewMetrics::default()).device_pixel_ratio;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = ((self.cell() * ratio).round() as u32).clamp(1, 32);
        let image = BAKED.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache.len() > 48 {
                cache.clear();
            }
            cache.entry((self.look(), k)).or_insert_with(|| self.bake(k)).clone()
        });
        let picture: WidgetNode = SizedBox::from_size(self.size())
            .child(Image::new(image).fit(BoxFit::Fill))
            .into();
        if self.lift == 0 {
            return picture;
        }
        #[allow(clippy::cast_precision_loss)]
        let up = -(self.lift as f32) * self.cell();
        Transformed::translate(Offset::new(0.0, up)).child(picture).into()
    }
}

/// The sprite as rectangles: what a test can count, and any caller that
/// wants the twin inside a painting of its own.
impl CustomPainter for Avatar {
    fn paint(&self, _size: Size) -> Vec<DrawInstruction> {
        let mut out = Vec::new();
        let cell = self.cell();
        #[allow(clippy::cast_precision_loss)]
        let dy = -(self.lift as f32) * cell;
        for (row, line) in self.cells().iter().enumerate() {
            // Merge runs of one colour so a row is a few rects, not twenty.
            let mut x = 0;
            while x < line.len() {
                let mut end = x + 1;
                while end < line.len() && line[end] == line[x] {
                    end += 1;
                }
                if let Some(color) = line[x] {
                    #[allow(clippy::cast_precision_loss)]
                    out.push(rect(
                        x as f32 * cell,
                        row as f32 * cell + dy,
                        (end - x) as f32 * cell,
                        cell,
                        color,
                    ));
                }
                x = end;
            }
        }
        out
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn should_repaint(&self, previous: &dyn CustomPainter) -> bool {
        previous.as_any().downcast_ref::<Self>() != Some(self)
    }
}

#[cfg(test)]
mod sprite_tests {
    use super::*;

    #[test]
    fn the_sprite_is_a_full_grid_of_known_cells() {
        let twin = Avatar::new(10.0);
        for (row, line) in SPRITE.iter().enumerate() {
            assert_eq!(line.chars().count(), COLS, "row {row}");
            for c in line.chars().filter(|c| *c != '.') {
                assert!(twin.color(c).is_some(), "row {row}: no colour for {c:?}");
            }
        }
        for row in [EYE_ROWS.0, EYE_ROWS.1] {
            assert!(SPRITE[row].contains('E'), "the eyes moved off row {row}");
        }
    }

    #[test]
    fn it_paints_at_the_size_it_always_did_and_a_portrait_is_square() {
        assert_eq!(Avatar::new(10.0).size(), Size::new(100.0, 160.0));
        assert_eq!(Avatar::portrait(4.0).size(), Size::new(40.0, 40.0));
    }

    #[test]
    fn the_baked_twin_is_whole_pixels_and_clear_around_the_figure() {
        let image = Avatar::new(10.0).bake(5);
        assert_eq!((image.width(), image.height()), (100, 160));
        let data = image.pixels();
        assert_eq!(data[3], 0, "the corner is empty");
        let mid = ((60 * 100 + 50) * 4) as usize;
        assert_eq!(data[mid + 3], 255, "the face is solid");
        // Every cell is one flat colour: no seam inside it.
        assert_eq!(data[mid..mid + 4], data[mid + 4..mid + 8]);
    }

    #[test]
    fn a_blink_closes_both_eyes_and_changes_nothing_else() {
        let open = Avatar::new(10.0);
        let shut = Avatar { blink: true, ..Avatar::new(10.0) };
        let eye = open.color('E').expect("eyes");
        let count = |a: &Avatar| {
            a.paint(a.size())
                .iter()
                .filter(|d| matches!(d, DrawInstruction::FillRect { color, .. } if *color == eye))
                .count()
        };
        assert!(count(&open) >= 2);
        assert_eq!(count(&shut), 0);
    }
}

// ---- morse ------------------------------------------------------------------

fn code(c: char) -> &'static str {
    match c.to_ascii_lowercase() {
        'a' => ".-", 'b' => "-...", 'c' => "-.-.", 'd' => "-..", 'e' => ".",
        'f' => "..-.", 'g' => "--.", 'h' => "....", 'i' => "..", 'j' => ".---",
        'k' => "-.-", 'l' => ".-..", 'm' => "--", 'n' => "-.", 'o' => "---",
        'p' => ".--.", 'q' => "--.-", 'r' => ".-.", 's' => "...", 't' => "-",
        'u' => "..-", 'v' => "...-", 'w' => ".--", 'x' => "-..-", 'y' => "-.--",
        'z' => "--..", '0' => "-----", '1' => ".----", '2' => "..---",
        '3' => "...--", '4' => "....-", '5' => ".....", '6' => "-....",
        '7' => "--...", '8' => "---..", '9' => "----.",
        _ => "",
    }
}

/// The letter a run of `.` and `-` spells, if it spells one.
#[must_use]
pub fn letter_of(marks: &str) -> Option<char> {
    ('a'..='z').chain('0'..='9').find(|c| code(*c) == marks)
}

/// The on/off timeline of `text` in morse units: dot 1u, dash 3u, 1u between
/// marks, 3u between letters, 5u between words (DESIGN: `MorseStrip`).
#[must_use]
pub fn morse_runs(text: &str) -> Vec<(bool, u32)> {
    let mut runs: Vec<(bool, u32)> = Vec::new();
    let mut gap = 0u32;
    for (i, word) in text.split_whitespace().enumerate() {
        if i > 0 {
            gap = 5;
        }
        for (j, letter) in word.chars().enumerate() {
            if j > 0 {
                gap = 3;
            }
            for (k, mark) in code(letter).chars().enumerate() {
                if k > 0 {
                    gap = 1;
                }
                if gap > 0 && !runs.is_empty() {
                    runs.push((false, gap));
                }
                gap = 0;
                runs.push((true, if mark == '-' { 3 } else { 1 }));
            }
        }
    }
    runs
}

/// A strip of morse code. `unit` is in logical px (2–4 per DESIGN).
#[derive(Debug, Clone, PartialEq)]
pub struct Morse {
    pub text: String,
    pub unit: f32,
    pub color: Color,
}

impl Morse {
    #[must_use]
    pub fn new(text: &str, unit: f32, color: Color) -> Self {
        Self { text: text.to_owned(), unit, color }
    }

    /// Its width in logical px.
    #[must_use]
    pub fn width(&self) -> f32 {
        morse_runs(&self.text).iter().map(|(_, u)| *u).sum::<u32>() as f32 * self.unit
    }

    #[must_use]
    pub fn widget(self) -> WidgetNode {
        let size = Size::new(self.width().max(1.0), self.unit * 2.0);
        CustomPaint::sized(size, self).into()
    }
}

impl CustomPainter for Morse {
    fn paint(&self, size: Size) -> Vec<DrawInstruction> {
        let mut x = 0.0;
        let mut out = Vec::new();
        for (on, units) in morse_runs(&self.text) {
            let w = units as f32 * self.unit;
            if on {
                out.push(rect(x, 0.0, w, size.height, self.color));
            }
            x += w;
        }
        out
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn should_repaint(&self, previous: &dyn CustomPainter) -> bool {
        previous.as_any().downcast_ref::<Self>() != Some(self)
    }
}
