//! Path verbs to coverage: the scanline rasterizer.
//!
//! Spec §12.1: "scanline rasterizer with 4x4 supersampling ... nonzero
//! winding ... deliberately slow and deliberately simple; its job is to be
//! obviously right so the GPU can be measurably right." This is that
//! rasterizer. It backs every CPU fill in this crate — shapes, strokes
//! (already expanded to a fill outline by [`super::stroke`]), glyphs and
//! shadow masks all end here — so there is exactly one place nonzero winding
//! is decided, matching spec §1.3's "even-odd is not supported; the display
//! list resolves fills to nonzero winding only."
//!
//! # Why 4 vertical samples and analytic horizontal coverage, not 4x4 points
//!
//! A 4x4 point grid (16 point-in-polygon tests per pixel) and "4 scanlines
//! with exact horizontal span coverage" converge to the same answer for
//! straight edges and are both called "4x4" informally; this module takes the
//! second because it is exact in one axis instead of approximate in both, for
//! the same sample count.

use vieww_foundation::Rect;

use super::flatten::Polyline;

/// Vertical supersamples per pixel row (spec §12.1's "4x4": 4 here, and
/// exact analytic coverage — not a 4th sample — in the horizontal axis).
const SUBSAMPLES: usize = 4;
const SUBSAMPLE_WEIGHT: f32 = 1.0 / SUBSAMPLES as f32;
/// Offsets within a pixel row, centred, matching a standard box filter.
const SUBSAMPLE_OFFSETS: [f32; SUBSAMPLES] = [0.125, 0.375, 0.625, 0.875];

/// A rasterized coverage mask: `data[y * width + x]` is how much of pixel
/// `(x0 + x, y0 + y)` the shape covers, `0.0` to `1.0`.
#[derive(Debug, Clone)]
pub(crate) struct CoverageMask {
    pub(crate) x0: i32,
    pub(crate) y0: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) data: Vec<f32>,
}

impl CoverageMask {
    pub(crate) fn empty() -> Self {
        Self {
            x0: 0,
            y0: 0,
            width: 0,
            height: 0,
            data: Vec::new(),
        }
    }

    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// How many coverage values this mask holds — what a cache charges itself
    /// for holding one.
    #[must_use]
    pub(crate) fn data_len(&self) -> usize {
        self.data.len()
    }

    /// This whole mask, as a view, at the position it was rasterised at.
    #[must_use]
    pub(crate) fn view(&self) -> MaskView<'_> {
        MaskView {
            data: &self.data,
            stride: self.width as usize,
            offset: 0,
            x0: self.x0,
            y0: self.y0,
            width: self.width,
            height: self.height,
        }
    }

    /// This mask, translated by `(dx, dy)` device pixels and then narrowed to
    /// `limit`.
    ///
    /// A **translation**, not a placement: the mask keeps its own `x0`/`y0`,
    /// which for a glyph is where its ink sits relative to the origin it was
    /// rasterised at — above the baseline, and usually left of the pen. Treating
    /// those as zero and placing the mask at the caller's origin instead cuts
    /// the top off every glyph in the window, which is what it looks like.
    ///
    /// # Why a cached glyph needs both
    ///
    /// A rasterised glyph is reusable across every place the same glyph is
    /// drawn at the same sub-pixel phase — which is what makes caching it worth
    /// doing — but only if it can be *moved*, because the whole point is that
    /// the next occurrence is somewhere else. And it has to be narrowed,
    /// because the mask was rasterised with no clip (a clip differs between
    /// occurrences, so baking one in would make the entry unshareable) and the
    /// clip has to be applied on the way out instead.
    ///
    /// Returns `None` when nothing survives the narrowing, which is the common
    /// answer for a line of text scrolled past the edge of its pane.
    #[must_use]
    pub(crate) fn view_translated(&self, dx: i32, dy: i32, limit: Rect) -> Option<MaskView<'_>> {
        if self.is_empty() {
            return None;
        }
        let x0 = self.x0 + dx;
        let y0 = self.y0 + dy;
        let x1 = x0 + self.width as i32;
        let y1 = y0 + self.height as i32;
        let lx0 = limit.left.floor().max(x0 as f32) as i32;
        let ly0 = limit.top.floor().max(y0 as f32) as i32;
        let lx1 = limit.right.ceil().min(x1 as f32) as i32;
        let ly1 = limit.bottom.ceil().min(y1 as f32) as i32;
        if lx1 <= lx0 || ly1 <= ly0 {
            return None;
        }
        let stride = self.width as usize;
        let offset = (ly0 - y0) as usize * stride + (lx0 - x0) as usize;
        Some(MaskView {
            data: &self.data,
            stride,
            offset,
            x0: lx0,
            y0: ly0,
            width: (lx1 - lx0) as u32,
            height: (ly1 - ly0) as u32,
        })
    }

    #[must_use]
    pub(crate) fn coverage_at(&self, x: i32, y: i32) -> f32 {
        if x < self.x0 || y < self.y0 {
            return 0.0;
        }
        let (dx, dy) = ((x - self.x0) as u32, (y - self.y0) as u32);
        if dx >= self.width || dy >= self.height {
            return 0.0;
        }
        self.data[(dy * self.width + dx) as usize]
    }

    /// The coverage of `len` pixels of row `y` starting at column `x`, as one
    /// slice — or `None` when any of them is off the mask, where
    /// [`coverage_at`](Self::coverage_at) answers nothing a pixel at a time.
    /// For a caller that walks a row: one bounds decision instead of four per
    /// pixel.
    #[must_use]
    pub(crate) fn row_span(&self, x: i32, y: i32, len: usize) -> Option<&[f32]> {
        if x < self.x0 || y < self.y0 {
            return None;
        }
        let (dx, dy) = ((x - self.x0) as usize, (y - self.y0) as usize);
        if dy >= self.height as usize || dx + len > self.width as usize {
            return None;
        }
        let start = dy * self.width as usize + dx;
        self.data.get(start..start + len)
    }
}

/// A rectangular window onto a [`CoverageMask`]'s pixels, positioned in device
/// space independently of where the mask was rasterised.
///
/// The compositing methods on `Target` take one of these rather than a
/// `&CoverageMask` so that a mask can be reused at a different position and
/// under a different clip without copying its pixels — see
/// [`CoverageMask::view_at`], and `native/glyph_raster.rs` for what needs that.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MaskView<'a> {
    /// The whole mask's coverage values.
    data: &'a [f32],
    /// How many values make up one row of `data`.
    stride: usize,
    /// Where in `data` this view's first row starts.
    offset: usize,
    pub(crate) x0: i32,
    pub(crate) y0: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl MaskView<'_> {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Row `dy` of this view, exactly `width` values wide.
    #[must_use]
    pub(crate) fn row(&self, dy: u32) -> &[f32] {
        let start = self.offset + dy as usize * self.stride;
        &self.data[start..start + self.width as usize]
    }
}

/// A rectangle's or rounded rectangle's coverage as three bands: the rows
/// above and below as ordinary masks, and the middle — every row of which
/// is the same — as that one row.
///
/// The middle band is most of a card, a pill or a row background, and as a
/// [`CoverageMask`] it was that one row copied `height` times into a fresh
/// zeroed buffer of `width × height` floats, then read back once by the
/// composite — 2.3 MB written and read for a 970×600 card at 2.75x, every
/// time it repainted. Composited straight from the row
/// ([`views`](Self::views): a view of stride zero), each pixel meets the
/// same coverage value through the same `composite_flat` arithmetic, so the
/// bytes are the ones the materialised mask gave. [`assemble`](Self::assemble)
/// builds that mask, and is what [`rect_mask`] and [`rrect_mask`] return —
/// so every test of those holds these bands too.
#[derive(Debug, Clone)]
pub(crate) struct BandedMask {
    /// Rows from the mask's top to the middle band's.
    pub(crate) top: CoverageMask,
    /// The middle band's one row, `top.width` values.
    pub(crate) full: Vec<f32>,
    /// The middle band's rows, half-open, device `y`.
    pub(crate) middle: (i32, i32),
    /// Rows from the middle band's bottom to the mask's.
    pub(crate) bottom: CoverageMask,
}

impl BandedMask {
    /// The whole mask's device bounds, `(x0, y0, x1, y1)` half-open.
    #[must_use]
    pub(crate) fn bounds(&self) -> (i32, i32, i32, i32) {
        let x0 = self.top.x0;
        (
            x0,
            self.top.y0,
            x0 + self.top.width as i32,
            self.bottom.y0 + self.bottom.height as i32,
        )
    }

    /// The three bands as views, top to bottom, the middle one reading its
    /// single row for every row.
    #[must_use]
    pub(crate) fn views(&self) -> [MaskView<'_>; 3] {
        let middle = MaskView {
            data: &self.full,
            stride: 0,
            offset: 0,
            x0: self.top.x0,
            y0: self.middle.0,
            width: self.top.width,
            height: (self.middle.1 - self.middle.0).max(0) as u32,
        };
        [self.top.view(), middle, self.bottom.view()]
    }

    /// The mask the bands describe, materialised.
    #[must_use]
    pub(crate) fn assemble(self) -> CoverageMask {
        let width = self.top.width as usize;
        let (x0, y0, _, y1) = self.bounds();
        let height = (y1 - y0) as u32;
        let mut data = vec![0.0f32; width * height as usize];
        let top = self.top.data.len();
        data[..top].copy_from_slice(&self.top.data);
        let middle_rows = (self.middle.1 - self.middle.0).max(0) as usize;
        for row in data[top..top + middle_rows * width].chunks_exact_mut(width.max(1)) {
            row.copy_from_slice(&self.full);
        }
        data[top + middle_rows * width..].copy_from_slice(&self.bottom.data);
        CoverageMask {
            x0,
            y0,
            width: width as u32,
            height,
            data,
        }
    }
}

/// How many sub-columns one pixel is split into for LCD coverage: the three
/// RGB stripes a colour display lays out horizontally.
pub(crate) const LCD_SUBPIXELS: usize = 3;

/// LCD-subpixel coverage: [`CoverageMask`]'s answer at three times the
/// horizontal resolution.
///
/// `data[(y * width + x) * 3 + channel]` is how much of sub-column
/// `channel` (0=R, 1=G, 2=B, left to right) of pixel `(x0 + x, y0 + y)` the
/// shape covers. A display's sub-pixels are physically ordered R-G-B across a
/// pixel, which is what makes per-channel coverage sharper than per-pixel
/// coverage: a vertical stem whose left edge sits at the pixel's centre
/// covers the B stripe fully and the R stripe not at all, and a grayscale
/// rasterizer has to average that into one number for all three.
///
/// # The one identity this mask is built to keep
///
/// The three channels of a pixel average to exactly what [`CoverageMask`]
/// holds for the same shape at the same position — both are analytic span
/// coverage, one summed over thirds of a pixel and one over the whole pixel —
/// so `(r + g + b) / 3 == gray`, per pixel, for any shape. That identity is
/// what lets an LCD rasteriser live beside the grayscale one without a second
/// definition of "correct", and `lcd_channels_average_to_the_gray_coverage`
/// asserts it. It is also the fallback: composite an LCD mask with all three
/// channels equal and the arithmetic is the gray path's, bit for bit.
#[derive(Debug, Clone)]
pub(crate) struct LcdMask {
    pub(crate) x0: i32,
    pub(crate) y0: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Three values per pixel, RGB-interleaved: see the type documentation.
    pub(crate) data: Vec<f32>,
}

impl LcdMask {
    pub(crate) fn empty() -> Self {
        Self {
            x0: 0,
            y0: 0,
            width: 0,
            height: 0,
            data: Vec::new(),
        }
    }

    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// How many coverage values this mask holds — the cache-budget cost.
    #[must_use]
    pub(crate) fn data_len(&self) -> usize {
        self.data.len()
    }

    /// The three channel coverages at pixel `(x, y)`, or `[0; 3]` outside.
    ///
    /// Test-only because the renderer composites through [`LcdMaskView`]
    /// rows, not through per-pixel reads — the assertions that need this
    /// accessor are the ones proving what the channels hold.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn coverage_at(&self, x: i32, y: i32) -> [f32; LCD_SUBPIXELS] {
        if x < self.x0 || y < self.y0 {
            return [0.0; LCD_SUBPIXELS];
        }
        let (dx, dy) = ((x - self.x0) as u32, (y - self.y0) as u32);
        if dx >= self.width || dy >= self.height {
            return [0.0; LCD_SUBPIXELS];
        }
        let base = ((dy * self.width + dx) as usize) * LCD_SUBPIXELS;
        [self.data[base], self.data[base + 1], self.data[base + 2]]
    }

    /// [`CoverageMask::view_translated`](CoverageMask::view_translated) for
    /// this mask: translated by `(dx, dy)` device pixels, narrowed to
    /// `limit`, with the same reuse-at-another-position contract.
    #[must_use]
    pub(crate) fn view_translated(&self, dx: i32, dy: i32, limit: Rect) -> Option<LcdMaskView<'_>> {
        if self.is_empty() {
            return None;
        }
        let x0 = self.x0 + dx;
        let y0 = self.y0 + dy;
        let x1 = x0 + self.width as i32;
        let y1 = y0 + self.height as i32;
        let lx0 = limit.left.floor().max(x0 as f32) as i32;
        let ly0 = limit.top.floor().max(y0 as f32) as i32;
        let lx1 = limit.right.ceil().min(x1 as f32) as i32;
        let ly1 = limit.bottom.ceil().min(y1 as f32) as i32;
        if lx1 <= lx0 || ly1 <= ly0 {
            return None;
        }
        let stride = self.width as usize * LCD_SUBPIXELS;
        let offset = (ly0 - y0) as usize * stride + (lx0 - x0) as usize * LCD_SUBPIXELS;
        Some(LcdMaskView {
            data: &self.data,
            stride,
            offset,
            x0: lx0,
            y0: ly0,
            width: (lx1 - lx0) as u32,
            height: (ly1 - ly0) as u32,
        })
    }
}

/// [`MaskView`], over an [`LcdMask`]: three coverage values per pixel.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LcdMaskView<'a> {
    data: &'a [f32],
    /// Values per mask row: `3 * width`.
    stride: usize,
    offset: usize,
    pub(crate) x0: i32,
    pub(crate) y0: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl LcdMaskView<'_> {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Row `dy` of this view, exactly `3 * width` values wide, RGB per pixel.
    #[must_use]
    pub(crate) fn row(&self, dy: u32) -> &[f32] {
        let start = self.offset + dy as usize * self.stride;
        &self.data[start..start + self.width as usize * LCD_SUBPIXELS]
    }
}

/// `repr(C)` so the interpolation kernel can load an edge's first four
/// floats - `x0, y0, x1, y1` - as one 128-bit register: the field order the
/// declaration happens to have, made a guarantee (`native::simd`'s `load`
/// does the same with `Premul`).
#[repr(C)]
pub(super) struct Edge {
    pub(super) x0: f32,
    pub(super) y0: f32,
    pub(super) x1: f32,
    pub(super) y1: f32,
    /// The edge's vertical span, lowest first — `y0`/`y1` in whichever order
    /// puts the smaller one first. Precomputed because the scanline loop asks
    /// for it several times per row per edge, and because the active-edge
    /// table below sorts and retires edges on exactly these two numbers.
    pub(super) ymin: f32,
    pub(super) ymax: f32,
    /// +1 if the edge runs downward (y increasing), -1 if upward. Zero-length
    /// (in y) edges never reach here — see [`edges_from`].
    pub(super) winding: i32,
}

pub(super) fn edges_from(polylines: &[Polyline]) -> Vec<Edge> {
    let mut edges = Vec::new();
    for line in polylines {
        let points = &line.points;
        if points.len() < 2 {
            continue;
        }
        // Fill always closes: an open contour is closed with an implicit
        // segment back to its start, which is what "nonzero winding" means
        // for a shape whose outline was never explicitly closed.
        let n = points.len();
        for i in 0..n {
            let (x0, y0) = points[i];
            let (x1, y1) = points[(i + 1) % n];
            if (y0 - y1).abs() < f32::EPSILON {
                continue; // horizontal edges never cross a scanline
            }
            let winding = if y1 > y0 { 1 } else { -1 };
            let (ymin, ymax) = if y0 < y1 { (y0, y1) } else { (y1, y0) };
            edges.push(Edge {
                x0,
                y0,
                x1,
                y1,
                ymin,
                ymax,
                winding,
            });
        }
    }
    edges
}

// How many coverage passes have run, this thread: `rasterize`'s scanline
// walk and the rectangle and rounded-rectangle band builders. Test-only instrumentation: it exists so `native/instancing.rs`'s
// pillar-D tests can *measure* the rasterization-work reduction batching
// gives, rather than only asserting it by construction (calling `rasterize`
// once vs. in a loop). A plain comment, not a doc comment: rustdoc has
// nothing to attach a doc comment to on a macro invocation.
#[cfg(test)]
thread_local! {
    static RASTERIZE_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn rasterize_call_count() -> usize {
    RASTERIZE_CALLS.with(std::cell::Cell::get)
}

#[cfg(test)]
pub(crate) fn reset_rasterize_call_count() {
    RASTERIZE_CALLS.with(|c| c.set(0));
}

/// A rounded rectangle in device space, recognized before rasterization —
/// see [`rrect_mask`] for what it is used for.
///
/// `ry` is the corner extent **in the y axis** (device pixels), because that
/// is the axis the middle-band split is measured along: rows between the
/// corner zones cross only the two vertical straight edges. A transform that
/// scales the axes differently makes the corners elliptical and the extent
/// per axis different, and the y extent is the one this struct exists to
/// carry; the x extent only decides where the corner bands' walk wanders,
/// which is the walk's own business.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RoundedRect {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
    /// Corner extent, device pixels, measured down the y axis.
    pub(crate) ry: f32,
}

/// Rasterize `polylines` (device space) into a coverage mask, clipped to
/// `clip_bounds` (also device space, already the intersection of every clip
/// and the target surface — see `compositor::ClipStack`).
pub(crate) fn rasterize(polylines: &[Polyline], clip_bounds: Rect) -> CoverageMask {
    // **The axis-aligned rectangle does not need a scanline pass.**
    //
    // It is also, by a wide margin, the most common shape a user interface
    // draws: every panel, every divider, every row background, every table
    // cell, every solid button face — and, through `native/clip.rs`, every
    // rectangular clip, which the studio's shell alone pushes dozens of per
    // frame. The general path built four `Edge`s for it, sorted them, walked an
    // active-edge table over every pixel row, sorted a two-element crossings
    // list four times per row, and allocated a zeroed `f32` buffer to write the
    // answer into — to compute a function that is separable and closed-form.
    //
    // [`rect_mask`] computes that closed form. It is not an approximation of
    // what the scanline pass produces: it reproduces the same
    // four-subsample vertical quantisation and the same exact horizontal
    // coverage, deliberately, so a rectangle rasterised either way is the same
    // bytes — see `the_rect_fast_path_matches_the_scanline_pass` below, which
    // asserts exactly that over a sweep of sub-pixel offsets.
    //
    // A rectangle is counted as a coverage pass by `rect_bands` (which
    // `paint_shape` may also reach directly), every other shape here.
    if let Some(rect) = axis_aligned_rect(polylines) {
        return rect_mask(rect, clip_bounds);
    }
    #[cfg(test)]
    RASTERIZE_CALLS.with(|c| c.set(c.get() + 1));
    let request = process_raster_thread_request();
    rasterize_pieces(polylines, clip_bounds)
        .unwrap_or_else(|| rasterize_general(polylines, clip_bounds, request))
}

/// A stroke, or any other union of simple pieces, without the edge walk.
///
/// `super::stroke` hands over a quad for every segment and a sixteen-sided
/// disc for every round join and cap. A 32-point sparkline is 65 such pieces
/// and 640 edges, and the general walk sorts all 640, keeps the 20-60 that
/// span a scanline in order, and counts winding through them: 60% of a
/// market-watch storm's frame planning (callgrind, 2026-12-29), and the reason
/// that plan took 9-14 ms on a Redmi Note 7.
///
/// But a piece that goes down one side and up the other crosses a scanline
/// exactly twice, so on it the piece *is* one interval; and when every piece
/// winds the same way their winding numbers only add, so "nonzero" is the union
/// of the intervals. This computes that: each piece's intervals from its own
/// edges, with the walk's own crossing formula, then each scanline's few
/// intervals merged.
///
/// `None` whenever that reasoning does not hold — a piece that turns back in
/// `y`, pieces of both orientations (a glyph's counter), a scanline a piece
/// does not cross exactly twice — and the caller walks the edges as before.
fn rasterize_pieces(polylines: &[Polyline], clip_bounds: Rect) -> Option<CoverageMask> {
    // One big simple shape is long spans, not many edges: the walk splits its
    // rows across the pool, and this would not.
    if polylines.len() < 2 || clip_bounds.is_empty() {
        return None;
    }
    let mut orientation = 0.0f32;
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    let mut crossings = 0.0f32;
    for line in polylines {
        let area = piece_orientation(&line.points)?;
        if orientation * area < 0.0 {
            return None;
        }
        if area != 0.0 {
            orientation = area.signum();
        }
        let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
        for &(x, y) in &line.points {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
        min_y = min_y.min(top);
        max_y = max_y.max(bottom);
        crossings += (bottom - top) * SUBSAMPLES as f32 + 1.0;
    }
    // Finite, and few enough to hold.
    if !(max_x - min_x).is_finite() || crossings > 4.0e6 {
        return None;
    }
    let bx0 = min_x.floor().max(clip_bounds.left) as i32;
    let bx1 = max_x.ceil().min(clip_bounds.right) as i32;
    let by0 = min_y.floor().max(clip_bounds.top) as i32;
    let by1 = max_y.ceil().min(clip_bounds.bottom) as i32;
    if bx1 <= bx0 || by1 <= by0 {
        return Some(CoverageMask::empty());
    }
    let (width, height) = ((bx1 - bx0) as u32, (by1 - by0) as u32);

    // Scanline `s` of the mask is row `s / 4`'s subsample `s % 4`.
    let scanlines = height as usize * SUBSAMPLES;
    let at = |s: usize| (by0 + (s / SUBSAMPLES) as i32) as f32 + SUBSAMPLE_OFFSETS[s % SUBSAMPLES];
    // The first scanline at or below `y`: an estimate, then the exact test.
    let first = |y: f32| {
        let guess = ((y - by0 as f32) * SUBSAMPLES as f32 - 1.0).clamp(0.0, scanlines as f32);
        let mut s = guess as usize;
        while s < scanlines && at(s) < y {
            s += 1;
        }
        s
    };

    // Every piece's intervals: `(scanline, left, right)`.
    let mut found: Vec<(u32, f32, f32)> = Vec::with_capacity(crossings as usize);
    let mut sides: Vec<[f32; 2]> = Vec::new();
    for line in polylines {
        let points = &line.points;
        if piece_orientation(points) == Some(0.0) {
            continue;
        }
        let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
        for &(_, y) in points {
            top = top.min(y);
            bottom = bottom.max(y);
        }
        let (from, to) = (first(top), first(bottom));
        if from >= to {
            continue;
        }
        sides.clear();
        sides.resize(to - from, [f32::NAN; 2]);
        for i in 0..points.len() {
            let (x0, y0) = points[i];
            let (x1, y1) = points[(i + 1) % points.len()];
            if (y0 - y1).abs() < f32::EPSILON {
                continue;
            }
            let down = y1 > y0;
            let (ymin, ymax) = if down { (y0, y1) } else { (y1, y0) };
            for s in first(ymin)..scanlines {
                let sy = at(s);
                if sy >= ymax {
                    break;
                }
                let t = (sy - y0) / (y1 - y0);
                let side = &mut sides[s - from][usize::from(!down)];
                if !side.is_nan() {
                    return None;
                }
                *side = x0 + t * (x1 - x0);
            }
        }
        for (i, &[down, up]) in sides.iter().enumerate() {
            // Down on the left is one winding, up on the left the other; the
            // piece's own area says which this one is.
            let (left, right) = if orientation > 0.0 {
                (up, down)
            } else {
                (down, up)
            };
            if left < right {
                found.push(((from + i) as u32, left, right));
            } else if left > right + 1.0e-3 || left.is_nan() || right.is_nan() {
                return None;
            }
        }
    }

    // By scanline, keeping each one's intervals together.
    let mut starts = vec![0u32; scanlines + 1];
    for &(s, ..) in &found {
        starts[s as usize + 1] += 1;
    }
    for s in 0..scanlines {
        starts[s + 1] += starts[s];
    }
    let mut next = starts.clone();
    let mut intervals = vec![(0.0f32, 0.0f32); found.len()];
    for &(s, left, right) in &found {
        let slot = &mut next[s as usize];
        intervals[*slot as usize] = (left, right);
        *slot += 1;
    }

    let mut data = vec![0.0f32; width as usize * height as usize];
    let mut row = vec![0.0f32; width as usize];
    let mut touched = NOTHING;
    for (y, dest) in data.chunks_exact_mut(width as usize).enumerate() {
        for s in y * SUBSAMPLES..(y + 1) * SUBSAMPLES {
            let line = &mut intervals[starts[s] as usize..starts[s + 1] as usize];
            line.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut line = line.iter().copied().peekable();
            while let Some((left, mut right)) = line.next() {
                while let Some((_, end)) = line.next_if(|&(start, _)| start <= right) {
                    right = right.max(end);
                }
                let wrote = accumulate_span(&mut row, bx0, width, left, right);
                touch(&mut touched, &wrote);
            }
        }
        finish_row(&mut row, &mut touched, dest);
    }
    Some(CoverageMask {
        x0: bx0,
        y0: by0,
        width,
        height,
        data,
    })
}

/// Twice the signed area of a piece that goes down once and up once; zero for
/// one that covers nothing (a segment of no length, the join of two segments
/// in line), and `None` for one that turns back in `y` or whose area cancels.
fn piece_orientation(points: &[(f32, f32)]) -> Option<f32> {
    let (ox, oy) = *points.first()?;
    if points.iter().all(|p| p.0 == ox) || points.iter().all(|p| p.1 == oy) {
        return Some(0.0);
    }
    if points.len() < 3 {
        return None;
    }
    let mut area = 0.0f32;
    let mut turns = 0;
    let mut heading = 0i8;
    let mut first = 0i8;
    // Taken about the first point: a piece is small and may be far from the
    // origin.
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        area += (a.0 - ox) * (b.1 - oy) - (b.0 - ox) * (a.1 - oy);
        if (a.1 - b.1).abs() < f32::EPSILON {
            continue;
        }
        let now = if b.1 > a.1 { 1 } else { -1 };
        if heading == 0 {
            first = now;
        } else if now != heading {
            turns += 1;
        }
        heading = now;
    }
    turns += u32::from(heading != first);
    (turns == 2 && area.is_finite() && (area != 0.0 || points.len() == 3)).then_some(area)
}

/// One accumulated row into the mask, and `row` and `touched` cleared for the
/// next.
///
/// **Only what the spans wrote.** `dest` starts zeroed and a thin stroke — a
/// sparkline — covers a few pixels of a row two hundred wide.
fn finish_row(row: &mut [f32], touched: &mut std::ops::Range<usize>, dest: &mut [f32]) {
    let span = std::mem::replace(touched, NOTHING);
    if span.is_empty() {
        return;
    }
    for (d, s) in dest[span.clone()].iter_mut().zip(&mut row[span]) {
        *d = (*s * SUBSAMPLE_WEIGHT).clamp(0.0, 1.0);
        *s = 0.0;
    }
}

/// No columns, for [`touch`] to grow.
#[expect(clippy::reversed_empty_ranges, reason = "empty until it is grown")]
const NOTHING: std::ops::Range<usize> = usize::MAX..0;

/// Grow `touched` to hold what a span wrote.
fn touch(touched: &mut std::ops::Range<usize>, wrote: &std::ops::Range<usize>) {
    if !wrote.is_empty() {
        touched.start = touched.start.min(wrote.start);
        touched.end = touched.end.max(wrote.end);
    }
}

/// A rounded rectangle's mask, closed-form in the middle and walked at the
/// corners — see [`rasterize`]'s module-level note and the `RoundedRect` doc.
///
/// # What this is
///
/// A rounded rect is a rectangle with four short busy rows top and bottom:
/// every row between the corner zones crosses exactly the two vertical
/// straight edges, so its four subsamples each accumulate the same `[left,
/// right]` span. Walking those rows — the active-edge table, the crossings
/// sort, four `accumulate_span` passes over the row's whole width, then the
/// quartering pass — computes a function that is one row of horizontal
/// coverage, computed once and copied. That row is built by running
/// `accumulate_span` four times into a scratch row and quartering it, **the
/// same operations in the same order the walk performs them**, so a middle row
/// produced here is bit-for-bit the row the walk would have written; the
/// corner-band rows are not reproduced at all — they *are* the walk, run over
/// just those rows through [`rasterize_row_range`].
///
/// # Why the whole mask still matches the general walk
///
/// The guarantee is structural, not approximate:
///
/// * the rectangle and the corner radii come from
///   [`Path::as_rounded_rect`](vieww_foundation::Path::as_rounded_rect),
///   which read them off the straight-edge verbs exactly and verified the
///   corner cubics' control points stay inside their corner squares — so the
/// * middle rows are exactly the four-subsamples-inside-the-corner-zones
///   rows, each of which crosses the two vertical edges at `left` and
///   `right` bit for bit (they are the flattened straight-edge points), and
///
/// * the corner bands are computed by the walk on the same edges with the
///   same admission order, which is what `rasterize_row_range` with
///   `pending = 0` is.
///
/// `the_rounded_rect_fast_path_matches_the_scanline_pass` below asserts the
/// whole-mask byte equality over a sweep of sizes, radii and sub-pixel
/// offsets, for exactly the reason `the_rect_fast_path_matches_the_scanline
/// _pass` does for rectangles.
pub(crate) fn rrect_mask(
    rrect: RoundedRect,
    polylines: &[Polyline],
    clip_bounds: Rect,
) -> CoverageMask {
    rrect_bands(rrect, polylines, clip_bounds)
        .map_or_else(CoverageMask::empty, BandedMask::assemble)
}

/// [`rrect_mask`] as its three bands, the middle one not materialised —
/// see [`BandedMask`]. `None` where `rrect_mask` returns an empty mask.
pub(crate) fn rrect_bands(
    rrect: RoundedRect,
    polylines: &[Polyline],
    clip_bounds: Rect,
) -> Option<BandedMask> {
    #[cfg(test)]
    RASTERIZE_CALLS.with(|c| c.set(c.get() + 1));
    let edges = edges_from(polylines);
    if edges.is_empty() || clip_bounds.is_empty() {
        return None;
    }

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for edge in &edges {
        min_x = min_x.min(edge.x0).min(edge.x1);
        max_x = max_x.max(edge.x0).max(edge.x1);
        min_y = min_y.min(edge.y0).min(edge.y1);
        max_y = max_y.max(edge.y0).max(edge.y1);
    }

    let bx0 = min_x.floor().max(clip_bounds.left) as i32;
    let bx1 = max_x.ceil().min(clip_bounds.right) as i32;
    let by0 = min_y.floor().max(clip_bounds.top) as i32;
    let by1 = max_y.ceil().min(clip_bounds.bottom) as i32;
    if bx1 <= bx0 || by1 <= by0 {
        return None;
    }
    let width = (bx1 - bx0) as u32;

    // **The full row, exactly as the walk writes it.** The walk zeroes its row
    // buffer, accumulates the `[left, right]` span once per subsample, then
    // quarters and clamps; running the same accumulation the same number of
    // times over the same scratch and then quartering is the same sequence of
    // float operations on the same values, so the bytes cannot differ. (For
    // the interior pixels this is `1.0` after four exact `+1.0`s — the case
    // `accumulate_span` already specialises with a slice add.)
    let mut hrow = vec![0.0f32; width as usize];
    for _ in 0..SUBSAMPLES {
        accumulate_span(&mut hrow, bx0, width, rrect.left, rrect.right);
    }
    let full: Vec<f32> = hrow
        .iter()
        .map(|c| (c * SUBSAMPLE_WEIGHT).clamp(0.0, 1.0))
        .collect();

    // **The middle band.** A row belongs to it when every one of its four
    // subsamples lies at or beyond the corner zones' edge — `py + 0.125 >=
    // top + ry` and `py + 0.875 <= bottom - ry` — because there, and only
    // there, the shape's boundary is exactly the two vertical straight edges
    // and the span is `[left, right]`.
    let mid0 = ((((rrect.top + rrect.ry) - SUBSAMPLE_OFFSETS[0]).ceil()) as i32)
        .max(by0)
        .min(by1);
    let mid1 = ((((rrect.bottom - rrect.ry) - SUBSAMPLE_OFFSETS[SUBSAMPLES - 1]).floor()) as i32)
        .max(by0 - 1)
        .min(by1)
        + 1;
    let mid1 = mid1.max(mid0).min(by1);

    // **The corner bands: the walk itself**, over just those rows. `pending =
    // 0` re-admits the edges from scratch, which is the membership and order
    // the serial walk would have had at those rows anyway (the `retain` below
    // the admission loop retires the same edges it retires); the serial path
    // calls this with `pending = 0` for the same reason.
    let mut order: Vec<usize> = (0..edges.len()).collect();
    order.sort_unstable_by(|&a, &b| edges[a].ymin.total_cmp(&edges[b].ymin));
    let table = EdgeTable {
        edges: &edges,
        order: &order,
    };
    let geometry = RowGeometry { bx0, width };
    let band = |rows: std::ops::Range<i32>| {
        let mut data = vec![0.0f32; rows.len() * width as usize];
        if !rows.is_empty() {
            let mut scratch = RowScratch::new(width);
            rasterize_row_range(rows.clone(), &table, 0, &geometry, &mut data, &mut scratch);
        }
        CoverageMask {
            x0: bx0,
            y0: rows.start,
            width,
            height: rows.len() as u32,
            data,
        }
    };
    let (top, bottom) = (band(by0..mid0), band(mid1..by1));
    Some(BandedMask {
        top,
        full,
        middle: (mid0, mid1),
        bottom,
    })
}

/// [`raster_thread_request`] for this process, worked out once.
///
/// It used to be computed on every non-rectangular fill — an environment
/// read plus `available_parallelism`, which on Linux and Android opens and
/// reads the process's cgroup files to find a CPU quota: 3 `openat`, 8
/// `read` and 4 `statx` per call, ~15 µs on an x86-64 desktop (measured
/// 2026-10-20) and several times that on a Cortex-A53, paid per shape per
/// frame, and more of it the more often the fill cache misses. The answer
/// cannot change while the process runs — the platform layer sets
/// `VIEWW_RASTER_THREADS` before the first frame — so it is read once.
pub(crate) fn process_raster_thread_request() -> usize {
    static REQUEST: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *REQUEST.get_or_init(|| {
        let platform = PLATFORM_RASTER_THREADS.load(std::sync::atomic::Ordering::Relaxed);
        raster_thread_request(
            std::env::var("VIEWW_RASTER_THREADS").ok().as_deref(),
            if platform > 0 {
                platform
            } else {
                std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(1)
            },
        )
    })
}

/// The platform layer's default worker request, `0` for none (the core
/// count) — see [`set_process_raster_threads`].
static PLATFORM_RASTER_THREADS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// The worker request this process's fills use when `VIEWW_RASTER_THREADS`
/// is unset — `1` for the serial walk — in place of the core count. The
/// platform layer calls it once, from the device tier, before the first
/// frame; the request is read once (`process_raster_thread_request`), so a
/// call after the first non-rectangular fill has no effect. Pixels cannot
/// move: every row is the same function of the outline either way.
pub fn set_process_raster_threads(request: usize) {
    PLATFORM_RASTER_THREADS.store(request, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the platform layer set this process's worker request
/// ([`set_process_raster_threads`]), for status lines.
#[must_use]
pub fn raster_threads_set_by_platform() -> bool {
    PLATFORM_RASTER_THREADS.load(std::sync::atomic::Ordering::Relaxed) > 0
}

/// The most workers one mask can be split across in this process: `1`
/// when the walk is serial (`VIEWW_RASTER_THREADS` 0 or 1, or a one-core
/// machine), else the request capped at the hard ceiling. For status lines.
#[must_use]
pub fn raster_worker_limit() -> usize {
    process_raster_thread_request().clamp(1, RASTER_MAX_THREADS)
}

/// The pixels `edges` can reach within `clip_bounds`, `(x0, y0, x1, y1)`
/// half-open, or `None` when that is none.
pub(super) fn pixel_bounds(edges: &[Edge], clip_bounds: Rect) -> Option<(i32, i32, i32, i32)> {
    if edges.is_empty() || clip_bounds.is_empty() {
        return None;
    }
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for edge in edges {
        min_x = min_x.min(edge.x0).min(edge.x1);
        max_x = max_x.max(edge.x0).max(edge.x1);
        min_y = min_y.min(edge.y0).min(edge.y1);
        max_y = max_y.max(edge.y0).max(edge.y1);
    }

    let bx0 = min_x.floor().max(clip_bounds.left) as i32;
    let bx1 = max_x.ceil().min(clip_bounds.right) as i32;
    let by0 = min_y.floor().max(clip_bounds.top) as i32;
    let by1 = max_y.ceil().min(clip_bounds.bottom) as i32;
    (bx1 > bx0 && by1 > by0).then_some((bx0, by0, bx1, by1))
}

/// The order edges join a walk in: by where they start.
pub(super) fn admission_order(edges: &[Edge]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..edges.len()).collect();
    order.sort_unstable_by(|&a, &b| edges[a].ymin.total_cmp(&edges[b].ymin));
    order
}

/// The serial walk over one rectangle of a larger shape: `order` is the edges
/// that reach its rows, in admission order. Every pixel is what the walk over
/// the whole shape gives it.
///
/// `scratch` is the caller's to keep between walks: there are a hundred of
/// them in a large shape, each a few cells wide.
pub(super) fn walk(
    edges: &[Edge],
    order: &[usize],
    (x0, y0, x1, y1): (i32, i32, i32, i32),
    scratch: &mut RowScratch,
) -> CoverageMask {
    let (width, height) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let mut data = vec![0.0f32; width as usize * height as usize];
    let table = EdgeTable { edges, order };
    scratch.active.clear();
    scratch.row.resize(width as usize, 0.0);
    rasterize_row_range(
        y0..y1,
        &table,
        0,
        &RowGeometry { bx0: x0, width },
        &mut data,
        scratch,
    );
    CoverageMask {
        x0,
        y0,
        width,
        height,
        data,
    }
}

/// The scanline pass, without the rectangle fast path: every non-rectangular
/// fill ends here, and it is also the form the row-parallel walk and the
/// serial one are held to in tests (the fast path is thread-independent, so
/// routing the equivalence tests through [`rasterize`] would prove nothing —
/// they would both hit `rect_mask` and compare it to itself).
///
/// `threads_request` is what the caller wants; the size gate below decides
/// what the mask actually gets (see [`thread_workers_for`]). The answer the
/// gate gives cannot change the output: each row is a pure function of the
/// edges that span it, the scratch buffers are per-worker, and no arithmetic
/// is reordered or reassociated — a row computed on worker 4 is the same f32
/// sequence it was computed with on the calling thread. `bit-for-bit` in the
/// tests below is a property of the code's structure first and of the test
/// second.
/// One chunk of the parallel walk: a row span, its admitted-edge prefix
/// and its disjoint block of the mask's data. The blocks are the
/// `split_at_mut` halves of the same `data`, held as raw pointers because
/// the pool's chunks share the job by reference.
struct RowJob<'a, 'b> {
    table: &'a EdgeTable<'b>,
    geometry: &'a RowGeometry,
    /// `(pointer, length)` per chunk, disjoint by the splits that made
    /// them.
    blocks: Vec<(*mut f32, usize)>,
    /// `(row start, row end, chunk index)` per chunk.
    spans: Vec<(i32, i32, usize)>,
    width: u32,
}

// SAFETY: the table and the geometry are read-only, shared by every
// chunk; the blocks are disjoint - the `split_at_mut` calls that produced
// them guarantee it - and each chunk writes only its own. No chunk reads
// another's block, so sharing the job across threads is the same
// disjointness the borrow checker checked before the pointers.
unsafe impl Sync for RowJob<'_, '_> {}

/// Run one chunk of a [`RowJob`] - the pool's per-chunk function.
fn run_row_chunk(job: &RowJob, chunk: usize) {
    let (start, end, block) = job.spans[chunk];
    let pending = job
        .table
        .order
        .partition_point(|&index| job.table.edges[index].ymin < start as f32 + 1.0);
    let (pointer, length) = job.blocks[block];
    // SAFETY: the pointer is one of the job's disjoint blocks, derived
    // from `split_at_mut`, and no other chunk touches it.
    let data = unsafe { std::slice::from_raw_parts_mut(pointer, length) };
    let mut scratch = RowScratch::new(job.width);
    rasterize_row_range(
        start..end,
        job.table,
        pending,
        job.geometry,
        data,
        &mut scratch,
    );
}

pub(crate) fn rasterize_general(
    polylines: &[Polyline],
    clip_bounds: Rect,
    threads_request: usize,
) -> CoverageMask {
    let edges = edges_from(polylines);
    let Some((bx0, by0, bx1, by1)) = pixel_bounds(&edges, clip_bounds) else {
        return CoverageMask::empty();
    };
    let width = (bx1 - bx0) as u32;
    let height = (by1 - by0) as u32;
    let mut data = vec![0.0f32; (width as usize) * (height as usize)];

    // Edges are visited in order of where they *start* — the active edge
    // table's admission order — so every chunk (and the serial walk) sees
    // the same `active` sequence and, through its stable sort by `x`, the
    // same crossings order even when two edges land on the same sample.
    let order = admission_order(&edges);

    let workers = thread_workers_for(threads_request, width, height, raster_min_parallel_dim());
    let table = EdgeTable {
        edges: &edges,
        order: &order,
    };
    let geometry = RowGeometry { bx0, width };
    if workers <= 1 {
        let mut scratch = RowScratch::new(width);
        rasterize_row_range(by0..by1, &table, 0, &geometry, &mut data, &mut scratch);
    } else {
        // Rows are independent, so the mask's data splits into contiguous
        // row spans and each worker takes one, with its own scratch — no
        // shared mutable state, no ordering hazard, no reassociation. A
        // chunk inherits the admitted-edge prefix the serial walk would
        // have built by its first row and continues exactly as the serial
        // walk continues. The workers are the persistent pool
        // (`native::raster_pool`): no thread spawn per mask, which is what
        // lets the size gate admit the storm-of-small-masks shapes.
        let chunk_rows = (height as usize).div_ceil(workers);
        let mut spans: Vec<(i32, i32, usize)> = Vec::with_capacity(workers);
        let mut blocks: Vec<(*mut f32, usize)> = Vec::with_capacity(workers);
        let mut pending: Vec<usize> = Vec::with_capacity(workers);
        let mut rest: &mut [f32] = &mut data;
        let mut start = by0;
        while start < by1 {
            let end = (start + chunk_rows as i32).min(by1);
            let block = (end - start) as usize * width as usize;
            let (slice, tail) = rest.split_at_mut(block);
            rest = tail;
            pending.push(
                table
                    .order
                    .partition_point(|&index| table.edges[index].ymin < start as f32 + 1.0),
            );
            blocks.push((slice.as_mut_ptr(), slice.len()));
            spans.push((start, end, pending.len() - 1));
            start = end;
        }
        let job = RowJob {
            table: &table,
            geometry: &geometry,
            blocks,
            spans,
            width,
        };
        crate::native::raster_pool::run_chunks(&job, job.spans.len(), workers, run_row_chunk);
    }

    CoverageMask {
        x0: bx0,
        y0: by0,
        width,
        height,
        data,
    }
}

/// Per-worker scratch for [`rasterize_row_range`]: the admitted-edge list,
/// the accumulating row, and the crossing buffer. One per worker — that is
/// the whole reason the parallel walk is free of synchronisation.
pub(super) struct RowScratch {
    active: Vec<ActiveEdge>,
    /// The row being accumulated: all zero between rows.
    row: Vec<f32>,
    /// The columns this row's spans wrote.
    touched: std::ops::Range<usize>,
}

impl RowScratch {
    pub(super) fn new(width: u32) -> Self {
        Self {
            active: Vec::new(),
            row: vec![0.0f32; width as usize],
            touched: NOTHING,
        }
    }
}

/// One admitted edge in [`rasterize_row_range`]'s active list.
#[derive(Clone, Copy)]
struct ActiveEdge {
    /// The edge's position in the admission order (`EdgeTable::order`) —
    /// the tie-break that makes `(x, rank)` the order the walk used to get
    /// from a stable sort of crossings collected in admission order.
    rank: usize,
    /// Index into `EdgeTable::edges`.
    edge: usize,
    /// Where the edge's line meets the current subsample's scanline —
    /// extrapolated for an edge that does not span it, which only orders it.
    x: f32,
}

/// Shape-level facts every row walk shares: the edges in admission order
/// and the clip/width that translate a row into pixel columns. One bundle
/// because every walk takes exactly this — and so no walk takes nine
/// arguments.
struct EdgeTable<'a> {
    edges: &'a [Edge],
    order: &'a [usize],
}

/// The pixel-space translation a row walk needs: the left edge of the mask
/// in device coordinates and the mask's width in pixels.
struct RowGeometry {
    bx0: i32,
    width: u32,
}

/// The active edges' crossing `x` values for one subsample - the
/// interpolation the walk used to spell out per edge:
///
/// ```text
/// t = (sy - y0) / (y1 - y0)
/// x = x0 + t * (x1 - x0)
/// ```
///
/// **Lanes over edges, not steps.** Each edge's `t` and `x` is independent
/// of every other edge's, and keeps its exact formula - what widened is
/// four edges sharing one register set, so the one divide in the pair
/// serves four edges at once instead of one. A 4x4 transpose builds the
/// `[x0; 4]`, `[y0; 4]`, `[x1; 4]`, `[y1; 4]` lanes out of the four edges'
/// own `[x0, y0, x1, y1]` words (one load each - `Edge` is `repr(C)`);
/// the arithmetic is then the scalar one, lane for lane, never fused and
/// never incremental (`x += dx` would change bits). The repair sort that
/// follows is untouched: it is already repair-shaped, and its `(x, rank)`
/// order is what `crossings_come_in_the_stable_sort_order` pins.
///
/// The SSE2/NEON halves live in `crossing_lanes`; any other architecture
/// and the 1-3 edge tail of a group get the scalar loop, verbatim.
fn interpolate_active(active: &mut [ActiveEdge], table: &EdgeTable, sy: f32) {
    let edges = &table.edges;
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    let mut rest = active;
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    {
        let whole = rest.len() - rest.len() % 4;
        let (body, back) = rest.split_at_mut(whole);
        for group in body.as_chunks_mut::<4>().0 {
            let words = [
                &edges[group[0].edge],
                &edges[group[1].edge],
                &edges[group[2].edge],
                &edges[group[3].edge],
            ];
            // SAFETY: SSE2/NEON are baselines of their architectures -
            // `native::simd`'s module doc holds the argument.
            let x = unsafe { crossing_lanes::interpolate4(words, sy) };
            group[0].x = x[0];
            group[1].x = x[1];
            group[2].x = x[2];
            group[3].x = x[3];
        }
        rest = back;
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    let rest = active;
    for a in rest.iter_mut() {
        let edge = &edges[a.edge];
        let t = (sy - edge.y0) / (edge.y1 - edge.y0);
        a.x = edge.x0 + t * (edge.x1 - edge.x0);
    }
}

#[cfg(target_arch = "aarch64")]
mod crossing_lanes_arm;
/// The four-edge interpolation kernel, per architecture. Same contract as
/// `native::simd`'s modules: the lanes are the scalar formula, and the
/// caller's bit test (`edge_interpolation_matches_scalar_lane_for_lane`)
/// holds it.
#[cfg(target_arch = "x86_64")]
mod crossing_lanes_x86;
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
mod crossing_lanes {
    #[cfg(target_arch = "aarch64")]
    pub(super) use super::crossing_lanes_arm::interpolate4;
    #[cfg(target_arch = "x86_64")]
    pub(super) use super::crossing_lanes_x86::interpolate4;
}

/// Walk the rows `rows` into `data` (which covers exactly those rows),
/// admitting edges as the serial walk would.
///
/// `pending` is how far along the ymin-sorted admission order the walk
/// already is — 0 for the serial walk, the prefix boundary for a chunk. A
/// chunk's first row inherits every edge that admission prefix holds: by
/// the time the serial walk reached this row it had pushed exactly the
/// edges with `ymin < row_bottom`, and the `retain` below retires from
/// that set the ones that have ended — the same membership, in the same
/// order.
///
/// **The active edge table.** Without it this loop asked every edge in the
/// shape whether it crossed every subsample of every scanline — `rows × 4 ×
/// edges` tests, of which all but a handful answer "no". That is invisible
/// on a rectangle (four edges) and dominant on the shapes a real interface
/// is actually made of: a flattened curve, a glyph outline, a stroke
/// expanded into a polygon. A 400-row portrait path with 500 edges paid
/// 800,000 rejections per fill to find perhaps 2,000 real crossings.
///
/// Edges are admitted when the scanline reaches them and retired when it
/// passes them, so each row tests only the edges that genuinely span it.
/// The inner `sy < ymin || sy >= ymax` guard stays: an edge is admitted for
/// the whole pixel row and may still miss an individual subsample inside it.
fn rasterize_row_range(
    rows: std::ops::Range<i32>,
    table: &EdgeTable<'_>,
    mut pending: usize,
    geometry: &RowGeometry,
    data: &mut [f32],
    scratch: &mut RowScratch,
) {
    let RowScratch {
        active,
        row,
        touched,
    } = scratch;
    active.extend(
        table.order[..pending]
            .iter()
            .enumerate()
            .map(|(rank, &edge)| ActiveEdge { rank, edge, x: 0.0 }),
    );
    let bx0 = geometry.bx0;
    let width = geometry.width;

    for py in rows.start..rows.end {
        let row_top = py as f32;
        let row_bottom = row_top + 1.0;
        while pending < table.order.len() && table.edges[table.order[pending]].ymin < row_bottom {
            active.push(ActiveEdge {
                rank: pending,
                edge: table.order[pending],
                x: 0.0,
            });
            pending += 1;
        }
        active.retain(|a| table.edges[a.edge].ymax > row_top);
        if active.is_empty() {
            continue;
        }

        for &sub in &SUBSAMPLE_OFFSETS {
            let sy = py as f32 + sub;
            // **The crossings in `x` order without sorting them each time.**
            // This used to collect the spanning edges' crossings in
            // admission order and stable-sort them by `x` — four sorts a
            // row, from scratch, though one subsample's order is almost the
            // last one's. A stroke expanded into a polygon (a sparkline:
            // 17-64 crossings a scanline, about half out of admission
            // order) made that sort ~6% of a storm frame's raster.
            //
            // Now every active edge keeps its place from the previous
            // subsample, gets this scanline's `x`, and an insertion sort
            // repairs the few that moved. The key is `(x, rank)`: a stable
            // sort by `x` of a list in admission order *is* the order by
            // `(x, rank)`, and since `rank` is unique that order is the
            // same whatever the list started as. Filtering the edges that
            // span `sy` out of it keeps it — so the crossings, their order
            // and the arithmetic producing each `x` are exactly the old
            // walk's (`crossings_come_in_the_stable_sort_order` pins it).
            // The `x` values themselves come from `interpolate_active`
            // above — lanes over edges, same formula per edge to the bit.
            interpolate_active(active, table, sy);
            for i in 1..active.len() {
                let item = active[i];
                let mut j = i;
                while j > 0 && after(&active[j - 1], &item) {
                    active[j] = active[j - 1];
                    j -= 1;
                }
                active[j] = item;
            }

            let mut winding_number = 0i32;
            let mut span_start: Option<f32> = None;
            for a in active.iter() {
                let edge = &table.edges[a.edge];
                if sy < edge.ymin || sy >= edge.ymax {
                    continue;
                }
                let (x, w) = (a.x, edge.winding);
                let was_inside = winding_number != 0;
                winding_number += w;
                let is_inside = winding_number != 0;
                if !was_inside && is_inside {
                    span_start = Some(x);
                } else if was_inside && !is_inside {
                    if let Some(start) = span_start.take() {
                        let wrote = accumulate_span(row, bx0, width, start, x);
                        touch(touched, &wrote);
                    }
                }
            }
        }
        let dest_row = &mut data[(py - rows.start) as usize * width as usize..][..width as usize];
        finish_row(row, touched, dest_row);
    }
}

/// Whether `a` sorts after `b` in the walk's crossing order, `(x, rank)`.
#[inline]
fn after(a: &ActiveEdge, b: &ActiveEdge) -> bool {
    match a.x.total_cmp(&b.x) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => a.rank > b.rank,
    }
}

/// How many rows a chunk must keep for the hand-off to pay for itself:
/// below this, per-worker scratch allocation costs more than the rows it
/// divides. There is no thread start-up to amortise any more — the pool's
/// workers are already running.
const RASTER_MIN_CHUNK_ROWS: u32 = 16;
/// A mask smaller than this on either axis is one the serial walk finishes
/// faster than a pool hand-off: the gate measures the mutex and the
/// broadcast, not a thread spawn, since the pool kept its workers. It was
/// 128 when the parallel walk spawned a thread per worker, which priced a
/// small mask out of parallelism altogether — and a 2.75x-density
/// sparkline's stroke coverage, 198×99, is exactly the shape that priced
/// out: thirteen of them a frame, serial, were the biggest CPU cost of a
/// live storm on the GPU path. 48 keeps a margin over the hand-off while
/// letting those in — see [`RASTER_MIN_PARALLEL_DIM_SERIAL_SMALL`], the
/// gate the CPU present path keeps.
const RASTER_MIN_PARALLEL_DIM: u32 = 48;
/// The gate a process whose frames composite **on the CPU** keeps: masks
/// under 128 device pixels on either axis stay serial there, as they were
/// before the pool. The one phone that runs both policies back to back —
/// the LG Stylo 5, eight Cortex-A53s, the tier whose raster walk is
/// parallel — measured the difference (Device Farm runs 43714067671 and
/// 43722791555, same schedule): the 48 gate cost its CPU pass 23 ms p95 on
/// live and 48 ms on storm (sixteen-row chunks of a 198×99 sparkline are
/// a broadcast and a mutex claim apiece, thirteen a frame, on cores whose
/// bandwidth the frame's composite and present copy were already filling),
/// while the same gate won its GPU pass 6-8 ms (the atlas mask build is
/// all that path rasters, so the sparkline walks are its long poles).
/// The GPU planner's mask build and the CPU rasterizer's walk run this
/// same code; the platform layer picks the gate by which of the two a
/// process's frames take — see [`set_process_raster_small_masks`].
const RASTER_MIN_PARALLEL_DIM_SERIAL_SMALL: u32 = 128;
/// The hard ceiling. Scaling past it buys nothing on the shapes that matter
/// (their row spans saturate a handful of cores) and costs a spawn apiece.
const RASTER_MAX_THREADS: usize = 8;

/// Whether the platform layer allowed small masks (≥48 px, <
/// [`RASTER_MIN_PARALLEL_DIM_SERIAL_SMALL`]) into the pool — the GPU
/// present path does; the CPU present path does not. Read per fill: one
/// relaxed load, against the ~15 µs an environment read cost when this
/// policy lived in a variable.
static SMALL_MASK_PARALLEL: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Let masks from 48 pixels up into the parallel walk (`on`, the GPU
/// present path's gate) or keep them serial (`off`, the CPU present path's:
/// everything under the private `RASTER_MIN_PARALLEL_DIM_SERIAL_SMALL`
/// floor, spelled out here because a public doc cannot link a private
/// const). Pixels cannot move either way: the walk is
/// row-parallel and its scratch is per-worker, so a row is the same
/// function of the outline however many hands it passes through. The
/// platform layer calls this when a window's present path is settled —
/// see `vieww-platform-winit`'s `quality::apply_cache_budgets`.
pub fn set_process_raster_small_masks(on: bool) {
    SMALL_MASK_PARALLEL.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The size gate this process's fills use: 48 px with small masks allowed,
/// [`RASTER_MIN_PARALLEL_DIM_SERIAL_SMALL`] without. (Private, so the
/// public entry points above spell their numbers out.)
fn raster_min_parallel_dim() -> u32 {
    if SMALL_MASK_PARALLEL.load(std::sync::atomic::Ordering::Relaxed) {
        RASTER_MIN_PARALLEL_DIM
    } else {
        RASTER_MIN_PARALLEL_DIM_SERIAL_SMALL
    }
}

/// The worker count for one mask: `request`, but never more than the rows
/// can divide usefully or the ceiling, and never any at all for a mask too
/// small to amortise the spawn.
/// Workers for compositing a `width x height` span — the rasterizer's
/// request and size gate, so one knob (`VIEWW_RASTER_THREADS`) governs both
/// halves of a fill.
pub(crate) fn composite_workers(width: u32, height: u32) -> usize {
    thread_workers_for(
        process_raster_thread_request(),
        width,
        height,
        raster_min_parallel_dim(),
    )
}

fn thread_workers_for(request: usize, width: u32, height: u32, min_dim: u32) -> usize {
    if request <= 1 {
        return 1;
    }
    if width < min_dim || height < min_dim {
        return 1;
    }
    let by_rows = (height / RASTER_MIN_CHUNK_ROWS).max(1) as usize;
    request.min(by_rows).clamp(1, RASTER_MAX_THREADS)
}

/// What the caller asked for: `VIEWW_RASTER_THREADS` when it parses — `0`
/// and `1` both mean the serial walk, and an unparseable value fails safe
/// to serial — or the machine's core count when unset.
fn raster_thread_request(env: Option<&str>, available: usize) -> usize {
    match env {
        Some(raw) => raw.trim().parse::<usize>().unwrap_or(1).max(1),
        None => available.max(1),
    }
}

/// [`rasterize`], at three times the horizontal resolution: an
/// [`LcdMask`] instead of a [`CoverageMask`].
///
/// Deliberately **serial** even when the gray walk goes parallel: this is
/// the glyph path, and a glyph mask is rows-tens by columns-tens — far
/// below [`RASTER_MIN_PARALLEL_DIM`] on both axes, so the size gate would
/// refuse the spawn anyway. The gate is the policy; this note is why it is
/// right to inherit it here.
///
/// Deliberately **without** `rasterize`'s axis-aligned-rectangle fast path.
/// Glyph outlines — the only thing this is for — are never a four-point
/// axis-aligned rectangle, and a fast path here would be a second copy of
/// `rect_mask`'s sub-column arithmetic to maintain for a shape that never
/// arrives. The general scanline pass handles anything, which is exactly the
/// licence the gray fast path is careful about not overclaiming.
///
/// The vertical policy is the shared one — four subsamples per row at
/// [`SUBSAMPLE_OFFSETS`] — because LCD sharpens the *horizontal* axis, where
/// the display's sub-pixel stripes are, and changing both axes would make
/// this a different rasterizer rather than a finer reading of the same one.
///
/// The row walk is the gray walk's — the same active-edge table, and the same
/// keep-the-order-and-repair crossing sort rather than a re-sort per
/// subsample — so the mask is the stable-sort walk's, byte for byte; the
/// comment at the repair site holds the argument.
pub(crate) fn rasterize_lcd(polylines: &[Polyline], clip_bounds: Rect) -> LcdMask {
    let edges = edges_from(polylines);
    if edges.is_empty() || clip_bounds.is_empty() {
        return LcdMask::empty();
    }

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for edge in &edges {
        min_x = min_x.min(edge.x0).min(edge.x1);
        max_x = max_x.max(edge.x0).max(edge.x1);
        min_y = min_y.min(edge.y0).min(edge.y1);
        max_y = max_y.max(edge.y0).max(edge.y1);
    }

    let bx0 = min_x.floor().max(clip_bounds.left) as i32;
    let bx1 = max_x.ceil().min(clip_bounds.right) as i32;
    let by0 = min_y.floor().max(clip_bounds.top) as i32;
    let by1 = max_y.ceil().min(clip_bounds.bottom) as i32;
    if bx1 <= bx0 || by1 <= by0 {
        return LcdMask::empty();
    }
    let width = (bx1 - bx0) as u32;
    let height = (by1 - by0) as u32;
    let sub_width = width as usize * LCD_SUBPIXELS;
    let mut data = vec![0.0f32; sub_width * height as usize];

    // Per-subsample accumulation, in *pixel fractions*: entry j holds how much
    // of sub-column j's third of the pixel the spans so far covered. The
    // finalisation pass multiplies by 3 to turn that into a fraction *of the
    // sub-column*, which is what a display's sub-pixel is.
    let mut row = vec![0.0f32; sub_width];

    // The same active-edge table `rasterize` uses, for the same reason: this
    // runs per glyph per miss, and the edges that don't span a row are the
    // common case for every row of every glyph.
    let mut order: Vec<usize> = (0..edges.len()).collect();
    order.sort_unstable_by(|&a, &b| edges[a].ymin.total_cmp(&edges[b].ymin));
    let table = EdgeTable {
        edges: &edges,
        order: &order,
    };
    let mut pending = 0usize;
    let mut active: Vec<ActiveEdge> = Vec::new();

    for py in by0..by1 {
        let row_top = py as f32;
        let row_bottom = row_top + 1.0;
        while pending < order.len() && edges[order[pending]].ymin < row_bottom {
            active.push(ActiveEdge {
                rank: pending,
                edge: order[pending],
                x: 0.0,
            });
            pending += 1;
        }
        active.retain(|a| table.edges[a.edge].ymax > row_top);
        if active.is_empty() {
            continue;
        }

        row.iter_mut().for_each(|c| *c = 0.0);
        for &sub in &SUBSAMPLE_OFFSETS {
            let sy = py as f32 + sub;
            // **The crossings in `x` order without sorting them each time** —
            // the gray walk's repair (`rasterize_row_range` above), which
            // this walk was paying for too: it used to collect the spanning
            // edges' crossings in admission order and stable-sort them by
            // `x`, four sorts a row from scratch, though one subsample's
            // order is almost the last one's. The gray walk measured that
            // sort at ~6% of a storm frame's raster on stroke-heavy shapes;
            // this walk runs it per glyph, on the same outlines' curves.
            //
            // Now every active edge keeps its place from the previous
            // subsample, gets this scanline's `x`, and an insertion sort
            // repairs the few that moved. The key is `(x, rank)`: a stable
            // sort by `x` of a list in admission order *is* the order by
            // `(x, rank)`, and since `rank` is unique that order is the
            // same whatever the list started as. Filtering the edges that
            // span `sy` out of it keeps it — so the crossings, their order
            // and the arithmetic producing each `x` are exactly the old
            // walk's (`lcd_crossings_come_in_the_stable_sort_order` pins
            // it). The `x` values themselves come from `interpolate_active`
            // above — the gray walk's lanes over edges, the same formula per
            // edge this walk used to spell out, to the bit.
            interpolate_active(&mut active, &table, sy);
            for i in 1..active.len() {
                let item = active[i];
                let mut j = i;
                while j > 0 && after(&active[j - 1], &item) {
                    active[j] = active[j - 1];
                    j -= 1;
                }
                active[j] = item;
            }

            let mut winding_number = 0i32;
            let mut span_start: Option<f32> = None;
            for a in active.iter() {
                let edge = &table.edges[a.edge];
                if sy < edge.ymin || sy >= edge.ymax {
                    continue;
                }
                let (x, w) = (a.x, edge.winding);
                let was_inside = winding_number != 0;
                winding_number += w;
                let is_inside = winding_number != 0;
                if !was_inside && is_inside {
                    span_start = Some(x);
                } else if was_inside && !is_inside {
                    if let Some(start) = span_start.take() {
                        accumulate_span_lcd(&mut row, bx0, sub_width, start, x);
                    }
                }
            }
        }
        let dest_row = &mut data[(py - by0) as usize * sub_width..][..sub_width];
        for (d, s) in dest_row.iter_mut().zip(row.iter()) {
            // *3 turns a fraction of the pixel into a fraction of the
            // sub-column; /4 averages the four vertical subsamples, exactly as
            // `rasterize` does. Clamped, as there, because a many-edge glyph
            // can accumulate a hair over 1.0 from float summation.
            *d = (s * SUBSAMPLE_WEIGHT * LCD_SUBPIXELS as f32).clamp(0.0, 1.0);
        }
    }

    LcdMask {
        x0: bx0,
        y0: by0,
        width,
        height,
        data,
    }
}

/// `polylines` as one axis-aligned rectangle, if that is what they are.
///
/// Deliberately strict: one contour, four corners, and each edge either
/// horizontal or vertical. Anything else — a rotated rectangle, a rounded one,
/// a triangle that happens to have an axis-aligned side — falls through to the
/// general rasterizer, which is always correct. A fast path that is wrong about
/// what it applies to is worse than no fast path, so this answers `None`
/// whenever it is not certain.
pub(crate) fn axis_aligned_rect(polylines: &[Polyline]) -> Option<Rect> {
    let [line] = polylines else { return None };
    let [a, b, c, d] = line.points[..] else {
        return None;
    };
    // Two windings produce a rectangle from four points: corners in order
    // starting with a horizontal edge, or starting with a vertical one.
    let horizontal_first = a.1 == b.1 && b.0 == c.0 && c.1 == d.1 && d.0 == a.0;
    let vertical_first = a.0 == b.0 && b.1 == c.1 && c.0 == d.0 && d.1 == a.1;
    if !horizontal_first && !vertical_first {
        return None;
    }
    let (left, right) = (a.0.min(c.0), a.0.max(c.0));
    let (top, bottom) = (a.1.min(c.1), a.1.max(c.1));
    if !(left.is_finite() && right.is_finite() && top.is_finite() && bottom.is_finite()) {
        return None;
    }
    Some(Rect::new(left, top, right, bottom))
}

/// [`rasterize`]'s answer for an axis-aligned rectangle, in closed form.
///
/// # The two quantisations, and why one of them is kept on purpose
///
/// Horizontal coverage is exact — the overlap of `[left, right)` with each
/// pixel column, which is what [`accumulate_span`] computes.
///
/// Vertical coverage is **not** exact, and must not be: the scanline pass
/// samples four times per pixel row at [`SUBSAMPLE_OFFSETS`] and averages, so a
/// row is covered in quarters. Computing the exact vertical overlap here would
/// be *better* anti-aliasing and would also make every rectangle in the
/// framework differ from every other shape by a fraction of a byte along its
/// top and bottom edges — two rasterizers disagreeing, which is the thing a
/// single rasterizer exists to prevent. So this counts subsamples, exactly as
/// the general path does.
fn rect_mask(rect: Rect, clip_bounds: Rect) -> CoverageMask {
    rect_bands(rect, clip_bounds).map_or_else(CoverageMask::empty, BandedMask::assemble)
}

/// [`rect_mask`] as its three bands, the middle one — every row whose four
/// subsamples are all inside — not materialised; see [`BandedMask`]. `None`
/// where `rect_mask` returns an empty mask.
pub(crate) fn rect_bands(rect: Rect, clip_bounds: Rect) -> Option<BandedMask> {
    #[cfg(test)]
    RASTERIZE_CALLS.with(|c| c.set(c.get() + 1));
    if clip_bounds.is_empty() {
        return None;
    }
    let bx0 = rect.left.floor().max(clip_bounds.left) as i32;
    let bx1 = rect.right.ceil().min(clip_bounds.right) as i32;
    let by0 = rect.top.floor().max(clip_bounds.top) as i32;
    let by1 = rect.bottom.ceil().min(clip_bounds.bottom) as i32;
    if bx1 <= bx0 || by1 <= by0 {
        return None;
    }
    let width = (bx1 - bx0) as u32;

    // One row of horizontal coverage, computed once. Every pixel row of the
    // rectangle has the same horizontal profile — that is what "axis-aligned"
    // means — so the interior rows are a `extend_from_slice` of this and the
    // partial top and bottom rows are a scale of it.
    let mut hrow = vec![0.0f32; width as usize];
    accumulate_span(&mut hrow, bx0, width, rect.left, rect.right);

    // **`vec![0.0; n]` and then write only the rows that need it**, rather
    // than `Vec::with_capacity` and pushing every row including the empty ones.
    //
    // The two look equivalent and are not. A zeroed `Vec<f32>` of any size is
    // an allocation the allocator can satisfy with fresh pages that are
    // *already* zero — the kernel guarantees it, so nothing has to be written
    // at all — while pushing zeros writes every one of them. On
    // `examples/fixtures`' `00-fills-rrect-clip` the pushing version executed
    // 15% **fewer instructions** and ran 20% **slower**, which is what that
    // difference looks like from the outside: the work moved from the
    // instruction count into the memory system.
    //
    // Written down because "fewer instructions" was the wrong thing to
    // optimise here and the profile said it was the right thing.
    // The fully-covered profile, pre-clamped: every middle row is this.
    let full: Vec<f32> = hrow.iter().map(|c| c.clamp(0.0, 1.0)).collect();

    #[expect(clippy::cast_precision_loss, reason = "subsample count, 0..=4")]
    let inside = |py: i32| {
        let row_top = py as f32;
        SUBSAMPLE_OFFSETS
            .iter()
            .filter(|&&off| {
                let sy = row_top + off;
                sy >= rect.top && sy < rect.bottom
            })
            .count() as f32
    };
    // The middle band: the rows with all four subsamples inside, which are
    // one contiguous run — `sy >= top && sy < bottom` for the first and last
    // offsets bounds it from both sides. Empty when no row is fully inside.
    #[expect(clippy::cast_precision_loss, reason = "subsample count")]
    let all = SUBSAMPLES as f32;
    let mid0 = (by0..by1).find(|&py| inside(py) == all).unwrap_or(by1);
    let mid1 = (mid0..by1).find(|&py| inside(py) != all).unwrap_or(by1);
    // The edge bands, row for row what `rect_mask` always wrote: zero where
    // no subsample is inside, the profile scaled by the share that is.
    let band = |rows: std::ops::Range<i32>| {
        let mut data = vec![0.0f32; rows.len() * width as usize];
        for (k, py) in rows.clone().enumerate() {
            let n = inside(py);
            if n == 0.0 {
                continue;
            }
            let row = &mut data[k * width as usize..][..width as usize];
            if n == all {
                row.copy_from_slice(&full);
            } else {
                let weight = n * SUBSAMPLE_WEIGHT;
                for (d, s) in row.iter_mut().zip(hrow.iter()) {
                    *d = (s * weight).clamp(0.0, 1.0);
                }
            }
        }
        CoverageMask {
            x0: bx0,
            y0: rows.start,
            width,
            height: rows.len() as u32,
            data,
        }
    };
    let (top, bottom) = (band(by0..mid0), band(mid1..by1));
    Some(BandedMask {
        top,
        full,
        middle: (mid0, mid1),
        bottom,
    })
}

/// Add exact horizontal coverage for the span `[x_start, x_end)` into `row`,
/// one weight unit per subsample, splitting partial coverage at the two ends.
/// Answers the entries of `row` it wrote.
fn accumulate_span(
    row: &mut [f32],
    row_x0: i32,
    width: u32,
    x_start: f32,
    x_end: f32,
) -> std::ops::Range<usize> {
    if x_end <= x_start {
        return 0..0;
    }
    let clamp_lo = row_x0 as f32;
    let clamp_hi = row_x0 as f32 + width as f32;
    let x_start = x_start.clamp(clamp_lo, clamp_hi);
    let x_end = x_end.clamp(clamp_lo, clamp_hi);
    if x_end <= x_start {
        return 0..0;
    }

    let px_start = x_start.floor() as i32;
    let px_end = (x_end.ceil() as i32 - 1).max(px_start);

    // # The interior is not a special case, it is the common case
    //
    // Every pixel strictly inside the span is covered exactly once — the
    // general `min`/`max` overlap arithmetic can only ever produce `1.0` for
    // it. Running that arithmetic anyway, plus two bounds comparisons, on
    // every interior pixel is four floating-point operations per pixel per
    // subsample to compute a constant: at four subsamples that is sixteen
    // operations per pixel of every filled span in the frame, which for a
    // full-width panel is millions of them.
    //
    // So the span is split the way it actually is: a partial pixel at each
    // end, and a run of whole ones between. The ends still get the exact
    // arithmetic — that is where the anti-aliasing lives and it must not
    // change — and the middle gets a straight `+= 1.0` over a slice, which
    // the compiler can vectorise.
    let lo = px_start.max(row_x0);
    let hi = px_end.min(row_x0 + width as i32 - 1);
    if hi < lo {
        return 0..0;
    }
    let wrote = (lo - row_x0) as usize..(hi - row_x0) as usize + 1;

    let interior_start = (x_start.ceil() as i32).max(lo);
    let interior_end = (x_end.floor() as i32 - 1).min(hi);

    if interior_start > interior_end {
        // A span narrower than a whole pixel, or straddling one boundary:
        // there is no fully-covered run, so every pixel is exact arithmetic.
        for px in lo..=hi {
            row[(px - row_x0) as usize] += partial(px, x_start, x_end);
        }
        return wrote;
    }

    for px in lo..interior_start {
        row[(px - row_x0) as usize] += partial(px, x_start, x_end);
    }
    let from = (interior_start - row_x0) as usize;
    let to = (interior_end - row_x0) as usize;
    for cell in &mut row[from..=to] {
        *cell += 1.0;
    }
    for px in (interior_end + 1)..=hi {
        row[(px - row_x0) as usize] += partial(px, x_start, x_end);
    }
    wrote
}

/// How much of pixel column `px` the span `[x_start, x_end)` covers.
fn partial(px: i32, x_start: f32, x_end: f32) -> f32 {
    let pixel_lo = px as f32;
    let pixel_hi = pixel_lo + 1.0;
    (x_end.min(pixel_hi) - x_start.max(pixel_lo)).max(0.0)
}

/// [`accumulate_span`]'s LCD counterpart: accumulate `[x_start, x_end)` into
/// `row`'s sub-columns instead of its pixel columns.
///
/// `row` is `width * 3` wide and entry `j` covers the device band
/// `[row_x0 + j/3, row_x0 + (j+1)/3)`. The accumulated value is the raw
/// overlap in pixel fractions — not yet scaled to a fraction of the band —
/// which is what keeps the three channels of a pixel summing to exactly the
/// gray span coverage.
///
/// Sub-column boundaries are `row_x0 + j/3` computed per band rather than
/// `row_x0 * 3 + j` divided back down, because the two round differently in
/// `f32` and this one is the form the finalisation pass's `* 3` inverts.
fn accumulate_span_lcd(row: &mut [f32], row_x0: i32, sub_width: usize, x_start: f32, x_end: f32) {
    if x_end <= x_start {
        return;
    }
    let origin = row_x0 as f32;
    // The bands the span can touch: from the one containing x_start to the one
    // before x_end. Clamped to the row, which is the clip's floor already.
    let first = (((x_start - origin) * LCD_SUBPIXELS as f32).floor() as usize).min(sub_width);
    let last = (((x_end - origin) * LCD_SUBPIXELS as f32).ceil() as usize).min(sub_width);
    for (j, cell) in row.iter_mut().enumerate().take(last).skip(first) {
        let band_lo = origin + j as f32 / LCD_SUBPIXELS as f32;
        let band_hi = origin + (j + 1) as f32 / LCD_SUBPIXELS as f32;
        let overlap = (x_end.min(band_hi) - x_start.max(band_lo)).max(0.0);
        if overlap > 0.0 {
            *cell += overlap;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x0: f32, y0: f32, x1: f32, y1: f32) -> Polyline {
        Polyline {
            points: vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)],
            closed: true,
        }
    }

    #[test]
    fn a_pixel_aligned_square_is_fully_covered_inside() {
        let mask = rasterize(
            &[square(2.0, 2.0, 6.0, 6.0)],
            Rect::new(0.0, 0.0, 10.0, 10.0),
        );
        assert!((mask.coverage_at(3, 3) - 1.0).abs() < 1e-4);
        assert_eq!(mask.coverage_at(0, 0), 0.0);
        assert_eq!(mask.coverage_at(9, 9), 0.0);
    }

    /// [`rasterize_pieces`] is the walk: the same mask, to a rounding of the
    /// last bit where two pieces meet, over strokes of every join, cap, width
    /// and phase, cut and uncut.
    #[test]
    fn a_strokes_pieces_union_to_the_walk() {
        use crate::native::geometry::stroke::stroke_to_polygons;
        use vieww_foundation::{Offset, Path, StrokeCap, StrokeJoin, StrokeStyle, Transform};

        let mut seed = 0x2545_f491_u32;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        let (mut taken, mut cases) = (0, 0);
        for case in 0..600 {
            let points = 2 + case % 33;
            let mut path = Path::new();
            for i in 0..points {
                let p = Offset::new(
                    if case % 3 == 0 {
                        random() * 70.0
                    } else {
                        i as f32 * 70.0 / points as f32
                    },
                    random() * 36.0,
                );
                if i == 0 {
                    path.move_to(p);
                } else if case % 5 == 0 {
                    path.quad_to(Offset::new(random() * 70.0, random() * 36.0), p);
                } else {
                    path.line_to(p);
                }
            }
            if case % 7 == 0 {
                path.close();
            }
            let style = StrokeStyle {
                join: [StrokeJoin::Round, StrokeJoin::Bevel, StrokeJoin::Miter][case % 3],
                cap: [StrokeCap::Round, StrokeCap::Butt, StrokeCap::Square][case / 3 % 3],
                ..StrokeStyle::rounded()
            };
            let transform = Transform {
                a: if case % 11 == 0 { -2.75 } else { 2.75 },
                b: if case % 13 == 0 { 0.4 } else { 0.0 },
                c: 0.0,
                d: 0.5 + random() * 3.0,
                tx: random() * 9.0,
                ty: random() * 9.0,
            };
            let polygons = stroke_to_polygons(&path, 0.4 + random() * 6.0, &style, transform);
            for clip in [
                Rect::new(-400.0, -400.0, 400.0, 400.0),
                Rect::new(20.0, 13.0, 90.0, 41.0),
            ] {
                cases += 1;
                let walk = rasterize_general(&polygons, clip, 1);
                let Some(pieces) = rasterize_pieces(&polygons, clip) else {
                    continue;
                };
                taken += 1;
                assert_eq!(
                    (pieces.x0, pieces.y0, pieces.width, pieces.height),
                    (walk.x0, walk.y0, walk.width, walk.height),
                    "case {case}"
                );
                for (i, (a, b)) in pieces.data.iter().zip(&walk.data).enumerate() {
                    assert!((a - b).abs() < 2.0e-5, "case {case} at {i}: {a} not {b}");
                }
            }
        }
        assert!(taken * 10 > cases * 9, "{taken} of {cases} took the pieces");
    }

    /// Shapes the reasoning does not cover go to the walk.
    #[test]
    fn what_is_not_a_union_of_simple_pieces_is_walked() {
        let clip = Rect::new(0.0, 0.0, 64.0, 64.0);
        let mut hole = square(10.0, 10.0, 20.0, 20.0);
        hole.points.reverse();
        let zigzag = Polyline {
            points: vec![(0.0, 0.0), (30.0, 20.0), (0.0, 10.0), (30.0, 40.0)],
            closed: true,
        };
        let outer = square(0.0, 0.0, 40.0, 40.0);
        assert!(rasterize_pieces(&[outer.clone(), hole], clip).is_none());
        assert!(rasterize_pieces(&[outer.clone(), zigzag], clip).is_none());
        assert!(rasterize_pieces(std::slice::from_ref(&outer), clip).is_none());
        let mut nan = square(1.0, 1.0, 5.0, 5.0);
        nan.points[2].0 = f32::NAN;
        assert!(rasterize_pieces(&[outer, nan], clip).is_none());
    }

    /// The rounded-rect fast path's whole licence to exist, held to the same
    /// bar the rectangle fast path holds itself to — and one higher: the
    /// bytes are asserted equal **by bit pattern**, because this fast path
    /// claims to perform the walk's own operations in the walk's own order
    /// over the middle band rather than to approximate them.
    ///
    /// Swept over sub-pixel offsets, sizes from a few pixels to most of the
    /// clip, radii from a fraction of a pixel to a stadium, and the two
    /// transforms a screen actually applies — identity, a non-uniform scale
    /// (elliptical corners), and a mirrored one.
    #[test]
    fn the_rounded_rect_fast_path_matches_the_scanline_pass() {
        use crate::native::geometry::flatten::flatten_path;
        use vieww_foundation::{Path, Transform};

        let clip = Rect::new(0.0, 0.0, 24.0, 24.0);
        let steps = [0.0, 0.1, 0.25, 0.5, 0.6, 0.75, 0.9];
        for &ox in &steps {
            for &oy in &steps {
                for &(w, h) in &[(4.0f32, 3.0), (12.0, 2.25), (20.0, 18.75), (6.5, 6.5)] {
                    for &radius in &[0.5f32, 2.0, 3.25, 6.0] {
                        let rect = Rect::new(2.0 + ox, 2.0 + oy, 2.0 + ox + w, 2.0 + oy + h);
                        let path = Path::rounded_rect(rect, radius);
                        for transform in [
                            Transform::IDENTITY,
                            Transform::new(1.5, 0.0, 0.0, 2.0, 3.0, 7.0),
                            Transform::new(-1.25, 0.0, 0.0, 1.0, 40.0, 1.5),
                        ] {
                            let polylines = flatten_path(&path, transform);
                            let Some((back, back_radius)) = path.as_rounded_rect() else {
                                panic!("a rounded rect of {rect:?} r{radius} was not recognized");
                            };
                            // The device rectangle under an axis-aligned
                            // transform: the corners' extrema.
                            let corners = [
                                transform.apply(vieww_foundation::Offset::new(back.left, back.top)),
                                transform
                                    .apply(vieww_foundation::Offset::new(back.right, back.top)),
                                transform
                                    .apply(vieww_foundation::Offset::new(back.right, back.bottom)),
                                transform
                                    .apply(vieww_foundation::Offset::new(back.left, back.bottom)),
                            ];
                            let (mut dl, mut dt) = (f32::INFINITY, f32::INFINITY);
                            let (mut dr, mut db) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
                            for c in corners {
                                dl = dl.min(c.dx);
                                dr = dr.max(c.dx);
                                dt = dt.min(c.dy);
                                db = db.max(c.dy);
                            }
                            let scale_y = transform.d.abs();
                            let rrect = RoundedRect {
                                left: dl,
                                top: dt,
                                right: dr,
                                bottom: db,
                                ry: back_radius * scale_y,
                            };
                            let fast = rrect_mask(rrect, &polylines, clip);
                            let general = rasterize_general(&polylines, clip, 1);
                            assert_eq!(
                                (fast.x0, fast.y0, fast.width, fast.height),
                                (general.x0, general.y0, general.width, general.height),
                                "bounds differ at {rect:?} r{radius} under {transform:?}"
                            );
                            for (i, (f, g)) in fast.data.iter().zip(general.data.iter()).enumerate()
                            {
                                assert_eq!(
                                    f.to_bits(),
                                    g.to_bits(),
                                    "coverage differs at index {i} for {rect:?} r{radius} \
                                     under {transform:?}: fast={f} general={g}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// A rounded rectangle the clip cuts to a corner: the fast path's band
    /// walk and the general walk agree there too, over the bytes, because a
    /// clip that bites the corner band is exactly the case where the middle
    /// band is empty and the fast path is the walk and nothing else.
    #[test]
    fn a_clipped_rounded_rect_matches_the_scanline_pass_by_bits() {
        use crate::native::geometry::flatten::flatten_path;
        use vieww_foundation::{Path, Transform};

        let rect = Rect::new(2.0, 2.0, 18.0, 14.0);
        let path = Path::rounded_rect(rect, 5.0);
        let polylines = flatten_path(&path, Transform::IDENTITY);
        let (back, radius) = path.as_rounded_rect().expect("recognized");
        let rrect = RoundedRect {
            left: back.left,
            top: back.top,
            right: back.right,
            bottom: back.bottom,
            ry: radius,
        };
        for clip in [
            Rect::new(0.0, 0.0, 24.0, 24.0),
            Rect::new(4.0, 3.0, 24.0, 24.0), // cuts the top-left corner band
            Rect::new(0.0, 0.0, 6.5, 24.0),  // cuts the right side entirely
            Rect::new(3.3, 8.8, 9.9, 24.0),  // cuts both bands and the middle
        ] {
            let fast = rrect_mask(rrect, &polylines, clip);
            let general = rasterize_general(&polylines, clip, 1);
            assert_eq!(
                (fast.x0, fast.y0, fast.width, fast.height),
                (general.x0, general.y0, general.width, general.height),
                "bounds differ under clip {clip:?}"
            );
            for (i, (f, g)) in fast.data.iter().zip(general.data.iter()).enumerate() {
                assert_eq!(
                    f.to_bits(),
                    g.to_bits(),
                    "coverage differs at index {i} under clip {clip:?}: fast={f} general={g}"
                );
            }
        }
    }

    #[test]
    fn a_half_covered_edge_pixel_is_half_covered() {
        // Right edge at x = 5.5: pixel column 5 is half in, half out.
        let mask = rasterize(
            &[square(2.0, 2.0, 5.5, 6.0)],
            Rect::new(0.0, 0.0, 10.0, 10.0),
        );
        assert!((mask.coverage_at(5, 3) - 0.5).abs() < 0.05);
        assert!((mask.coverage_at(4, 3) - 1.0).abs() < 1e-4);
        assert!(mask.coverage_at(6, 3) < 1e-4);
    }

    #[test]
    fn nonzero_winding_fills_overlap_of_same_direction_holes() {
        // Two same-wound squares overlapping: nonzero rule fills the union,
        // not xor.
        let mask = rasterize(
            &[square(0.0, 0.0, 6.0, 6.0), square(3.0, 3.0, 9.0, 9.0)],
            Rect::new(0.0, 0.0, 10.0, 10.0),
        );
        assert!(
            (mask.coverage_at(4, 4) - 1.0).abs() < 1e-4,
            "overlap should stay filled"
        );
        assert!((mask.coverage_at(1, 1) - 1.0).abs() < 1e-4);
        assert!((mask.coverage_at(7, 7) - 1.0).abs() < 1e-4);
    }

    /// The fast path's whole licence to exist: for every rectangle it claims,
    /// it must produce the bytes the scanline pass would have.
    ///
    /// Swept over sub-pixel offsets in both axes and over sizes from "narrower
    /// than a pixel" up, because that is where the two could differ — the
    /// interior of a large aligned rectangle is `1.0` under any implementation,
    /// and proves nothing.
    #[test]
    fn the_rect_fast_path_matches_the_scanline_pass() {
        let clip = Rect::new(0.0, 0.0, 24.0, 24.0);
        let steps = [0.0, 0.1, 0.25, 0.5, 0.6, 0.75, 0.9];
        for &ox in &steps {
            for &oy in &steps {
                for &w in &[0.3, 1.0, 2.5, 7.25, 19.0] {
                    for &h in &[0.3, 1.0, 2.5, 7.25, 19.0] {
                        let (x0, y0) = (2.0 + ox, 2.0 + oy);
                        let poly = square(x0, y0, x0 + w, y0 + h);
                        let fast = rasterize(std::slice::from_ref(&poly), clip);
                        // The same rectangle, described so `axis_aligned_rect`
                        // declines it: an extra collinear point makes it a
                        // five-point contour, which is the general path's
                        // problem and not the fast path's.
                        let mut general_points = poly.points.clone();
                        let mid = (
                            (general_points[0].0 + general_points[1].0) / 2.0,
                            general_points[0].1,
                        );
                        general_points.insert(1, mid);
                        let general = rasterize(
                            &[Polyline {
                                points: general_points,
                                closed: true,
                            }],
                            clip,
                        );

                        assert_eq!(
                            (fast.x0, fast.y0, fast.width, fast.height),
                            (general.x0, general.y0, general.width, general.height),
                            "bounds differ at {x0},{y0} {w}x{h}"
                        );
                        for (i, (f, g)) in fast.data.iter().zip(general.data.iter()).enumerate() {
                            assert!(
                                (f - g).abs() < 1e-6,
                                "coverage differs at index {i} for {x0},{y0} {w}x{h}: \
                                 fast={f} general={g}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// A rectangle the fast path must decline, so it does not quietly claim a
    /// shape it would get wrong.
    #[test]
    fn a_rotated_rectangle_is_not_taken_by_the_fast_path() {
        let rotated = Polyline {
            points: vec![(4.0, 2.0), (8.0, 6.0), (4.0, 10.0), (0.0, 6.0)],
            closed: true,
        };
        assert!(axis_aligned_rect(std::slice::from_ref(&rotated)).is_none());
        // And still rasterises: a diamond's centre is covered.
        let mask = rasterize(&[rotated], Rect::new(0.0, 0.0, 12.0, 12.0));
        assert!((mask.coverage_at(4, 6) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn a_hole_cut_by_opposite_winding_is_empty() {
        let outer = square(0.0, 0.0, 10.0, 10.0);
        let mut inner = square(3.0, 3.0, 7.0, 7.0);
        inner.points.reverse(); // opposite winding: nonzero rule cancels
        let mask = rasterize(&[outer, inner], Rect::new(0.0, 0.0, 10.0, 10.0));
        assert!(mask.coverage_at(5, 5) < 1e-4, "hole should not be filled");
        assert!((mask.coverage_at(1, 1) - 1.0).abs() < 1e-4);
    }

    // ── LCD subpixel coverage ────────────────────────────────────────────

    /// A five-point contour: the same rectangle `square` draws, with a
    /// collinear point inserted so [`axis_aligned_rect`] declines it and the
    /// *general* scanline pass runs — the path `rasterize_lcd` always takes.
    fn general_rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Polyline {
        let mut points = vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        points.insert(1, ((x0 + x1) / 2.0, y0));
        Polyline {
            points,
            closed: true,
        }
    }

    /// The identity the LCD mask exists under: its three channels average to
    /// the gray coverage of the same shape, per pixel, for any shape and any
    /// sub-pixel placement. Swept over horizontal offsets in thirds of a
    /// pixel — where the channels disagree most — and over a rotated diamond,
    /// because a shape with slanted edges is where "sum of three bands ==
    /// whole-pixel overlap" is easiest to get subtly wrong.
    #[test]
    fn lcd_channels_average_to_the_gray_coverage() {
        let clip = Rect::new(0.0, 0.0, 24.0, 24.0);
        let shapes: Vec<Polyline> = vec![
            general_rect(2.0, 2.0, 9.5, 8.25),
            general_rect(2.25, 3.0, 10.0, 9.0),
            general_rect(3.1, 2.4, 11.75, 7.0),
            Polyline {
                points: vec![(12.0, 2.0), (18.0, 8.0), (12.0, 14.0), (6.0, 8.0)],
                closed: true,
            },
        ];
        for (i, poly) in shapes.iter().enumerate() {
            let gray = rasterize(std::slice::from_ref(poly), clip);
            let lcd = rasterize_lcd(std::slice::from_ref(poly), clip);
            assert_eq!(
                (gray.x0, gray.y0, gray.width, gray.height),
                (lcd.x0, lcd.y0, lcd.width, lcd.height),
                "bounds differ for shape {i}"
            );
            for y in 0..gray.height {
                for x in 0..gray.width {
                    let g = gray.coverage_at(gray.x0 + x as i32, gray.y0 + y as i32);
                    let [r, gr, b] = lcd.coverage_at(lcd.x0 + x as i32, lcd.y0 + y as i32);
                    let avg = (r + gr + b) / 3.0;
                    assert!(
                        (avg - g).abs() < 1e-5,
                        "shape {i} pixel ({x},{y}): lcd avg {avg} != gray {g} \
                         (channels {r}/{gr}/{b})"
                    );
                }
            }
        }
    }

    /// The whole point of the mode, in one assertion: a vertical edge at the
    /// pixel centre reads as full R, half G, no B — three different numbers
    /// where gray would have to say "two-thirds of a pixel" for all three
    /// sub-pixels at once.
    #[test]
    fn lcd_resolves_a_centred_vertical_edge_into_three_coverages() {
        // Ink covers [2.0, 2.5): pixel 2's R band [2.0, 2.333) is fully
        // covered, G band [2.333, 2.667) half, B band none. Rows 3..5 are
        // interior vertically, so all four subsamples agree.
        let mask = rasterize_lcd(
            &[general_rect(2.0, 2.0, 2.5, 6.0)],
            Rect::new(0.0, 0.0, 10.0, 10.0),
        );
        let [r, g, b] = mask.coverage_at(2, 3);
        assert!((r - 1.0).abs() < 1e-4, "R band fully covered, got {r}");
        assert!((g - 0.5).abs() < 1e-4, "G band half covered, got {g}");
        assert!(b < 1e-4, "B band uncovered, got {b}");
        // And to its left, pixel 1 is entirely outside the shape.
        assert_eq!(mask.coverage_at(1, 3), [0.0, 0.0, 0.0]);
        // While the gray rasterizer must average the same edge into one value.
        let gray = rasterize(
            &[general_rect(2.0, 2.0, 2.5, 6.0)],
            Rect::new(0.0, 0.0, 10.0, 10.0),
        );
        let c = gray.coverage_at(2, 3);
        assert!((c - 0.5).abs() < 1e-4, "gray edge, got {c}");
    }

    /// A purely *vertical* fraction — a horizontal edge, no sub-column
    /// asymmetry — must leave the three channels equal, because LCD changes
    /// the horizontal axis only. Equal channels is also exactly the case
    /// where LCD compositing degenerates to gray compositing.
    ///
    /// "Equal" here means equal to float rounding, not bit-identical: the
    /// band boundaries are `j/3`, which is not exact in `f32`, so the three
    /// bands' overlaps can differ in the last bit or two. A *split* — what
    /// this test exists to exclude — is orders of magnitude larger (the
    /// centred-edge test above reads 1.0/0.5/0.0), so the tolerance is tight
    /// against one and enormous against the other.
    #[test]
    fn lcd_leaves_channels_equal_for_purely_vertical_fractions() {
        // Top edge at y = 2.5: row 2 is covered by subsamples 2.625 and 2.875
        // only — one half vertically, fully horizontally.
        let mask = rasterize_lcd(
            &[general_rect(2.0, 2.5, 6.0, 6.0)],
            Rect::new(0.0, 0.0, 10.0, 10.0),
        );
        let [r, g, b] = mask.coverage_at(3, 2);
        assert!((r - 0.5).abs() < 1e-4, "R half, got {r}");
        assert!(
            (r - g).abs() < 1e-5,
            "vertical fraction must not split channels: {r} vs {g}"
        );
        assert!(
            (g - b).abs() < 1e-5,
            "vertical fraction must not split channels: {g} vs {b}"
        );
    }

    // --- the row-parallel walk ----------------------------------------------

    /// A deterministic pseudo-random polygon soup: irregular, sometimes
    /// self-intersecting, spread across every row of the clip — the kind of
    /// input whose active-edge table carries edges across many rows, which
    /// is exactly what a chunk boundary has to reproduce. An LCG, not
    /// `rand`: no new dependency, and a fixed seed is part of the test.
    fn soup(count: usize, seed: u64) -> Vec<Polyline> {
        fn lcg(state: &mut u64) -> f32 {
            *state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((*state >> 33) as f64 / ((u64::MAX >> 33) as f64) * 200.0) as f32
        }
        let mut state = seed;
        let mut polylines = Vec::new();
        for _ in 0..count {
            let sides = 3 + (lcg(&mut state) as usize) % 5;
            let cx = lcg(&mut state) + 20.0;
            let cy = lcg(&mut state) + 20.0;
            let r = 2.0 + lcg(&mut state) * 24.0;
            let rot = lcg(&mut state) * std::f32::consts::TAU;
            let mut points = Vec::with_capacity(sides);
            for i in 0..sides {
                let a = rot + (i as f32 / sides as f32) * std::f32::consts::TAU;
                points.push((cx + r * a.cos(), cy + r * a.sin()));
            }
            polylines.push(Polyline {
                points,
                closed: true,
            });
        }
        polylines
    }

    fn assert_same_mask(a: &CoverageMask, b: &CoverageMask) {
        assert_eq!(a.x0, b.x0, "origin x");
        assert_eq!(a.y0, b.y0, "origin y");
        assert_eq!(a.width, b.width, "width");
        assert_eq!(a.height, b.height, "height");
        assert_eq!(a.data.len(), b.data.len(), "data length");
        for (index, (x, y)) in a.data.iter().zip(b.data.iter()).enumerate() {
            assert_eq!(
                x.to_bits(),
                y.to_bits(),
                "pixel {index} differs as bits: {:?} vs {:?}",
                x,
                y
            );
        }
    }

    #[test]
    fn parallel_rows_match_the_serial_walk_bit_for_bit() {
        let clip = Rect::new(0.0, 0.0, 160.0, 160.0);
        for seed in [1u64, 7, 42] {
            let polylines = soup(40, seed);
            let serial = rasterize_general(&polylines, clip, 1);
            for request in [2usize, 4, 7, 64] {
                let parallel = rasterize_general(&polylines, clip, request);
                assert_same_mask(&serial, &parallel);
            }
        }
    }

    /// The walk as it was before its active edges kept their `x` order:
    /// crossings collected in admission order, stable-sorted by `x` four
    /// times a row. The reference [`crossings_come_in_the_stable_sort_order`]
    /// holds the walk to, bit for bit.
    fn reference_walk(polylines: &[Polyline], clip_bounds: Rect) -> CoverageMask {
        let edges = edges_from(polylines);
        if edges.is_empty() || clip_bounds.is_empty() {
            return CoverageMask::empty();
        }
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
        );
        for edge in &edges {
            min_x = min_x.min(edge.x0).min(edge.x1);
            max_x = max_x.max(edge.x0).max(edge.x1);
            min_y = min_y.min(edge.y0).min(edge.y1);
            max_y = max_y.max(edge.y0).max(edge.y1);
        }
        let bx0 = min_x.floor().max(clip_bounds.left) as i32;
        let bx1 = max_x.ceil().min(clip_bounds.right) as i32;
        let by0 = min_y.floor().max(clip_bounds.top) as i32;
        let by1 = max_y.ceil().min(clip_bounds.bottom) as i32;
        if bx1 <= bx0 || by1 <= by0 {
            return CoverageMask::empty();
        }
        let width = (bx1 - bx0) as u32;
        let height = (by1 - by0) as u32;
        let mut data = vec![0.0f32; (width as usize) * (height as usize)];
        let mut order: Vec<usize> = (0..edges.len()).collect();
        order.sort_unstable_by(|&a, &b| edges[a].ymin.total_cmp(&edges[b].ymin));
        let mut pending = 0;
        let mut active: Vec<usize> = Vec::new();
        let mut row = vec![0.0f32; width as usize];
        let mut crossings: Vec<(f32, i32)> = Vec::new();
        for py in by0..by1 {
            let (row_top, row_bottom) = (py as f32, py as f32 + 1.0);
            while pending < order.len() && edges[order[pending]].ymin < row_bottom {
                active.push(order[pending]);
                pending += 1;
            }
            active.retain(|&index| edges[index].ymax > row_top);
            if active.is_empty() {
                continue;
            }
            row.iter_mut().for_each(|c| *c = 0.0);
            for &sub in &SUBSAMPLE_OFFSETS {
                let sy = py as f32 + sub;
                crossings.clear();
                for &index in &active {
                    let edge = &edges[index];
                    if sy < edge.ymin || sy >= edge.ymax {
                        continue;
                    }
                    let t = (sy - edge.y0) / (edge.y1 - edge.y0);
                    crossings.push((edge.x0 + t * (edge.x1 - edge.x0), edge.winding));
                }
                crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (mut winding, mut start) = (0i32, None);
                for &(x, w) in &crossings {
                    let was = winding != 0;
                    winding += w;
                    if !was && winding != 0 {
                        start = Some(x);
                    } else if was && winding == 0 {
                        if let Some(s) = start.take() {
                            accumulate_span(&mut row, bx0, width, s, x);
                        }
                    }
                }
            }
            let dest = &mut data[(py - by0) as usize * width as usize..][..width as usize];
            for (d, s) in dest.iter_mut().zip(row.iter()) {
                *d = (*s * SUBSAMPLE_WEIGHT).clamp(0.0, 1.0);
            }
        }
        CoverageMask {
            x0: bx0,
            y0: by0,
            width,
            height,
            data,
        }
    }

    /// The walk keeps its active edges in `x` order instead of sorting
    /// each subsample's crossings: the masks are the old walk's, bit for
    /// bit, serial and parallel — on the soup, on long self-crossing
    /// zig-zags (a sparkline's stroke: dozens of crossings a scanline, far
    /// from admission order), and on edges that meet at one `x`.
    #[test]
    fn crossings_come_in_the_stable_sort_order() {
        let clip = Rect::new(0.0, 0.0, 220.0, 220.0);
        let mut shapes: Vec<Vec<Polyline>> =
            [3u64, 11, 29, 57].iter().map(|&s| soup(30, s)).collect();
        // Zig-zags: one closed outline back and forth across the clip, so a
        // scanline crosses many edges whose admission order is unrelated to x.
        for teeth in [8usize, 24, 40] {
            let mut points = Vec::new();
            for k in 0..=teeth {
                let x = 5.0 + 210.0 * k as f32 / teeth as f32;
                points.push((x, if k % 2 == 0 { 10.0 } else { 200.0 }));
            }
            for k in (0..=teeth).rev() {
                let x = 9.0 + 200.0 * k as f32 / teeth as f32;
                points.push((x, if k % 2 == 0 { 30.0 } else { 180.0 }));
            }
            shapes.push(vec![Polyline {
                points,
                closed: true,
            }]);
        }
        // Coincident crossings: two triangles sharing an edge, and a square
        // traced twice in opposite directions.
        shapes.push(vec![
            Polyline {
                points: vec![(20.0, 20.0), (100.0, 150.0), (20.0, 150.0)],
                closed: true,
            },
            Polyline {
                points: vec![(20.0, 20.0), (100.0, 150.0), (180.0, 20.0)],
                closed: true,
            },
        ]);
        shapes.push(vec![
            Polyline {
                points: vec![(40.0, 40.0), (90.0, 40.0), (90.0, 90.0), (40.0, 90.0)],
                closed: true,
            },
            Polyline {
                points: vec![(40.0, 40.0), (40.0, 90.0), (90.0, 90.0), (90.0, 40.0)],
                closed: true,
            },
        ]);
        for polylines in &shapes {
            let want = reference_walk(polylines, clip);
            for request in [1usize, 3, 8] {
                assert_same_mask(&want, &rasterize_general(polylines, clip, request));
            }
        }
    }

    /// The LCD walk as it was before its active edges kept their `x` order:
    /// crossings collected in admission order, stable-sorted by `x` four
    /// times a row — `reference_walk`'s shape, at three times the horizontal
    /// resolution. [`lcd_crossings_come_in_the_stable_sort_order`] holds the
    /// walk to it, bit for bit.
    fn reference_lcd_walk(polylines: &[Polyline], clip_bounds: Rect) -> LcdMask {
        let edges = edges_from(polylines);
        if edges.is_empty() || clip_bounds.is_empty() {
            return LcdMask::empty();
        }
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
        );
        for edge in &edges {
            min_x = min_x.min(edge.x0).min(edge.x1);
            max_x = max_x.max(edge.x0).max(edge.x1);
            min_y = min_y.min(edge.y0).min(edge.y1);
            max_y = max_y.max(edge.y0).max(edge.y1);
        }
        let bx0 = min_x.floor().max(clip_bounds.left) as i32;
        let bx1 = max_x.ceil().min(clip_bounds.right) as i32;
        let by0 = min_y.floor().max(clip_bounds.top) as i32;
        let by1 = max_y.ceil().min(clip_bounds.bottom) as i32;
        if bx1 <= bx0 || by1 <= by0 {
            return LcdMask::empty();
        }
        let width = (bx1 - bx0) as u32;
        let height = (by1 - by0) as u32;
        let sub_width = width as usize * LCD_SUBPIXELS;
        let mut data = vec![0.0f32; sub_width * height as usize];
        let mut order: Vec<usize> = (0..edges.len()).collect();
        order.sort_unstable_by(|&a, &b| edges[a].ymin.total_cmp(&edges[b].ymin));
        let mut pending = 0usize;
        let mut active: Vec<usize> = Vec::new();
        let mut row = vec![0.0f32; sub_width];
        let mut crossings: Vec<(f32, i32)> = Vec::new();
        for py in by0..by1 {
            let (row_top, row_bottom) = (py as f32, py as f32 + 1.0);
            while pending < order.len() && edges[order[pending]].ymin < row_bottom {
                active.push(order[pending]);
                pending += 1;
            }
            active.retain(|&index| edges[index].ymax > row_top);
            if active.is_empty() {
                continue;
            }
            row.iter_mut().for_each(|c| *c = 0.0);
            for &sub in &SUBSAMPLE_OFFSETS {
                let sy = py as f32 + sub;
                crossings.clear();
                for &index in &active {
                    let edge = &edges[index];
                    if sy < edge.ymin || sy >= edge.ymax {
                        continue;
                    }
                    let t = (sy - edge.y0) / (edge.y1 - edge.y0);
                    crossings.push((edge.x0 + t * (edge.x1 - edge.x0), edge.winding));
                }
                crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (mut winding, mut start) = (0i32, None);
                for &(x, w) in &crossings {
                    let was = winding != 0;
                    winding += w;
                    if !was && winding != 0 {
                        start = Some(x);
                    } else if was && winding == 0 {
                        if let Some(s) = start.take() {
                            accumulate_span_lcd(&mut row, bx0, sub_width, s, x);
                        }
                    }
                }
            }
            let dest = &mut data[(py - by0) as usize * sub_width..][..sub_width];
            for (d, s) in dest.iter_mut().zip(row.iter()) {
                *d = (s * SUBSAMPLE_WEIGHT * LCD_SUBPIXELS as f32).clamp(0.0, 1.0);
            }
        }
        LcdMask {
            x0: bx0,
            y0: by0,
            width,
            height,
            data,
        }
    }

    /// `assert_same_mask`, three channels wide: LCD masks agree as bits.
    fn assert_same_lcd_mask(a: &LcdMask, b: &LcdMask) {
        assert_eq!(a.x0, b.x0, "origin x");
        assert_eq!(a.y0, b.y0, "origin y");
        assert_eq!(a.width, b.width, "width");
        assert_eq!(a.height, b.height, "height");
        assert_eq!(a.data.len(), b.data.len(), "data length");
        for (index, (x, y)) in a.data.iter().zip(b.data.iter()).enumerate() {
            assert_eq!(
                x.to_bits(),
                y.to_bits(),
                "channel {index} differs as bits: {:?} vs {:?}",
                x,
                y
            );
        }
    }

    /// The LCD walk keeps its active edges in `x` order instead of sorting
    /// each subsample's crossings — the repair the gray walk made, applied to
    /// this walk — so its masks are the old stable-sort walk's, bit for bit:
    /// on the LCD tests' own shapes (general-path rectangles at sub-pixel
    /// offsets in thirds of a pixel, where the channels disagree most, and a
    /// rotated diamond, whose slanted edges are where a crossing order is
    /// easiest to get subtly wrong), on the soup, and on the adversarial
    /// families the gray pinning test uses — zig-zags whose admission order
    /// is unrelated to `x`, and edges that meet at one `x`, where the
    /// `(x, rank)` tie-break is the whole answer.
    #[test]
    fn lcd_crossings_come_in_the_stable_sort_order() {
        let clip = Rect::new(0.0, 0.0, 220.0, 220.0);
        let mut shapes: Vec<Vec<Polyline>> =
            [3u64, 11, 29, 57].iter().map(|&s| soup(30, s)).collect();
        // The LCD tests' shapes: `general_rect` at the three sub-pixel
        // offsets `lcd_channels_average_to_the_gray_coverage` sweeps, and its
        // rotated diamond.
        shapes.push(vec![general_rect(2.0, 2.0, 9.5, 8.25)]);
        shapes.push(vec![general_rect(2.25, 3.0, 10.0, 9.0)]);
        shapes.push(vec![general_rect(3.1, 2.4, 11.75, 7.0)]);
        shapes.push(vec![Polyline {
            points: vec![(12.0, 2.0), (18.0, 8.0), (12.0, 14.0), (6.0, 8.0)],
            closed: true,
        }]);
        // Zig-zags: one closed outline back and forth across the clip, so a
        // scanline crosses many edges whose admission order is unrelated to x.
        for teeth in [8usize, 24, 40] {
            let mut points = Vec::new();
            for k in 0..=teeth {
                let x = 5.0 + 210.0 * k as f32 / teeth as f32;
                points.push((x, if k % 2 == 0 { 10.0 } else { 200.0 }));
            }
            for k in (0..=teeth).rev() {
                let x = 9.0 + 200.0 * k as f32 / teeth as f32;
                points.push((x, if k % 2 == 0 { 30.0 } else { 180.0 }));
            }
            shapes.push(vec![Polyline {
                points,
                closed: true,
            }]);
        }
        // Coincident crossings: two triangles sharing an edge, and a square
        // traced twice in opposite directions.
        shapes.push(vec![
            Polyline {
                points: vec![(20.0, 20.0), (100.0, 150.0), (20.0, 150.0)],
                closed: true,
            },
            Polyline {
                points: vec![(20.0, 20.0), (100.0, 150.0), (180.0, 20.0)],
                closed: true,
            },
        ]);
        shapes.push(vec![
            Polyline {
                points: vec![(40.0, 40.0), (90.0, 40.0), (90.0, 90.0), (40.0, 90.0)],
                closed: true,
            },
            Polyline {
                points: vec![(40.0, 40.0), (40.0, 90.0), (90.0, 90.0), (90.0, 40.0)],
                closed: true,
            },
        ]);
        for polylines in &shapes {
            let want = reference_lcd_walk(polylines, clip);
            assert_same_lcd_mask(&want, &rasterize_lcd(polylines, clip));
        }
    }

    #[test]
    fn an_edge_spanning_every_chunk_is_carried_into_each_chunk() {
        // A tall triangle whose edges cross chunk boundaries over and over:
        // each chunk must inherit the active edges the serial walk would
        // have built by its first row, or the interior comes out zero.
        let tall = Polyline {
            points: vec![(10.0, 0.0), (150.0, 40.0), (80.0, 300.0)],
            closed: true,
        };
        let clip = Rect::new(0.0, 0.0, 160.0, 320.0);
        let serial = rasterize_general(std::slice::from_ref(&tall), clip, 1);
        let parallel = rasterize_general(std::slice::from_ref(&tall), clip, 4);
        assert_same_mask(&serial, &parallel);
        // And the interior is not vacuously zero on both sides — the test
        // would pass against an empty mask without this.
        assert!(serial.coverage_at(80, 150) > 0.5);
    }

    #[test]
    fn the_entry_point_agrees_with_the_serial_walk_whatever_the_machine() {
        // `rasterize` reads the environment and the core count, so the
        // worker count it picks is machine-dependent — that is the point of
        // this assertion: on every machine, including a one-core one, the
        // bytes are the serial walk's bytes.
        let polylines = soup(20, 9);
        let clip = Rect::new(0.0, 0.0, 160.0, 160.0);
        let entry = rasterize(&polylines, clip);
        let serial = rasterize_general(&polylines, clip, 1);
        assert_same_mask(&entry, &serial);
    }

    #[test]
    fn the_thread_decision_gates_on_size_and_ceiling() {
        // Both gates, named: the GPU present path's 48 and the CPU present
        // path's 128 — `raster_min_parallel_dim` picks between them by the
        // process-wide small-mask setting, and these assertions pin each.
        let small = RASTER_MIN_PARALLEL_DIM;
        let serial_small = RASTER_MIN_PARALLEL_DIM_SERIAL_SMALL;
        // Small on either axis: serial, whatever was asked. The gate is
        // 48 on the GPU path now the workers are a persistent pool rather
        // than a spawn per mask — a sparkline's 198x99 coverage qualifies,
        // a glyph-sized mask does not.
        assert_eq!(thread_workers_for(4, 32, 300, small), 1);
        assert_eq!(thread_workers_for(4, 300, 32, small), 1);
        assert_eq!(thread_workers_for(4, 47, 4096, small), 1);
        // A sparkline-sized mask is parallel on the GPU path's gate...
        assert_eq!(thread_workers_for(4, 198, 99, small), 4);
        // ...and serial on the CPU path's, whose floor it sits under.
        assert_eq!(thread_workers_for(4, 198, 99, serial_small), 1);
        assert_eq!(thread_workers_for(4, 127, 4096, serial_small), 1);
        assert_eq!(thread_workers_for(4, 4096, 127, serial_small), 1);
        // A serial request stays serial on any mask.
        assert_eq!(thread_workers_for(1, 800, 600, small), 1);
        // A big mask gets the request, capped by the rows' granularity
        // (600 rows / 16) and then by the hard ceiling.
        assert_eq!(thread_workers_for(3, 800, 600, small), 3);
        assert_eq!(thread_workers_for(18, 800, 600, small), 8);
        assert_eq!(thread_workers_for(64, 800, 600, small), 8);
        // Both axes must clear the floor — a wide-but-short mask stays
        // serial, predictably, because the gate is a conjunction.
        assert_eq!(thread_workers_for(4, 4096, 32, small), 1);
        // Just over the floor on both axes: the granularity cap (130/16
        // = 8) admits the request.
        assert_eq!(thread_workers_for(4, 800, 130, small), 4);
    }

    #[test]
    fn the_small_mask_gate_defaults_to_the_cpu_present_path_s() {
        // A process that never says which present path it runs is one whose
        // compositing we cannot vouch for: the default keeps small masks
        // serial, the CPU path's gate. The set side of the setting is not
        // exercised here — flipping a process-wide switch from inside a
        // parallel test run races the timing tests that measure the raster
        // kinds (`native::reference`'s `raster_time_by_kind...`), and the
        // two gates themselves are pinned above, by name, through
        // `thread_workers_for`.
        assert_eq!(
            raster_min_parallel_dim(),
            RASTER_MIN_PARALLEL_DIM_SERIAL_SMALL
        );
    }

    #[test]
    fn the_env_request_fails_safe() {
        assert_eq!(
            raster_thread_request(Some("0"), 8),
            1,
            "0 is the off switch"
        );
        assert_eq!(raster_thread_request(Some("1"), 8), 1);
        assert_eq!(raster_thread_request(Some(" 4 "), 8), 4, "trimmed");
        assert_eq!(
            raster_thread_request(Some("nonsense"), 8),
            1,
            "unparseable is serial"
        );
        assert_eq!(raster_thread_request(None, 8), 8, "unset is the core count");
        assert_eq!(
            raster_thread_request(None, 0),
            1,
            "no cores reported is serial"
        );
    }
}

#[cfg(test)]
mod crossing_tests {
    //! The crossing interpolation, bit for bit against the scalar pair it
    //! widened. The rest of the walk is already pinned by
    //! `crossings_come_in_the_stable_sort_order`; this pins the arithmetic
    //! that feeds it.

    use super::{interpolate_active, ActiveEdge, Edge, EdgeTable};

    /// Random edges and an active list over them, every length 0..=9 so the
    /// four-edge groups and the 1-3 edge tails both run: lane i must be the
    /// scalar `x` for that edge, to the bit.
    #[test]
    fn edge_interpolation_matches_scalar_lane_for_lane() {
        struct Rng(u64);
        impl Rng {
            fn f(&mut self) -> f32 {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                (self.0 >> 40) as f32 / (1u64 << 24) as f32 * 1.3 - 0.15
            }
        }
        let canon = |v: f32| {
            if v.is_nan() {
                f32::NAN.to_bits()
            } else {
                v.to_bits()
            }
        };
        let mut rng = Rng(0xC0FF_EE01_2345_6789);
        for n in 0..=9usize {
            let edges: Vec<Edge> = (0..24)
                .map(|_| {
                    let x0 = rng.f() * 400.0;
                    let y0 = rng.f() * 200.0;
                    let x1 = x0 + rng.f() * 60.0;
                    // A real edge table never holds a zero y-span (they are
                    // dropped at build); keep the denominator clear of it.
                    let y1 = y0 + 0.01 + rng.f() * 40.0;
                    Edge {
                        x0,
                        y0,
                        x1,
                        y1,
                        ymin: y0.min(y1),
                        ymax: y0.max(y1),
                        winding: 1,
                    }
                })
                .collect();
            let table = EdgeTable {
                edges: &edges,
                order: &[],
            };
            let mut active: Vec<ActiveEdge> = (0..n)
                .map(|i| ActiveEdge {
                    rank: i,
                    edge: (i * 7 + 3) % edges.len(),
                    x: 0.0,
                })
                .collect();
            let scalar_x: Vec<f32> = active
                .iter()
                .map(|a| {
                    let edge = &edges[a.edge];
                    let t = (0.37 - edge.y0) / (edge.y1 - edge.y0);
                    edge.x0 + t * (edge.x1 - edge.x0)
                })
                .collect();
            interpolate_active(&mut active, &table, 0.37);
            for (a, sx) in active.iter().zip(scalar_x) {
                assert_eq!(canon(a.x), canon(sx), "lane {sx:?} against the walk");
            }
        }
    }
}
