//! The twin's room and the shared world, as pixel art.
//!
//! Each scene is painted cell by cell into a [`Grid`] on the [`PX`] grid —
//! shaded trees, a lit gate, a moon with a halo, a room with a window onto
//! rooftops — then baked once into an image whose every cell is a whole
//! number of device pixels, and cached.
//!
//! # Why an image and not rectangles
//!
//! A scene is four thousand runs of colour. As rectangles that is four
//! thousand fills on every frame the room leans; as an image it is one
//! picture moved, the same cost on a CPU rasteriser as on a GPU, on a low
//! tier as on a high one. Baking at device resolution is what keeps the
//! edges hard: nothing is resampled on a 1x, 2x or 3x screen.

use std::cell::RefCell;
use std::collections::HashMap;

use vieww::foundation::{Color, Size, ViewMetrics};
use vieww::prelude::*;
use vieww::ImageData;

use crate::PX;

/// Which scene a [`Scene`] paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    /// The twin's room: a window onto the night, a picture, a shelf, a lamp.
    Room,
    /// The shared world: the north gate under the moon, lamps on the path.
    World,
}

const fn hex(v: u32) -> Color {
    Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let lerp = |x: u8, y: u8| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
        v
    };
    Color::rgb(lerp(a.r, b.r), lerp(a.g, b.g), lerp(a.b, b.b))
}

const WHITE: Color = hex(0x00FF_FFFF);
const BLACK: Color = hex(0x0000_0000);
const AMBER: Color = hex(0x00F6_B95A);
const FLAME: Color = hex(0x00FF_E9B0);

/// A canvas of cells. Everything outside it is ignored, so a scene can be
/// drawn for any size without a bounds check at each call.
#[derive(Debug, Clone)]
pub struct Grid {
    pub w: i32,
    pub h: i32,
    cells: Vec<Color>,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss)]
impl Grid {
    fn new(w: i32, h: i32, ground: Color) -> Self {
        Self { w, h, cells: vec![ground; (w * h).max(0) as usize] }
    }

    fn px(&mut self, x: i32, y: i32, c: Color) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.cells[(y * self.w + x) as usize] = c;
        }
    }

    /// The cell at `(x, y)`, clamped to the canvas.
    #[must_use]
    pub fn get(&self, x: i32, y: i32) -> Color {
        let (x, y) = (x.clamp(0, self.w - 1), y.clamp(0, self.h - 1));
        self.cells[(y * self.w + x) as usize]
    }

    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.px(xx, yy, c);
            }
        }
    }

    /// Every other cell: the dither that blends two bands.
    fn checker(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        for yy in y..y + h {
            for xx in x..x + w {
                if (xx + yy) % 2 == 0 {
                    self.px(xx, yy, c);
                }
            }
        }
    }

    fn tint(&mut self, x: i32, y: i32, c: Color, t: f32) {
        let under = self.get(x, y);
        self.px(x, y, mix(under, c, t));
    }

    /// Light falling off from a point: solid near it, dithered further out.
    fn glow(&mut self, cx: i32, cy: i32, r: i32, c: Color, strength: f32) {
        for yy in cy - r..=cy + r {
            for xx in cx - r..=cx + r {
                let d = (((xx - cx).pow(2) + (yy - cy).pow(2)) as f32).sqrt();
                if d > r as f32 || (d > r as f32 * 0.55 && (xx + yy) % 2 != 0) {
                    continue;
                }
                self.tint(xx, yy, c, strength * (1.0 - d / r as f32));
            }
        }
    }

    fn disc(&mut self, cx: i32, cy: i32, r: i32, c: Color) {
        for yy in cy - r..=cy + r {
            for xx in cx - r..=cx + r {
                if ((xx - cx).pow(2) + (yy - cy).pow(2)) as f32 <= (r * r) as f32 + 0.6 {
                    self.px(xx, yy, c);
                }
            }
        }
    }

    /// The canvas as RGBA, each cell `k` pixels square.
    fn bake(&self, k: u32) -> ImageData {
        let (w, h) = (self.w as u32 * k, self.h as u32 * k);
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..self.h {
            let start = out.len();
            for x in 0..self.w {
                let c = self.cells[(y * self.w + x) as usize];
                for _ in 0..k {
                    out.extend_from_slice(&[c.r, c.g, c.b, 255]);
                }
            }
            let row = out[start..].to_vec();
            for _ in 1..k {
                out.extend_from_slice(&row);
            }
        }
        ImageData::from_rgba8(out, w, h)
    }
}

/// The same scatter every time: stars and grass must not move between frames.
struct Scatter(u32);

impl Scatter {
    fn next(&mut self, below: i32) -> i32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        #[allow(clippy::cast_possible_wrap)]
        let v = ((self.0 >> 8) % below.max(1).unsigned_abs()) as i32;
        v
    }
}

/// `v` of the way along `extent`, in cells.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn at(extent: i32, v: f32) -> i32 {
    (extent as f32 * v) as i32
}

fn tree(g: &mut Grid, x: i32, base: i32, big: bool) {
    let (trunk, trunk_shade) = (hex(0x004A_3628), hex(0x002E_2118));
    let (leaf, lit, shade, shine) =
        (hex(0x001E_5A3A), hex(0x002E_8A58), hex(0x0014_3E2A), hex(0x004C_B878));
    let widths: &[i32] = if big { &[2, 4, 5, 6, 6, 6, 5, 4, 2] } else { &[2, 3, 4, 4, 3, 2] };
    let th = if big { 5 } else { 4 };
    g.fill(x - 1, base - th, 2, th, trunk);
    g.fill(x, base - th, 1, th, trunk_shade);
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
    let top = base - th - widths.len() as i32 + 2;
    for (i, wd) in (0_i32..).zip(widths.iter().copied()) {
        g.fill(x - wd, top + i, wd * 2, 1, leaf);
        g.fill(x - wd, top + i, (wd - 1).max(1), 1, lit);
        g.fill(x + wd - (wd / 2).max(1), top + i, (wd / 2).max(1), 1, shade);
        if i < 3 {
            g.px(x - wd + 1, top + i, shine);
        }
    }
    g.px(x - 1, top + 3, shine);
    g.px(x + 1, top + 5, leaf);
    g.px(x - 3, top + 5, leaf);
    g.fill(x - 3, base, 7, 1, hex(0x000A_100C));
}

fn lamp(g: &mut Grid, x: i32, base: i32, height: i32) {
    let (post, post_lit) = (hex(0x0023_2B27), hex(0x003A_4640));
    g.glow(x, base - height - 1, 9, AMBER, 0.42);
    // The pool of light it throws on the ground.
    for dy in 0..5 {
        let w = 7 - dy;
        for xx in x - w..=x + w {
            if (xx + dy) % 2 == 0 {
                g.tint(xx, base + dy, AMBER, 0.16);
            }
        }
    }
    g.fill(x, base - height, 1, height, post);
    g.px(x, base - height + 2, post_lit);
    g.fill(x - 1, base - 1, 3, 1, post);
    g.fill(x - 2, base - height - 4, 5, 1, post);
    g.fill(x - 1, base - height - 3, 3, 3, AMBER);
    g.px(x, base - height - 2, FLAME);
    g.fill(x - 1, base - height, 3, 1, post);
}

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::too_many_lines)]
fn world(w: i32, h: i32) -> Grid {
    let mut g = Grid::new(w, h, hex(0x0007_0B14));
    let hz = at(h, 0.55);

    // The sky: four bands of night, each dithered into the next.
    let bands = [
        (0, hex(0x0007_0B14)),
        (at(hz, 0.30), hex(0x000A_1120)),
        (at(hz, 0.58), hex(0x000E_182A)),
        (at(hz, 0.82), hex(0x0014_2238)),
    ];
    for (i, (y, c)) in bands.iter().copied().enumerate() {
        let until = bands.get(i + 1).map_or(hz, |next| next.0);
        g.fill(0, y, w, until - y, c);
        if i > 0 {
            g.checker(0, y - 2, w, 2, c);
        }
    }
    let mut stars = Scatter(7);
    for _ in 0..w * hz / 70 {
        let (x, y, k) = (stars.next(w), stars.next(at(hz, 0.78)), stars.next(10));
        g.px(x, y, if k > 7 { hex(0x00C8_D6F0) } else if k > 3 { hex(0x006C_7C9C) } else { hex(0x003A_4660) });
        if k == 9 {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                g.px(x + dx, y + dy, hex(0x004A_5878));
            }
        }
    }
    // The moon, its halo and its seas.
    let (mx, my) = (at(w, 0.78), at(h, 0.11));
    g.glow(mx, my, 11, hex(0x009F_B4E0), 0.22);
    g.disc(mx, my, 4, hex(0x00F2_F0D8));
    let sea = hex(0x00D6_D2B2);
    g.px(mx - 1, my - 1, sea);
    g.px(mx + 2, my + 1, sea);
    g.px(mx + 1, my - 2, hex(0x00E4_E0C4));
    g.fill(mx - 1, my + 2, 2, 1, sea);
    for (cx, cy, wd) in [(at(w, 0.22), at(hz, 0.38), 13), (at(w, 0.60), at(hz, 0.22), 9)] {
        g.fill(cx, cy, wd, 1, hex(0x001A_2840));
        g.fill(cx + 2, cy - 1, wd - 5, 1, hex(0x0022_344E));
        g.fill(cx + 3, cy + 1, wd - 4, 1, hex(0x0012_1C30));
    }
    // Far hills, then the treeline in front of them.
    for x in 0..w {
        let f = x as f32;
        let hill = (5.0 + 3.0 * (f * 0.07).sin() + 2.0 * (f * 0.19 + 1.0).sin()) as i32;
        g.fill(x, hz - hill, 1, hill, hex(0x000C_1524));
    }
    for x in 0..w {
        let f = x as f32;
        let wood = (3.0 + 1.5 * (f * 0.45).sin() + 1.2 * (f * 0.21 + 2.0).sin()) as i32;
        g.fill(x, hz - wood, 1, wood, hex(0x000A_1712));
    }
    // The ground and its grass.
    g.fill(0, hz, w, h - hz, hex(0x000F_1510));
    g.checker(0, hz, w, 2, hex(0x0015_221A));
    g.fill(0, hz + 2, w, 1, hex(0x0012_1B14));
    let mut grass = Scatter(31);
    for _ in 0..w * (h - hz) / 60 {
        let (x, y) = (grass.next(w), hz + 3 + grass.next(h - hz - 4));
        g.px(x, y, hex(0x001E_3324));
        g.px(x + 1, y - 1, hex(0x002A_4630));
    }
    // The path: wider as it comes nearer, cobbled in rows that grow with it.
    let cx = w / 2;
    let half_at = |y: i32| at(w, 0.05 + 0.27 * (y - hz) as f32 / (h - hz).max(1) as f32);
    for y in hz + 1..h {
        g.fill(cx - half_at(y), y, half_at(y) * 2, 1, hex(0x001A_211C));
    }
    let (mut y, mut row) = (hz + 2, 0);
    while y < h {
        let near = (y - hz) as f32 / (h - hz).max(1) as f32;
        let (half, sw, sh) = (half_at(y), 3 + (near * 5.0) as i32, 1 + (near * 2.2) as i32);
        let mut x = cx - half + if row % 2 == 0 { 0 } else { sw / 2 + 1 };
        while x + sw <= cx + half {
            g.fill(x, y, sw, sh, hex(0x002A_332C));
            g.fill(x, y, sw, 1, hex(0x003A_463C));
            if sh > 1 {
                g.fill(x + sw - 1, y + 1, 1, sh - 1, hex(0x001F_2721));
            }
            x += sw + 1;
        }
        y += sh + 1;
        row += 1;
    }
    // The north gate: two pillars, a lintel, and the lantern hung in it.
    let (stone, stone_lit, stone_dark) = (hex(0x003A_4250), hex(0x0056_6274), hex(0x0026_2C38));
    let (gw, gh) = (at(w, 0.11), 20);
    for sx in [cx - gw - 3, cx + gw] {
        g.fill(sx, hz - gh, 3, gh + 2, stone);
        g.fill(sx, hz - gh, 1, gh + 2, stone_lit);
        g.fill(sx + 2, hz - gh, 1, gh + 2, stone_dark);
        g.fill(sx - 1, hz - gh - 1, 5, 1, stone_lit);
        g.fill(sx - 1, hz + 1, 5, 1, stone_dark);
        let mut course = hz - gh + 4;
        while course < hz {
            g.fill(sx, course, 3, 1, stone_dark);
            course += 5;
        }
    }
    g.fill(cx - gw - 4, hz - gh - 4, gw * 2 + 8, 3, stone);
    g.fill(cx - gw - 4, hz - gh - 4, gw * 2 + 8, 1, stone_lit);
    g.fill(cx - gw - 4, hz - gh - 2, gw * 2 + 8, 1, stone_dark);
    g.fill(cx - gw - 2, hz - gh - 6, gw * 2 + 4, 2, stone_dark);
    g.fill(cx - gw - 2, hz - gh - 6, gw * 2 + 4, 1, stone);
    g.glow(cx, hz - gh + 3, 6, AMBER, 0.35);
    g.fill(cx, hz - gh - 1, 1, 2, stone_dark);
    g.fill(cx - 1, hz - gh + 1, 3, 3, AMBER);
    g.px(cx, hz - gh + 2, FLAME);

    tree(&mut g, at(w, 0.09), hz + 7, true);
    tree(&mut g, at(w, 0.27), hz + 3, false);
    tree(&mut g, at(w, 0.91), hz + 9, true);
    tree(&mut g, at(w, 0.74), hz + 2, false);
    let lamps = hz + at(h - hz, 0.30);
    lamp(&mut g, at(w, 0.20), lamps, 13);
    lamp(&mut g, at(w, 0.80), lamps, 13);
    let mut flies = Scatter(99);
    for _ in 0..7 {
        let (x, y) = (flies.next(w), hz - 6 + flies.next(at(h - hz, 0.5)));
        g.px(x, y, hex(0x00BF_FFD0));
        g.tint(x + 1, y, hex(0x007D_FFA8), 0.3);
        g.tint(x - 1, y, hex(0x007D_FFA8), 0.3);
    }
    g
}

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::too_many_lines)]
fn room(w: i32, h: i32) -> Grid {
    let mut g = Grid::new(w, h, hex(0x0010_161A));
    let floor = at(h, 0.88);
    // Wallpaper above the rail, panelling below it.
    for x in (0..w).step_by(6) {
        g.fill(x, 0, 1, floor, hex(0x0012_1A1F));
    }
    let rail = at(floor, 0.62);
    g.fill(0, rail, w, 1, hex(0x0018_222A));
    g.fill(0, rail + 1, w, floor - rail - 1, hex(0x000E_1418));
    for x in (3..w).step_by(6) {
        g.fill(x, rail + 1, 1, floor - rail - 1, hex(0x0011_1A20));
    }
    // Floorboards.
    g.fill(0, floor, w, h - floor, hex(0x0017_120E));
    g.fill(0, floor, w, 1, hex(0x003A_2E22));
    g.fill(0, floor - 1, w, 1, hex(0x0023_2B27));
    for (i, y) in (0_i32..).zip((floor + 3..h).step_by(3)) {
        g.fill(0, y, w, 1, hex(0x0010_0C09));
        let mut x = (i * 7) % 13;
        while x < w {
            g.px(x, y - 1, hex(0x0010_0C09));
            g.px(x, y - 2, hex(0x0010_0C09));
            x += 13;
        }
    }
    // The window: night over rooftops, a crescent, curtains.
    let (wx, wy, ww, wh) = (at(w, 0.06), at(h, 0.10), at(w, 0.26), at(h, 0.40));
    let (frame, frame_lit) = (hex(0x002A_3440), hex(0x0044_5264));
    let (night, dusk) = (hex(0x000B_1430), hex(0x0012_2048));
    g.fill(wx - 1, wy - 1, ww + 2, wh + 2, frame);
    g.fill(wx - 1, wy - 1, ww + 2, 1, frame_lit);
    g.fill(wx - 1, wy - 1, 1, wh + 2, frame_lit);
    g.fill(wx, wy, ww, wh, night);
    let low = at(wh, 0.6);
    g.fill(wx, wy + low, ww, wh - low, dusk);
    g.checker(wx, wy + low - 2, ww, 2, dusk);
    let mut stars = Scatter(5);
    for _ in 0..9 {
        let (x, y) = (wx + 1 + stars.next(ww - 2), wy + 1 + stars.next(at(wh, 0.55)));
        g.px(x, y, if stars.next(3) == 0 { hex(0x006C_7C9C) } else { hex(0x00C8_D6F0) });
    }
    let (mx, my) = (wx + at(ww, 0.72), wy + at(wh, 0.25));
    g.disc(mx, my, 2, hex(0x00F2_F0D8));
    g.disc(mx + 1, my - 1, 2, night);
    for x in wx..wx + ww {
        let roof = 2 + (1.5 * (x as f32 * 0.5).sin() + if (x / 5) % 2 == 0 { 0.0 } else { 1.5 }) as i32;
        g.fill(x, wy + wh - roof, 1, roof, hex(0x0007_0B18));
    }
    g.px(wx + 4, wy + wh - 2, AMBER);
    g.px(wx + at(ww, 0.6), wy + wh - 3, AMBER);
    g.fill(wx + ww / 2, wy, 1, wh, frame);
    g.fill(wx, wy + wh / 2, ww, 1, frame);
    g.fill(wx - 2, wy + wh + 1, ww + 4, 2, frame_lit);
    g.fill(wx - 2, wy + wh + 2, ww + 4, 1, frame);
    for sx in [wx - 3, wx + ww] {
        g.fill(sx, wy - 3, 3, wh + 7, hex(0x001E_4A3A));
        g.fill(sx, wy - 3, 1, wh + 7, hex(0x002C_6A52));
        g.fill(sx + 2, wy - 3, 1, wh + 7, hex(0x0014_3428));
    }
    g.fill(wx - 4, wy - 4, ww + 8, 1, hex(0x006A_5236));
    // A picture: a hill under a sun.
    let (px, py) = (at(w, 0.42), at(h, 0.08));
    g.fill(px, py, 18, 14, hex(0x006A_5236));
    g.fill(px, py, 18, 1, hex(0x008E_7248));
    g.fill(px, py, 1, 14, hex(0x008E_7248));
    g.fill(px + 2, py + 2, 14, 10, hex(0x006C_92E0));
    g.fill(px + 2, py + 8, 14, 4, hex(0x002E_8A58));
    g.fill(px + 2, py + 7, 6, 1, hex(0x002E_8A58));
    g.fill(px + 11, py + 6, 5, 2, hex(0x001E_5A3A));
    g.disc(px + 12, py + 4, 1, FLAME);
    // The shelf: books of different heights, and a plant.
    let (sy, sx0, sx1) = (at(h, 0.24), at(w, 0.64), at(w, 0.95));
    g.fill(sx0, sy, sx1 - sx0, 2, hex(0x004A_3A2A));
    g.fill(sx0, sy, sx1 - sx0, 1, hex(0x006A_5236));
    g.fill(sx0 + 2, sy + 2, 1, 3, hex(0x002E_2118));
    g.fill(sx1 - 3, sy + 2, 1, 3, hex(0x002E_2118));
    let mut x = sx0 + 2;
    for (c, tall, wide) in [
        (0x00FF_7A8C, 9, 3),
        (0x006C_92E0, 11, 2),
        (0x00F6_B95A, 8, 3),
        (0x007D_FFA8, 10, 2),
        (0x00B8_7AA9, 9, 3),
        (0x00E8_EEE8, 7, 2),
    ] {
        if x + wide >= sx1 - 9 {
            break;
        }
        let c = hex(c);
        g.fill(x, sy - tall, wide, tall, c);
        g.fill(x, sy - tall, 1, tall, mix(c, WHITE, 0.3));
        g.fill(x, sy - tall + 2, wide, 1, mix(c, BLACK, 0.35));
        x += wide + 1;
    }
    let pot = sx1 - 8;
    g.fill(pot, sy - 4, 5, 4, hex(0x00B8_663C));
    g.fill(pot, sy - 4, 5, 1, hex(0x00D8_8A5A));
    for (dx, dy) in [(1, -6), (2, -8), (3, -7), (0, -7), (4, -6), (2, -10), (1, -9), (3, -9)] {
        g.px(pot + dx, sy + dy, hex(0x002E_8A58));
    }
    g.px(pot + 2, sy - 9, hex(0x004C_B878));
    g.px(pot + 1, sy - 7, hex(0x004C_B878));
    // A floor lamp, and the light it puts on the wall.
    let (lx, shade) = (at(w, 0.93), at(h, 0.48));
    g.glow(lx - 1, at(h, 0.52), 14, AMBER, 0.30);
    g.fill(lx, at(h, 0.56), 1, floor - at(h, 0.56), hex(0x003A_4640));
    g.fill(lx - 2, floor - 1, 5, 1, hex(0x003A_4640));
    for (i, wd) in (0_i32..).zip([2, 3, 3, 4, 4]) {
        g.fill(lx - wd, shade + i, wd * 2 + 1, 1, if i < 2 { mix(AMBER, WHITE, 0.25) } else { AMBER });
    }
    g.fill(lx - 4, shade + 5, 9, 1, hex(0x00C0_8A3A));
    // An armchair with a cushion.
    let (ax, ay) = (at(w, 0.70), floor - 17);
    let (cloth, cloth_lit, cloth_dark) = (hex(0x0024_304A), hex(0x0033_446A), hex(0x0018_203A));
    g.fill(ax, ay, 17, 15, cloth);
    g.fill(ax, ay, 17, 1, cloth_lit);
    g.fill(ax, ay, 1, 15, cloth_lit);
    g.fill(ax + 2, ay + 8, 13, 3, cloth_lit);
    g.fill(ax + 2, ay + 11, 13, 1, cloth_dark);
    g.fill(ax - 2, ay + 6, 3, 9, cloth);
    g.fill(ax - 2, ay + 6, 3, 1, cloth_lit);
    g.fill(ax + 16, ay + 6, 3, 9, cloth_dark);
    g.fill(ax + 16, ay + 6, 3, 1, cloth);
    g.fill(ax, ay + 15, 2, 2, hex(0x002E_2118));
    g.fill(ax + 15, ay + 15, 2, 2, hex(0x002E_2118));
    g.fill(ax + 5, ay + 3, 6, 5, hex(0x007D_FFA8));
    g.fill(ax + 5, ay + 3, 6, 1, hex(0x00B8_FFD0));
    g.fill(ax + 6, ay + 5, 4, 1, hex(0x003E_A870));
    // The rug the twin stands on.
    let (rx0, rx1) = (at(w, 0.16), at(w, 0.62));
    let (rug, rug_lit) = (hex(0x004A_2A52), hex(0x007A_4A86));
    g.fill(rx0, floor + 3, rx1 - rx0, 5, rug);
    g.fill(rx0, floor + 3, rx1 - rx0, 1, rug_lit);
    g.fill(rx0, floor + 7, rx1 - rx0, 1, hex(0x002E_1A34));
    for x in (rx0 + 2..rx1 - 1).step_by(4) {
        g.px(x, floor + 5, AMBER);
        g.px(x + 2, floor + 5, rug_lit);
    }
    for x in (rx0..rx1).step_by(2) {
        g.px(x, floor + 8, rug_lit);
    }
    g
}

/// The scene for `place`, `cols × rows` cells.
#[must_use]
pub fn paint(place: Place, cols: i32, rows: i32) -> Grid {
    match place {
        Place::Room => room(cols.max(1), rows.max(1)),
        Place::World => world(cols.max(1), rows.max(1)),
    }
}

type BakeKey = (Place, i32, i32, u32);

thread_local! {
    /// Baked scenes. A handful: one per place, size and pixel density met.
    static BAKED: RefCell<HashMap<BakeKey, ImageData>> = RefCell::new(HashMap::new());
}

/// How many scenes are kept before the oldest sizes are let go: a phone
/// turned on its side and back again must not grow this for ever.
const KEEP: usize = 6;

fn baked(place: Place, cols: i32, rows: i32, k: u32) -> ImageData {
    BAKED.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(image) = cache.get(&(place, cols, rows, k)) {
            return image.clone();
        }
        if cache.len() >= KEEP {
            cache.clear();
        }
        let image = paint(place, cols, rows).bake(k);
        cache.insert((place, cols, rows, k), image.clone());
        image
    })
}

/// Device pixels per cell: a whole number, so a cell's edge is never blurred.
#[must_use]
pub fn pixels_per_cell(device_pixel_ratio: f32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let k = (PX * device_pixel_ratio).round() as u32;
    k.clamp(3, 12)
}

/// A pixel scene on the [`PX`] grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub place: Place,
    size: Size,
}

impl Scene {
    /// `place`, painted for `size` (snapped down to whole cells).
    #[must_use]
    pub fn new(place: Place, size: Size) -> Self {
        Self { place, size }
    }
}

impl Widget for Scene {
    fn debug_name(&self) -> &'static str {
        "Scene"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        #[allow(clippy::cast_possible_truncation)]
        let (cols, rows) = ((self.size.width / PX) as i32, (self.size.height / PX) as i32);
        if cols < 1 || rows < 1 {
            return SizedBox::shrink().into();
        }
        let ratio = ctx.inherit_or(ViewMetrics::default()).device_pixel_ratio;
        let image = baked(self.place, cols, rows, pixels_per_cell(ratio));
        #[allow(clippy::cast_precision_loss)]
        SizedBox::from_size(Size::new(cols as f32 * PX, rows as f32 * PX))
            .child(Image::new(image).fit(BoxFit::Fill))
            .into()
    }
}

vieww::widget::widget_node_from!(Scene);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_paints_the_same_every_time() {
        for place in [Place::Room, Place::World] {
            let (a, b) = (paint(place, 119, 100), paint(place, 119, 100));
            assert_eq!(a.cells, b.cells, "{place:?} moved between two paints");
        }
    }

    #[test]
    fn a_scene_fits_any_size_it_is_asked_for() {
        // From a watch-sized sliver to a tablet: no panic, and never one flat fill.
        for (cols, rows) in [(1, 1), (7, 5), (60, 50), (93, 78), (119, 186), (256, 300)] {
            for place in [Place::Room, Place::World] {
                let g = paint(place, cols, rows);
                assert_eq!(g.cells.len(), (cols * rows) as usize);
                if cols >= 60 {
                    let first = g.get(0, 0);
                    assert!(g.cells.iter().any(|c| *c != first), "{place:?} is blank");
                }
            }
        }
    }

    #[test]
    fn the_world_has_a_lit_gate_a_moon_and_a_night_sky() {
        let g = paint(Place::World, 119, 186);
        let hz = at(186, 0.55);
        assert_eq!(g.get(119 / 2, hz - 20 + 2), FLAME, "the gate's lantern is lit");
        assert_eq!(g.get(at(119, 0.78), at(186, 0.11)), hex(0x00F2_F0D8), "the moon is up");
        // The sky is night: nothing in its top rows is brighter than a star.
        let sky = (0..119).map(|x| g.get(x, 2)).filter(|c| c.r > 0xC8).count();
        assert_eq!(sky, 0);
    }

    #[test]
    fn a_cell_is_always_a_whole_number_of_device_pixels() {
        assert_eq!(pixels_per_cell(1.0), 3);
        assert_eq!(pixels_per_cell(2.0), 6);
        assert_eq!(pixels_per_cell(3.0), 9);
        assert_eq!(pixels_per_cell(2.625), 8);
        assert_eq!(pixels_per_cell(0.5), 3);
        let image = paint(Place::Room, 10, 8).bake(6);
        assert_eq!((image.width(), image.height()), (60, 48));
    }
}
