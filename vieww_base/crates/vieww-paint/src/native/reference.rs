//! The CPU reference renderer: the oracle every backend is measured against.
//!
//! Spec §12.1: "a complete CPU implementation of the same Frame command set
//! ... deliberately slow and deliberately simple; its job is to be obviously
//! right so the GPU can be measurably right." [`NativeRenderer`] is that
//! implementation — and, since the `gpu`/`hybrid`/`cpu` vello-based backends
//! this crate used to also ship were removed entirely, it is now the
//! renderer itself rather than one oracle among several. Its public shape
//! (`new`, `render_to_pixels`, `render_to_png`, `render_damaged`) is the
//! same one those backends used to share, so an existing call site that
//! targeted one of them swaps by import rather than by rewrite. See
//! `docs/RENDERER-MIGRATION.md` for the full migration history.
//!
//! # What it does differently from vello, on purpose
//!
//! Every [`vieww_foundation::BlendMode`] composites correctly and none are
//! substituted (spec §7.2) — [`SceneReport::unsupported_blends`] is wired
//! for parity with vello's report shape but this renderer never increments
//! it, because [`PushLayer`](crate::Command::PushLayer) always
//! resolves into its own isolated buffer before compositing onto its parent
//! (see the walk below), which is what confines the six coverage-changing
//! modes to their own layer instead of letting them escape across the whole
//! target the way vello's un-isolated compositor does (audited in
//! `docs/RENDERER-MIGRATION.md`, reproducing the measurement spec §7.2
//! cites).

use std::fmt;
use std::time::Duration;

use crate::{Clip, Command, Damage, Scene};
use vieww_foundation::{Color, MemoryPressure, Offset, Rect, Transform, Trim};

use super::clip::{clip_bounds, resolve_clip_cached, ClipCache};
use super::color::{over, Premul};
use super::color_glyphs::{ColorGlyph, ColorGlyphCache};
use super::fill_cache::FillCache;
use super::geometry::{flatten::flatten_path, stroke::stroke_to_polygons};
use super::glyph::GlyphCache;
use super::glyph_raster::GlyphRasterCache;
use super::gradient;
use super::image::{
    invert as invert_transform, minification_ratio, sample_device_pixel_mipped,
    sample_device_pixel_with, ImageRows, MipCache,
};
use super::linear::{blend_with_pipeline, ColorPipeline};
use super::pool::{PoolStats, TargetPool};
use super::rounded_rect::rounded_rect_polygon_transformed;
use super::shadow::ShadowCache;
use super::target::Target;
use super::{effects, Pixels};

#[derive(Debug)]
pub enum RendererError {
    Render(String),
}

impl fmt::Display for RendererError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Render(message) => write!(f, "vieww's native renderer: {message}"),
        }
    }
}

impl std::error::Error for RendererError {}

/// The pixels one more region replay is worth: the fixed cost of walking
/// the scene and setting up the commands a small region touches, in units of
/// repainted pixels. Measured on market-watch at 1081x2340 — a thin region's
/// replay ~0.1-0.2 ms, repainting ~14 ns a pixel.
const REPLAY_WORTH_PX: f32 = 16_384.0;

/// Merge damage regions for the CPU's retained repaint.
///
/// # Why the renderer merges what `Damage` kept apart
///
/// [`Damage`] keeps up to [`MAX_REGIONS`](crate::MAX_REGIONS) separate
/// rectangles because on a GPU an extra region is one scissor change. Here it
/// is a **whole replay of the scene**: every command is tested against the
/// region, layers are never skipped, and an effect (a shadow's blur, a
/// filtered layer) is computed against the full surface once per region so
/// its edge pixels match a full frame. A scrolled panel reports one region per
/// card that moved — eleven for a settings page — and the repaint cost eleven
/// replays: measured at 1280x800, 171 ms against 31 ms for the whole window
/// from scratch, and 926 ms at a device ratio of 2.
///
/// So regions are merged while the pixels the merge wastes are few: at most
/// a quarter of the two pieces, plus what one replay is worth. Neighbouring
/// strips (the usual case) merge for a few slivers of waste; two changes in
/// far corners stay apart.
///
/// The allowance was "the union is at most twice the pieces" until a replay
/// stopped rasterising shapes outside its region (`paint_shape`) and stopped
/// opening layers that miss it (`skippable_layers`). With replays that
/// expensive, doubling the pixels to save one was a bargain; it also
/// compounded — each merge made a bigger piece that licensed a bigger next
/// one — and a live list's frame (the band a row leaves through, a strip,
/// six price cells) snowballed into one region over 86% of the screen on
/// six frames in ten, costing more than a full repaint. A replay now costs
/// about what [`REPLAY_WORTH_PX`] pixels do, so that is what a merge may
/// spend to save one.
fn coalesce_for_replay(mut regions: Vec<Rect>) -> Vec<Rect> {
    loop {
        let mut best: Option<(usize, usize, f32)> = None;
        for i in 0..regions.len() {
            for j in (i + 1)..regions.len() {
                let (a, b) = (regions[i], regions[j]);
                let union = a.union(b).area();
                let pieces = a.area() + b.area();
                if union - pieces <= 0.25 * pieces + REPLAY_WORTH_PX
                    && best.is_none_or(|(_, _, u)| union < u)
                {
                    best = Some((i, j, union));
                }
            }
        }
        let Some((i, j, _)) = best else {
            return regions;
        };
        let b = regions.swap_remove(j);
        let a = regions.swap_remove(i);
        regions.push(a.union(b));
    }
}

/// For each `PushLayer` a region replay may skip when the layer's bounds miss
/// the region, the index of its `PopLayer`; `None` everywhere else.
///
/// A replay used to open, clear and composite every layer in the scene for
/// every region, whether or not the layer came near it — on a list whose
/// rows are layers, each region cost most of a frame, and a live feed's ten
/// small regions cost more than repainting the screen (the Redmi's CPU path,
/// 2026-11-15: 63 ms a frame for a fifth of the pixels, against 55 ms in
/// full).
///
/// Only a plain group qualifies: source-over and unfiltered, where
/// compositing nothing changes nothing. A filter reaches past the bounds it
/// was given, and the other blend modes can change the destination with an
/// empty source, so those are always replayed, as before. A layer's bounds
/// are the union of what it encloses, so missing the region means every
/// command inside misses it too.
fn skippable_layers(commands: &[Command]) -> Vec<Option<usize>> {
    let mut ends = vec![None; commands.len()];
    let mut open: Vec<(usize, bool)> = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        match command {
            Command::PushLayer { blend, filter, .. } => {
                open.push((
                    index,
                    *blend == vieww_foundation::BlendMode::Normal && filter.is_noop(),
                ));
            }
            Command::PopLayer => {
                if let Some((push, plain)) = open.pop() {
                    if plain {
                        ends[push] = Some(index);
                    }
                }
            }
            _ => {}
        }
    }
    ends
}

/// The per-frame index a damaged frame's region replays walk: memoised
/// bounds, a y-banded admission table for the content commands, and the
/// layer list, so a region visits only the commands that can reach it.
///
/// # What this replaces, and what it must not change
///
/// The region walk used to iterate the whole command list per region with a
/// `Command::bounds()` call at every step - and `bounds()` is measured, not
/// remembered: a path walks its points, a glyph run walks its glyphs, a
/// stroke inflates, a shadow reaches. Sixteen damage regions over a
/// twenty-thousand-row scene paid that three hundred and twenty thousand
/// times for the handful of commands that would ever draw (the Stylo's
/// damaged-frame anomaly: 30 ms of raster for 8.6% of the screen - PENDING
/// 4.6). A tick on a phone pays a smaller version of the same every frame.
///
/// Per frame, once: every command's `bounds()` (N walks, not R x N), the
/// content commands admitted into 64-px y bands like the fill walk's
/// `EdgeTable` admits edges, and the layer list. Per region: the bands it
/// spans are scanned (a stamp dedups commands tall enough to sit in several
/// bands), the survivors are merged with the layer list in command order,
/// and the group-skip rule runs where it always did - at a plain group's
/// `PushLayer`, when the group's own bounds miss the region, the whole
/// block is dropped. Layer commands are applied however they reach, exactly
/// as before: the stack has to stay balanced across the commands that do
/// draw.
///
/// The applied list is therefore the same commands in the same order the
/// full walk produced, and `skipped_commands` is `len - applied.len()` -
/// the sum the walk accumulated (one per skipped content command,
/// `pop - push + 1` per skipped group) is exactly the complement of the
/// applied set. `damage_replay_index_matches_the_full_walk` pins the
/// identity; `coalesced_retained_repaint_matches_a_full_frame` and
/// `raster-identity.sh` hold the pixels.
struct ReplayIndex {
    /// `Command::bounds()`, once per command per frame.
    bounds: Vec<Rect>,
    /// Content (non-layer) commands by 64-px y band, ascending within each
    /// band; a command spanning several bands is admitted to each.
    bands: Vec<Vec<u32>>,
    /// Push/Pop commands in command order - they are applied regardless of
    /// their own bounds, so they cannot live in the bands.
    layers: Vec<u32>,
    /// Per-command dedup stamp for the current region's band scan.
    stamp: Vec<u32>,
    epoch: u32,
}

/// The y band height, in device pixels. Rows are the unit damage arrives in
/// (a tick, a jumped-to list row), 64 px covers the card-plus-shadow class
/// of content with one or two bands, and the band count for a 2.75x phone
/// surface stays in the dozens.
const REPLAY_BAND: f32 = 64.0;

impl ReplayIndex {
    fn build(commands: &[Command], height: u32) -> Self {
        let n = commands.len();
        let nbands = (height as f32 / REPLAY_BAND).ceil().max(1.0) as usize;
        let mut index = ReplayIndex {
            bounds: Vec::with_capacity(n),
            bands: vec![Vec::new(); nbands],
            layers: Vec::new(),
            stamp: vec![0; n],
            epoch: 0,
        };
        for (i, command) in commands.iter().enumerate() {
            let bounds = command.bounds();
            index.bounds.push(bounds);
            if matches!(command, Command::PushLayer { .. } | Command::PopLayer) {
                index.layers.push(i as u32);
                continue;
            }
            if bounds.is_empty() {
                continue;
            }
            // Admission by y span, clamped to the surface: a command whose
            // bounds sit partly off-surface is still admitted to the edge
            // band - the emit test is the region intersect, not the band.
            let first = (bounds.top.max(0.0) / REPLAY_BAND).floor() as usize;
            let last = ((bounds.bottom.min(height as f32) - f32::EPSILON) / REPLAY_BAND)
                .floor()
                .max(first as f32) as usize;
            for band in first..=last.min(nbands - 1) {
                index.bands[band].push(i as u32);
            }
        }
        index
    }

    /// The commands `region` replays, in command order: content commands
    /// whose bounds intersect it, plus every layer command outside a
    /// group-skipped block. Written into `out` (reused across regions).
    fn applied_for(&mut self, ends: &[Option<usize>], region: Rect, out: &mut Vec<u32>) {
        out.clear();
        self.epoch = self.epoch.wrapping_add(1).max(1);
        let nbands = self.bands.len();
        let top = (region.top.max(0.0) / REPLAY_BAND).floor() as usize;
        let bottom = ((region.bottom.max(0.0) - f32::EPSILON) / REPLAY_BAND).floor() as usize;
        let first = top.min(nbands - 1);
        let last = bottom.min(nbands - 1).max(first);
        // Band scan, stamp-deduped; a band's list is ascending, the union
        // across bands is not, so the scan fills a scratch that is then
        // sorted - the merge below needs command order.
        let mut raw: Vec<u32> = Vec::new();
        for band in first..=last {
            for &i in &self.bands[band] {
                if self.stamp[i as usize] == self.epoch {
                    continue;
                }
                self.stamp[i as usize] = self.epoch;
                raw.push(i);
            }
        }
        raw.sort_unstable();
        // Merge with the layer list in command order, group-skipping where
        // the old walk did: at a plain group's push, when the group's bounds
        // miss the region, the block is dropped whole.
        let mut content = raw.iter();
        let mut layer = self.layers.iter();
        let mut next_content = content.next().copied();
        let mut next_layer = layer.next().copied();
        loop {
            let take = match (next_content, next_layer) {
                (Some(c), Some(l)) => Some(if c < l { 0 } else { 1 }),
                (Some(_), None) => Some(0),
                (None, Some(_)) => Some(1),
                (None, None) => None,
            };
            let Some(from_layer) = take else { break };
            let (i, is_layer) = if from_layer == 0 {
                (next_content.unwrap(), false)
            } else {
                (next_layer.unwrap(), true)
            };
            if is_layer {
                if let Some(pop) = ends.get(i as usize).and_then(|e| *e) {
                    // A plain group the region cannot reach: skip its whole
                    // block, both streams, exactly as the walk jumped.
                    if self.bounds[i as usize].intersect(region).is_empty() {
                        let pop = pop as u32;
                        while next_content.is_some_and(|c| c <= pop) {
                            next_content = content.next().copied();
                        }
                        while next_layer.is_some_and(|l| l <= pop) {
                            next_layer = layer.next().copied();
                        }
                        continue;
                    }
                }
                out.push(i);
                next_layer = layer.next().copied();
            } else {
                if !self.bounds[i as usize].intersect(region).is_empty() {
                    out.push(i);
                }
                next_content = content.next().copied();
            }
        }
    }
}

/// [`NativeRenderer::glyph_raster_cache_stats`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GlyphRasterStats {
    pub hits: u64,
    pub misses: u64,
}

/// The antialiasing policy for text — the one knob Phase 2's "AA modes"
/// asks a renderer to offer.
///
/// [`Gray`](AaMode::Gray) is the shared policy every shape already gets: four vertical
/// subsamples and exact analytic horizontal coverage, one alpha per pixel.
/// [`Lcd`](AaMode::Lcd) rasterises glyph coverage at three times the horizontal
/// resolution — one alpha per RGB sub-column — and blends each colour
/// channel with its own coverage, which is sharper on the horizontal stems
/// that dominate Latin text and is what a colour display's sub-pixel layout
/// makes possible.
///
/// # Where LCD applies, and where it deliberately does not
///
/// Per-channel blending is only defined over an **opaque** destination: a
/// translucent layer composited with per-channel fringes would show colour
/// halos wherever it lands later. So the renderer routes a glyph to the LCD
/// path only when all of these hold — and silently falls back to [`Gray`](AaMode::Gray)
/// coverage otherwise, as a separate cache entry rather than a conversion:
///
/// - the destination is the root surface, not a layer — layer glyphs are
///   gray;
/// - the frame's background is opaque — a transparent root is gray;
/// - the colour pipeline is [`GammaSpace`](ColorPipeline::GammaSpace) — LCD
///   filtering is a gamma-space idea; a linear-light pipeline gets gray;
/// - the glyph is monochrome — colour glyphs (COLRv0 layers, bitmap emoji)
///   are gray, because per-channel coverage would tint palette-resolved
///   layer colours.
///
/// Every other shape keeps [`Gray`](AaMode::Gray) regardless: LCD is a *text* mode, not a
/// scene mode, because a panel's edge is not a place where sub-pixel stripes
/// buy sharpness.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AaMode {
    /// Grayscale coverage — one alpha per pixel, the default and the policy
    /// every non-text shape always uses.
    #[default]
    Gray,
    /// RGB LCD subpixel coverage for text — three alphas per pixel, opaque
    /// root surfaces only, with automatic grayscale fallback everywhere else.
    Lcd,
}

/// Counted work for one translation — the same shape `vello_cpu`'s
/// `SceneReport` reports (spec §10.4, §2.4: "a visual feature that quietly
/// did not happen looks like a design decision"), so one [`Scene`] rendered
/// through both can have its counts diffed directly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SceneReport {
    pub translated_commands: usize,
    pub skipped_commands: usize,
    /// Pixel-carrying copies applied before any region replayed — the work a
    /// scrolled frame did instead of rasterizing, one per [`CopyRegion`](crate::CopyRegion).
    /// Counted so a benchmark can tell "the rows moved" from "the rows were
    /// repainted", which a frame time alone never can.
    pub carried_regions: usize,
    pub filtered_layers: usize,
    pub shapes: usize,
    /// `fill` commands whose path carried open subpaths — the 99%-correct
    /// path, counted. A fill closes an open subpath along the straight chord
    /// through its endpoints, so five closed petals and a sixth missing its
    /// `close()` renders as five petals and a silence (see `Path`'s docs);
    /// this is the silence, made a number. Strokes on open subpaths are
    /// legitimate — the counter only ticks on fills.
    pub open_subpath_fills: usize,
    pub images: usize,
    pub glyph_runs: usize,
    pub glyphs: usize,
    /// Glyphs drawn from a colour table — COLRv0 layers or a CBDT/sbix
    /// bitmap — rather than the monochrome path. The number that says a
    /// font's emoji actually reached the screen instead of advancing blank.
    pub colour_glyphs: usize,
    pub clips: usize,
    pub shadows: usize,
    pub layers: usize,
    /// Always zero on this renderer — see the module docs.
    pub unsupported_blends: usize,
}

/// Multiply a paint's alpha — the other half of U-18's ink-preserving
/// clamp. A solid colour fades its own alpha; a gradient fades every stop,
/// which is what an enclosing opacity already does to one.
fn paint_faded(paint: &crate::Paint, alpha: f32) -> crate::Paint {
    let k = alpha.clamp(0.0, 1.0);
    let fade = |c: Color| Color::rgba(c.r, c.g, c.b, (c.a as f32 * k).round() as u8);
    crate::Paint {
        color: fade(paint.color),
        gradient: paint.gradient.map(|g| g.faded(k)),
    }
}

/// Where one frame's CPU raster time went, by kind of command — the CPU
/// path's counterpart to the GPU's timestamp-query breakdown
/// (`vieww_hal::vulkan::GpuPassTimes`).
///
/// `cpu 34 ms` on the LG Stylo 5 said the CPU rasterizer was the frame, and
/// nothing about which part of it: text, shadows, the composite of a layer
/// and the blur its filter runs are different fixes. Measured per command
/// with a monotonic clock, only when asked ([`NativeRenderer::profile_kinds`]):
/// off, nothing here reads a clock, which also keeps the renderer usable on
/// `wasm32-unknown-unknown`, where `Instant::now` panics.
///
/// A command applied once per damage region is timed once per region, so
/// the kinds add up to the walk's whole time (less the per-command clock
/// reads), not to one pass over the scene.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RasterKindTimes {
    /// `FillRect` — backgrounds, boxes, the cursor.
    pub rects: Duration,
    /// `FillPath` and `StrokePath` — rounded and arbitrary shapes, borders.
    pub paths: Duration,
    /// `DrawGlyphs` — text, monochrome and colour.
    pub text: Duration,
    /// `DrawImage` — sampling, including mip selection.
    pub images: Duration,
    /// `DrawShadow` — the blurred box under a card.
    pub shadows: Duration,
    /// `PushLayer` — allocating the layer, and a backdrop layer's sampling
    /// and filtering of what is behind it.
    pub layers: Duration,
    /// `PopLayer` — the layer's filter (a blur, a colour matrix) and its
    /// composite back onto what is below.
    pub composite: Duration,
}

impl RasterKindTimes {
    /// Every kind together.
    #[must_use]
    pub fn total(&self) -> Duration {
        self.rects
            + self.paths
            + self.text
            + self.images
            + self.shadows
            + self.layers
            + self.composite
    }

    fn slot(&mut self, command: &Command) -> &mut Duration {
        match command {
            Command::FillRect { .. } => &mut self.rects,
            Command::FillPath { .. } | Command::StrokePath { .. } => &mut self.paths,
            Command::DrawGlyphs { .. } => &mut self.text,
            Command::DrawImage { .. } => &mut self.images,
            Command::DrawShadow { .. } => &mut self.shadows,
            Command::PushLayer { .. } => &mut self.layers,
            Command::PopLayer => &mut self.composite,
        }
    }
}

pub struct NativeRenderer {
    glyphs: GlyphCache,
    /// Clip masks already rasterised this frame — see `native/clip.rs`'s
    /// `ClipCache`, which is where the measurement that made this necessary
    /// is written down.
    clips: ClipCache,
    /// Blurred shadow patches, kept between frames — see `native/shadow.rs`'s
    /// `ShadowCache`.
    shadows: ShadowCache,
    /// General path fills' coverage masks, keyed on the exact geometry bits —
    /// see `native/fill_cache.rs`. The clip, shadow, glyph and blur caches
    /// each own one repeat-shaped cost; this owns the last uncached one,
    /// `paint_shape`'s per-repaint scanline walk over static vector shapes.
    fills: FillCache,
    /// Colour-glyph tables and decoded bitmap strikes — see
    /// `native/color_glyphs.rs`.
    color_glyphs: ColorGlyphCache,
    /// Mip pyramids for minified images — see `native/image.rs`.
    image_mips: MipCache,
    /// The root frame buffer, kept between frames.
    ///
    /// A window renders the same size over and over, so the buffer it renders
    /// into is reallocated and refilled for nothing on every frame but the
    /// first — 14.8 MB of it at 1366x679. See `Target::reset`, and the
    /// `floor_probe` example for the measurement.
    root: Target,
    /// The RGBA8 output, likewise kept — see `Target::write_rgba8`.
    output: Vec<u8>,
    /// Reused `PushLayer`/`PopLayer` offscreen buffers — see `native/pool.rs`'s
    /// module docs for why this is safe and what it does and does not save.
    targets: TargetPool,
    /// Finished blur bands, keyed by the input band's bits — see
    /// `native/effects.rs`'s cache section for why the key is exact and
    /// `native/residency.rs` for the budget that bounds it. A frosted
    /// panel over a static background re-blurs byte-identical rows every
    /// frame; this is where that repetition stops.
    blur_cache: effects::BlurCache,
    /// Rasterised glyph coverage, kept between frames — see
    /// `native/glyph_raster.rs`, which is where the reason a text-heavy window
    /// needs this at all is written down.
    glyph_rasters: GlyphRasterCache,
    /// Gamma-space (default, byte-identical to this renderer's historical
    /// behavior) or linear-light compositing — see `native/linear.rs`'s
    /// module docs.
    pipeline: ColorPipeline,
    /// The text antialiasing policy — see [`AaMode`].
    aa: AaMode,
    /// Whether *this frame* may route root-surface glyphs through the LCD
    /// path: the [`AaMode::Lcd`] choice, an opaque background, and the
    /// gamma-space pipeline, all at once. Recomputed at the top of every
    /// render entry point; `apply` reads it, so a glyph run inside a layer
    /// can fall back to gray by one further `stack.is_empty()` test.
    lcd_frame: bool,
    /// U-06's opt-in ceiling on `filtered_layers` per frame — `None` is no
    /// guard. See [`Self::guard_filtered_layers_below`].
    filtered_layer_guard: Option<usize>,
    /// The hairline floor, in device pixels — todo-upgrades U-18.
    ///
    /// `None` (the default) is the historical behaviour: a stroke whose
    /// device width falls below a pixel is drawn at whatever coverage its
    /// width earns, and at 0.03 px that is nothing anyone can see. Set it,
    /// and such a stroke is drawn at the floor width with its alpha scaled
    /// down by the same factor — the ink-preserving clamp every other 2D
    /// drawing API applies, made a caller's decision rather than the
    /// renderer's.
    hairline_floor: Option<f32>,
    /// Whether to time each command by kind — see [`RasterKindTimes`].
    kind_profile: bool,
    /// The last frame's times, when `kind_profile` is on.
    kind_times: RasterKindTimes,
}

impl fmt::Debug for NativeRenderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeRenderer")
            .field("cached_fonts", &self.glyphs.cached_fonts())
            .finish_non_exhaustive()
    }
}

impl Default for NativeRenderer {
    fn default() -> Self {
        Self::new()
    }
}

struct LayerFrame {
    target: Target,
    /// This frame's `(0, 0)` in device space.
    origin: (i32, i32),
    alpha: f32,
    blend: vieww_foundation::BlendMode,
    filter: vieww_foundation::ImageFilter,
    /// The clip in force when the layer was pushed.
    ///
    /// The rect half was already intersected into the layer's bounds at push
    /// (a smaller offscreen buffer for a rect-clipped layer); the *shape* half
    /// is applied at pop, as a coverage multiply over the resolved buffer —
    /// see the `PopLayer` handler for why it happens there rather than at
    /// push.
    clip: Clip,
}

/// Carry a rectangle of straight-alpha RGBA8 bytes to a new place.
///
/// The same row-disciplined move [`Target::move_region`] applies to the
/// premultiplied working target, for the RGBA8 output a presenter reads — both
/// pictures have to agree, or the next region that converts only its own rows
/// leaves the seam between carried and repainted pixels showing last frame's
/// arrangement. Within a row, `copy_within` is a memmove and the column order
/// needs no discipline.
fn move_rgba8_region(
    out: &mut [u8],
    width: u32,
    src: (i32, i32, i32, i32),
    dst: (i32, i32, i32, i32),
) {
    let height = (out.len() / (width as usize * 4)) as i32;
    let (sx0, sy0, sx1, sy1) = src;
    let (dx0, dy0, dx1, dy1) = dst;
    let rows_total = (sy1 - sy0).min(dy1 - dy0);
    let cols_total = (sx1 - sx0).min(dx1 - dx0);
    // Row and column indices, relative to the rectangles' own origins, where
    // both sides are inside — clipping one side without the other would slide
    // the carried content, so the intersection is taken jointly.
    let r0 = (0 - sy0).max(0 - dy0).max(0);
    let r1 = (height - sy0).min(height - dy0).min(rows_total);
    let c0 = (0 - sx0).max(0 - dx0).max(0);
    let c1 = (width as i32 - sx0).min(width as i32 - dx0).min(cols_total);
    if r1 <= r0 || c1 <= c0 {
        return;
    }

    let stride = width as usize * 4;
    let descending = dy0 > sy0;
    for row in r0..r1 {
        let r = if descending { r1 - 1 - (row - r0) } else { row };
        let src_start = (sy0 + r) as usize * stride + (sx0 + c0) as usize * 4;
        let src_end = src_start + (c1 - c0) as usize * 4;
        let dst_start = (dy0 + r) as usize * stride + (dx0 + c0) as usize * 4;
        out.copy_within(src_start..src_end, dst_start);
    }
}

impl NativeRenderer {
    #[must_use]
    pub fn new() -> Self {
        Self {
            glyphs: GlyphCache::new(),
            clips: ClipCache::new(),
            shadows: ShadowCache::new(),
            fills: FillCache::from_env(),
            color_glyphs: ColorGlyphCache::default(),
            image_mips: MipCache::default(),
            root: Target::new(0, 0),
            output: Vec::new(),
            targets: TargetPool::from_env(),
            blur_cache: effects::default_blur_cache(),
            glyph_rasters: GlyphRasterCache::default(),
            pipeline: ColorPipeline::GammaSpace,
            aa: AaMode::Gray,
            lcd_frame: false,
            filtered_layer_guard: None,
            hairline_floor: None,
            kind_profile: false,
            kind_times: RasterKindTimes::default(),
        }
    }

    /// Like [`Self::new`], but with each font's glyph-outline residency
    /// cache budgeted at `budget_bytes` instead of the built-in default —
    /// see `native/glyph.rs`'s `GlyphCache::with_glyph_outline_budget_bytes`.
    /// A smaller budget evicts more eagerly, trading rasterization time for
    /// memory; this is what lets a memory-constrained target — or a test
    /// that wants eviction to happen deterministically rather than waiting
    /// on however many distinct glyphs real content happens to touch — ask
    /// for a different trade than the default.
    #[must_use]
    pub fn with_glyph_outline_budget_bytes(budget_bytes: usize) -> Self {
        Self {
            glyphs: GlyphCache::with_glyph_outline_budget_bytes(budget_bytes),
            clips: ClipCache::new(),
            shadows: ShadowCache::new(),
            fills: FillCache::from_env(),
            color_glyphs: ColorGlyphCache::default(),
            image_mips: MipCache::default(),
            root: Target::new(0, 0),
            output: Vec::new(),
            targets: TargetPool::from_env(),
            blur_cache: effects::default_blur_cache(),
            glyph_rasters: GlyphRasterCache::default(),
            pipeline: ColorPipeline::GammaSpace,
            aa: AaMode::Gray,
            lcd_frame: false,
            filtered_layer_guard: None,
            hairline_floor: None,
            kind_profile: false,
            kind_times: RasterKindTimes::default(),
        }
    }

    /// Like [`Self::new`], but compositing in the color space `pipeline`
    /// selects — see `native/linear.rs`'s module docs. Defaults to
    /// [`ColorPipeline::GammaSpace`] (this renderer's historical behavior)
    /// everywhere else; this is the one entry point that can ask for
    /// [`ColorPipeline::LinearLight`] instead.
    #[must_use]
    pub fn with_color_pipeline(pipeline: ColorPipeline) -> Self {
        Self {
            glyphs: GlyphCache::new(),
            clips: ClipCache::new(),
            shadows: ShadowCache::new(),
            fills: FillCache::from_env(),
            color_glyphs: ColorGlyphCache::default(),
            image_mips: MipCache::default(),
            root: Target::new(0, 0),
            output: Vec::new(),
            targets: TargetPool::from_env(),
            blur_cache: effects::default_blur_cache(),
            glyph_rasters: GlyphRasterCache::default(),
            pipeline,
            aa: AaMode::Gray,
            lcd_frame: false,
            filtered_layer_guard: None,
            hairline_floor: None,
            kind_profile: false,
            kind_times: RasterKindTimes::default(),
        }
    }

    /// Like [`Self::new`], but rasterising and compositing text under `mode`'s
    /// antialiasing policy — see [`AaMode`] for where [`AaMode::Lcd`] applies
    /// and where it falls back to grayscale. This is the one entry point that
    /// can ask for LCD; everything else defaults to [`AaMode::Gray`], which is
    /// byte-identical to this renderer's historical output.
    #[must_use]
    pub fn with_aa_mode(mode: AaMode) -> Self {
        Self {
            glyphs: GlyphCache::new(),
            clips: ClipCache::new(),
            shadows: ShadowCache::new(),
            fills: FillCache::from_env(),
            color_glyphs: ColorGlyphCache::default(),
            image_mips: MipCache::default(),
            root: Target::new(0, 0),
            output: Vec::new(),
            targets: TargetPool::from_env(),
            blur_cache: effects::default_blur_cache(),
            glyph_rasters: GlyphRasterCache::default(),
            pipeline: ColorPipeline::GammaSpace,
            aa: mode,
            lcd_frame: false,
            filtered_layer_guard: None,
            hairline_floor: None,
            kind_profile: false,
            kind_times: RasterKindTimes::default(),
        }
    }

    /// Which color space this renderer composites in.
    #[must_use]
    pub fn color_pipeline(&self) -> ColorPipeline {
        self.pipeline
    }

    /// The text antialiasing policy this renderer was built with.
    #[must_use]
    pub fn aa_mode(&self) -> AaMode {
        self.aa
    }

    /// Opt in to a `debug_assert` that fails when a frame pushes more than
    /// `limit` filtered (blurred) layers — todo-upgrades U-06's "one PR away".
    ///
    /// A blurred layer costs one offscreen buffer and one kernel pass *per
    /// layer*: wrapping each of eleven light shafts in its own blur is 9× the
    /// cost of blurring the group once, and nothing in the API warns you,
    /// because the expensive version and the cheap version look identical at
    /// the call site. [`SceneReport::filtered_layers`] has always carried the
    /// number; this guard is the number asserting itself, so the 9× is a
    /// panic in development rather than a frame-rate regression in the field.
    ///
    /// Off by default — a guard nobody asked for would fire on legitimate
    /// frames. Turn it on where you want the discipline: the film lab's
    /// render harness sets it, and the receipts print the count alongside.
    /// It compiles to nothing in release (it is a `debug_assert`), so a
    /// shipped build pays only the `Option` check.
    pub fn guard_filtered_layers_below(&mut self, limit: usize) -> &mut Self {
        self.filtered_layer_guard = Some(limit);
        self
    }

    /// Opt in to a minimum visible stroke width, in device pixels —
    /// todo-upgrades U-18, closed as a *policy* rather than a default.
    ///
    /// # What the entry actually asked for
    ///
    /// Fifty thousand strokes at 0.01 px render as very nearly nothing. That
    /// is arithmetically correct — one percent coverage — and it is not what
    /// any drawing API does, because a diagram whose lines disappear when the
    /// user zooms out is a broken diagram rather than an accurate one.
    ///
    /// The analysis that kept this out of the renderer for two rounds still
    /// holds and is worth restating: an ink-preserving clamp is *arithmetically*
    /// the same picture. A 0.25 px stroke at full alpha and a 1 px stroke at
    /// quarter alpha differ by less than a quantisation step. The probe
    /// plate's own ladder measured where that stops being true: `2.00px→218,
    /// 1.00→122, 0.50→74, then 0.25/0.12/0.06/0.03 all land identically at
    /// 26/255`. Below half a pixel the rasterizer's coverage is
    /// **sub-proportional** — four different widths produce one number —
    /// so the clamp is not a no-op down there: it is the difference between a
    /// ladder with four indistinguishable rungs and one that keeps counting.
    ///
    /// So: off by default (the honest arithmetic), available in one call
    /// (the legible picture), and the choice belongs to whoever knows whether
    /// this frame is a chart or a photograph.
    ///
    /// ```no_run
    /// # use vieww_paint::native::NativeRenderer;
    /// let mut renderer = NativeRenderer::new();
    /// renderer.hairline_floor(1.0); // nothing thinner than a pixel
    /// ```
    pub fn hairline_floor(&mut self, px: f32) -> &mut Self {
        self.hairline_floor = if px > 0.0 { Some(px) } else { None };
        self
    }

    /// Whether `base` as a frame background admits the LCD path this frame —
    /// the mode choice, an opaque background, and the gamma-space pipeline.
    /// Written into [`Self::lcd_frame`] at the top of every render entry
    /// point, read per glyph run in `apply`.
    fn lcd_frame_valid(&self, base: Color) -> bool {
        matches!(self.aa, AaMode::Lcd)
            && matches!(self.pipeline, ColorPipeline::GammaSpace)
            && base.a == 255
    }

    #[must_use]
    pub fn cached_fonts(&self) -> usize {
        self.glyphs.cached_fonts()
    }

    /// How many `PushLayer` offscreen buffers this renderer has reused
    /// versus freshly allocated, over its whole lifetime — see
    /// `native/pool.rs`'s module docs.
    #[must_use]
    pub fn pool_stats(&self) -> PoolStats {
        self.targets.stats()
    }

    /// Hits, misses and evictions on the blurred-layer-band cache over this
    /// renderer's whole lifetime — see `native/effects.rs`'s cache section
    /// for what is cached and what it costs. A frosted panel over a static
    /// background shows this as near-total hits; a scene whose blurred
    /// layers change every frame shows misses, and the cache is then pure
    /// hashing overhead bounded by its budget (`VIEWW_BLUR_CACHE_MB`).
    #[must_use]
    pub fn blur_cache_stats(&self) -> super::ResidencyStats {
        self.blur_cache.stats()
    }

    /// Hits, misses and evictions on the general path-fill cache — see
    /// [`NativeRenderer::blur_cache_stats`] and `native/fill_cache.rs`.
    #[must_use]
    pub fn fill_cache_stats(&self) -> super::ResidencyStats {
        self.fills.stats()
    }

    /// Hits, misses and evictions across every font's glyph-outline
    /// residency cache, over this renderer's whole lifetime — see
    /// `native/residency.rs`'s and `native/glyph.rs`'s module docs.
    #[must_use]
    pub fn glyph_outline_cache_stats(&self) -> super::ResidencyStats {
        self.glyphs.cached_glyph_outline_stats()
    }

    /// Hits and misses on the blurred-shadow-patch cache over this renderer's
    /// whole lifetime — see `native/shadow.rs`'s `ShadowCache`.
    ///
    /// Re-blurring a shadow that has not moved is the single most expensive
    /// thing a repaint can do for no change, so this is the number that says
    /// whether a scene is doing it.
    #[must_use]
    pub fn shadow_cache_stats(&self) -> (usize, usize) {
        self.shadows.stats()
    }

    /// Hits and misses on the rasterised-glyph cache over this renderer's
    /// whole lifetime — see `native/glyph_raster.rs`.
    ///
    /// This is the number that says whether a window is re-rasterising its
    /// text: a second frame of unchanged text is all hits, and a regression
    /// that reintroduces per-frame glyph rasterisation shows up here as misses
    /// long before it shows up as a dropped frame.
    #[must_use]
    pub fn glyph_raster_cache_stats(&self) -> GlyphRasterStats {
        let (hits, misses) = self.glyph_rasters.stats();
        GlyphRasterStats { hits, misses }
    }

    /// How many bitmap colour glyphs (CBDT/sbix strikes, e.g. emoji) this
    /// renderer has decoded — see `native/color_glyphs.rs`. The second frame
    /// of the same emoji adds nothing to it; a regression that re-decodes
    /// strikes per frame doubles it.
    #[must_use]
    pub fn decoded_color_glyphs(&self) -> usize {
        self.color_glyphs.decoded_bitmaps()
    }

    /// How many mip pyramids this renderer has generated — see
    /// `native/image.rs`. Like the glyph numbers, this is the "minification
    /// does not re-filter the pyramid every frame" number.
    #[must_use]
    pub fn generated_mip_chains(&self) -> usize {
        self.image_mips.generated_chains()
    }

    /// Rasterize `scene` over `base` into straight-alpha RGBA8 pixels.
    pub fn render_to_pixels(
        &mut self,
        scene: &Scene,
        width: u32,
        height: u32,
        base: Color,
    ) -> Result<(Pixels, SceneReport), RendererError> {
        let report = self.render_in_place(scene, width, height, base)?;
        Ok((
            Pixels::from_rgba8(self.output.clone(), width, height),
            report,
        ))
    }

    /// [`render_to_pixels`](Self::render_to_pixels) without handing out a new
    /// buffer: the frame is left in [`last_frame`](Self::last_frame).
    ///
    /// # Why this exists
    ///
    /// `render_to_pixels` returns an owned [`Pixels`], which is a copy of the
    /// renderer's retained output — one full-frame allocation and memcpy per
    /// call, 5.6 MB at 1440x900, whether or not a single pixel changed. The
    /// Vieww standard's steady-state clause is *zero* allocations, and the
    /// `vieww-standard` runner counts them with a real allocator; a presenter
    /// that only needs to read the bytes should take them from here.
    ///
    /// # Errors
    ///
    /// As [`render_to_pixels`](Self::render_to_pixels).
    pub fn render_in_place(
        &mut self,
        scene: &Scene,
        width: u32,
        height: u32,
        base: Color,
    ) -> Result<SceneReport, RendererError> {
        self.kind_times = RasterKindTimes::default();
        let surface = Rect::new(0.0, 0.0, width as f32, height as f32);
        // Whether this frame's root admits LCD text — the mode choice, an
        // opaque background and the gamma-space pipeline together. Read per
        // glyph run in `apply`; see `AaMode` for why each condition is there.
        self.lcd_frame = self.lcd_frame_valid(base);
        // Taken out of `self` so the command walk can borrow the renderer's
        // caches mutably at the same time, and put back at the end — the
        // buffer survives the frame either way, including the error paths
        // below, because it is restored before any of them return.
        let mut root = std::mem::replace(&mut self.root, Target::new(0, 0));
        // The reset lays the window's base colour under everything — unless
        // the scene's own first command already paints an opaque colour over
        // every pixel of the surface, which is what a screen with a solid
        // background always does. At a phone's 1080x2340 that is 40 MB of
        // f32 pixels filled only to be filled over again a command later.
        // The bounding box is the conservative test: a fill whose box covers
        // the surface paints every pixel of it at full coverage, so what the
        // buffer held underneath cannot reach the result.
        let rect_covers = |r: Rect| {
            r.left <= 0.0 && r.top <= 0.0 && r.right >= surface.right && r.bottom >= surface.bottom
        };
        let clip_covers = |clip: &Clip| {
            clip.is_none() || (clip.bounds().is_some_and(rect_covers) && clip.shapes().is_empty())
        };
        let covered = scene.commands().first().is_some_and(|command| {
            matches!(command, Command::FillRect { rect, paint, transform, clip }
                if paint.gradient.is_none()
                    && paint.color.a == 255
                    // Axis-aligned, so the rect's bounding box is the rect:
                    // a rotated fill's box could cover the surface while the
                    // fill itself does not.
                    && transform.b.abs() < f32::EPSILON
                    && transform.c.abs() < f32::EPSILON
                    && clip_covers(clip)
                    && rect_covers(transform.apply_rect(*rect))
            )
        });
        if covered {
            root.resize(width, height);
        } else {
            root.reset(width, height, Premul::from_straight(base));
        }
        let mut report = SceneReport::default();

        let mut stack: Vec<LayerFrame> = Vec::new();
        let mut failure = None;
        for command in scene.commands() {
            if let Err(error) =
                self.apply_timed(command, &mut root, &mut stack, surface, &mut report)
            {
                failure = Some(error);
                break;
            }
        }
        let unclosed = stack.len();
        for frame in stack {
            self.targets.release(frame.target);
        }

        if failure.is_none() && unclosed == 0 {
            let wanted = (width as usize) * (height as usize) * 4;
            if self.output.len() != wanted {
                self.output.resize(wanted, 0);
            }
            root.write_rgba8(&mut self.output);
        }
        self.root = root;

        if let Some(error) = failure {
            return Err(error);
        }
        if unclosed > 0 {
            return Err(RendererError::Render(format!(
                "{unclosed} unclosed PushLayer command(s)"
            )));
        }

        // U-06: the number asserting itself. An opt-in debug guard, so the
        // eleven-blurred-layers frame is a named panic in development rather
        // than a silent 9× — the group form is the fix the message points
        // at. Here, at the tail of the core walk, every entry point that
        // rasterizes a scene pays the same check.
        if let Some(limit) = self.filtered_layer_guard {
            debug_assert!(
                report.filtered_layers <= limit,
                "this frame pushed {} filtered layers, above the guarded {} — \
                 a blurred layer is priced per layer (U-06): group the surfaces \
                 under one blur instead of one each",
                report.filtered_layers,
                limit
            );
        }
        Ok(report)
    }

    /// The straight-alpha RGBA8 bytes of the last frame this renderer
    /// completed, `width * height * 4` of the size it was rendered at.
    #[must_use]
    pub fn last_frame(&self) -> &[u8] {
        &self.output
    }

    /// Repaint only what `damage` says changed, **onto the pixels this
    /// renderer already has**, and hand back the whole surface.
    ///
    /// # The difference from `render_damaged`
    ///
    /// [`render_damaged`](Self::render_damaged) culls the *scene* to the
    /// damage and then renders that culled scene into a fresh full-size
    /// buffer, converting every pixel on the way out. It saves command work
    /// and nothing else, which is why a frame in which literally nothing
    /// changed still cost 11.4 ms on a 1440x900 Studio shell — the floor is
    /// the buffer, not the drawing.
    ///
    /// This keeps the buffer. Each damaged region is cleared to `base`,
    /// repainted with the scene restricted to that region, and converted to
    /// RGBA8 — and every pixel outside every region is last frame's, still
    /// correct precisely because nothing damaged it. A clean frame therefore
    /// costs approximately nothing, and a sidebar click costs the sidebar.
    ///
    /// # Correctness, and how it is checked
    ///
    /// The invariant is that this must produce the **same bytes** as
    /// [`render_to_pixels`](Self::render_to_pixels) on the same scene,
    /// whenever the damage honestly describes what changed. Two things make
    /// that true and both are easy to get wrong:
    ///
    /// - The region is cleared before it is repainted. Damage says what to
    ///   redraw, not what to skip clearing; a shape that moved leaves its old
    ///   pixels behind otherwise.
    /// - The region is passed down as the *surface*, so every clip, layer and
    ///   shadow is confined to it exactly as it would be confined to the
    ///   window. Restricting by culling commands alone would let a blur or a
    ///   shadow reach outside its region and paint over a neighbour's pixels
    ///   that nothing had cleared.
    ///
    /// `vieww-test-harness`'s `assert_partial_repaint_is_complete` is the
    /// oracle for the other direction — that the damage was large enough in
    /// the first place.
    ///
    /// # Errors
    ///
    /// As [`render_to_pixels`](Self::render_to_pixels).
    pub fn render_retained(
        &mut self,
        scene: &Scene,
        damage: &Damage,
        width: u32,
        height: u32,
        base: Color,
    ) -> Result<(Pixels, SceneReport), RendererError> {
        let report = self.render_retained_in_place(scene, damage, width, height, base)?;
        Ok((
            Pixels::from_rgba8(self.output.clone(), width, height),
            report,
        ))
    }

    /// [`render_retained`](Self::render_retained), leaving the frame in
    /// [`last_frame`](Self::last_frame) instead of copying it out — a clean
    /// frame through this path allocates nothing. See
    /// [`render_in_place`](Self::render_in_place).
    ///
    /// # Errors
    ///
    /// As [`render_to_pixels`](Self::render_to_pixels).
    pub fn render_retained_in_place(
        &mut self,
        scene: &Scene,
        damage: &Damage,
        width: u32,
        height: u32,
        base: Color,
    ) -> Result<SceneReport, RendererError> {
        let wanted = (width as usize) * (height as usize) * 4;
        // Same per-frame LCD admission as `render_to_pixels` — the retained
        // path repaints regions of an existing buffer, and that buffer's
        // background is this same `base` (a resize or first frame takes the
        // delegation below, which recomputes it anyway).
        self.lcd_frame = self.lcd_frame_valid(base);
        // A resize, a first frame, or damage that covers everything: there is
        // no retained content worth keeping, so this is a full render.
        if damage.is_everything()
            || self.root.width != width
            || self.root.height != height
            || self.output.len() != wanted
        {
            return self.render_in_place(scene, width, height, base);
        }

        let full = Rect::new(0.0, 0.0, width as f32, height as f32);
        let regions = coalesce_for_replay(damage.repaint_regions());
        let mut report = SceneReport::default();
        self.kind_times = RasterKindTimes::default();

        // **The f32 half of a copy is dead weight unless something samples the
        // backdrop.** A replayed region is reset and rebuilt from its commands,
        // so the working target's carried pixels are read by nothing else a
        // frame does — except a backdrop filter, which snapshots the parent
        // target outside any region. When there is none, the copy moves only
        // the RGBA8 half: on a 2.75x phone that is a quarter of the bytes
        // (4 B/px against 16) of what used to be the scroll's biggest cost.
        let backdrops = scene
            .commands()
            .iter()
            .any(|c| matches!(c, Command::PushLayer { filter, .. } if filter.backdrop));

        let mut root = std::mem::replace(&mut self.root, Target::new(0, 0));
        let mut output = std::mem::take(&mut self.output);

        // **Copies first, always before any region replays.** The pixels a
        // frame moved travel into both the premultiplied working target and
        // the RGBA8 output while both still hold last frame's picture, so a
        // region's clear-and-redraw lands *on top of* what was carried — and a
        // copy's source is read before anything repaints it. Reversing that
        // order strands both: a region would erase ink a copy had not yet
        // delivered, and a copy would read pixels a region had already drawn.
        for copy in damage.copies() {
            // **The LCD-phase guard.** Subpixel-antialiased text resolves its
            // RGB fringes against the pixel grid modulo three columns, so a
            // horizontal move not a multiple of three carries every glyph's
            // fringes onto the wrong subpixel phase — colour rain along the
            // leading edge of text in a scrolled list. The honest answer is to
            // not carry at all: repaint in full, once, at the frame's real
            // geometry. Vertical moves carry fringes exactly (the phase
            // depends on `x` alone), and `dx == 0` is a multiple of three.
            if self.lcd_frame && copy.delta().dx.rem_euclid(3.0) != 0.0 {
                self.root = root;
                self.output = output;
                return self.render_in_place(scene, width, height, base);
            }
            let px = |rect: Rect| {
                (
                    rect.left.floor() as i32,
                    rect.top.floor() as i32,
                    rect.right.ceil() as i32,
                    rect.bottom.ceil() as i32,
                )
            };
            let src = px(copy.src);
            let dst = px(copy.dst);
            if backdrops {
                root.move_region(src, dst);
            }
            move_rgba8_region(&mut output, width, src, dst);
            report.carried_regions += 1;
        }

        if regions.is_empty() {
            // Nothing repaints. The buffer already holds the right picture and
            // the output already holds the right bytes — this is the case a
            // full-frame renderer spends its whole floor on. A frame that only
            // copied has finished here: the moves above were the entire frame.
            self.root = root;
            self.output = output;
            report.skipped_commands = scene.len();
            return Ok(report);
        }

        let clear = Premul::from_straight(base);
        let mut failure = None;
        let layer_ends = skippable_layers(scene.commands());
        // **The replay index, built once per frame, walked per region.**
        // Every region used to pay the whole command list - with a
        // `Command::bounds()` at every step, and `bounds()` is measured, not
        // remembered (a path walks its points, a glyph run its glyphs).
        // See `ReplayIndex`: the applied list it produces is the walk's, in
        // order, so the replay result is unchanged - same commands, same
        // order, same pixels.
        let commands = scene.commands();
        let mut replay = ReplayIndex::build(commands, height);
        let mut applied: Vec<u32> = Vec::new();

        for region in regions {
            let region = region.intersect(full);
            if region.is_empty() {
                continue;
            }
            let bounds = (
                region.left.floor() as i32,
                region.top.floor() as i32,
                region.right.ceil() as i32,
                region.bottom.ceil() as i32,
            );
            let region_rect = Rect::new(
                bounds.0 as f32,
                bounds.1 as f32,
                bounds.2 as f32,
                bounds.3 as f32,
            );

            root.reset_region(bounds, clear);
            // **The surface stays the window; the mask is what narrows.**
            // Every effect — a shadow's blurred patch, a filtered layer's
            // kernel — is sized against the real surface so it computes the
            // same values it would in a full frame, and only the pixels
            // inside the region are allowed to land. Narrowing the surface
            // instead truncates the input to those effects and produces a
            // repaint that is wrong in a thin band along every region edge.
            // See `Target::write_mask`.
            root.set_write_mask(Some(bounds));

            // Commands that cannot reach this region at all are skipped —
            // this is the work a damaged frame actually saves, and the
            // index above is what makes it scale with the region rather
            // than with the scene.
            let mut stack: Vec<LayerFrame> = Vec::new();
            replay.applied_for(&layer_ends, region_rect, &mut applied);
            report.skipped_commands += commands.len() - applied.len();
            for index in applied.iter() {
                let command = &commands[*index as usize];
                if let Err(error) =
                    self.apply_timed(command, &mut root, &mut stack, full, &mut report)
                {
                    failure = Some(error);
                    break;
                }
            }
            root.set_write_mask(None);
            let unclosed = stack.len();
            for frame in stack {
                self.targets.release(frame.target);
            }
            if failure.is_none() && unclosed > 0 {
                failure = Some(RendererError::Render(format!(
                    "{unclosed} unclosed PushLayer command(s)"
                )));
            }
            if failure.is_some() {
                break;
            }

            root.write_rgba8_region(&mut output, bounds);
        }

        self.root = root;
        self.output = output;

        if let Some(error) = failure {
            return Err(error);
        }
        Ok(report)
    }

    /// [`Self::render_to_pixels`], PNG-encoded — the "no display needed"
    /// entry point spec §12.1 calls the debugging loop that keeps a
    /// one-person project moving.
    pub fn render_to_png(
        &mut self,
        scene: &Scene,
        width: u32,
        height: u32,
        base: Color,
    ) -> Result<(Vec<u8>, SceneReport), RendererError> {
        let (pixels, report) = self.render_to_pixels(scene, width, height, base)?;
        let png = pixels
            .encode_png()
            .map_err(|e| RendererError::Render(e.to_string()))?;
        Ok((png, report))
    }

    /// Rasterize only what `damage` says changed, background repainted in
    /// full: a damage region says what to redraw, not what to skip clearing
    /// first, so a shrunk or moved shape's old pixels are gone from the
    /// output — a partial-background repaint would leave them.
    pub fn render_damaged(
        &mut self,
        scene: &Scene,
        damage: &Damage,
        width: u32,
        height: u32,
        base: Color,
    ) -> Result<(Pixels, SceneReport), RendererError> {
        if damage.is_clean() {
            let (pixels, _) = self.render_to_pixels(&Scene::new(), width, height, base)?;
            return Ok((
                pixels,
                SceneReport {
                    skipped_commands: scene.len(),
                    ..SceneReport::default()
                },
            ));
        }
        if damage.is_everything() {
            return self.render_to_pixels(scene, width, height, base);
        }
        let (culled, _) = scene.damage_cull(damage);
        // A single render, not two: this used to call `render_to_pixels` on
        // `culled` twice and discard the first result, which cost every
        // damaged frame a second full rasterization pass for nothing.
        let (pixels, mut report) = self.render_to_pixels(&culled, width, height, base)?;
        report.skipped_commands += scene.len() - culled.len();
        Ok((pixels, report))
    }

    /// Time each command by kind, when asked: see [`RasterKindTimes`].
    ///
    /// Off by default. On, it costs two clock reads per command — about
    /// 50 ns on a phone's vDSO, so a few hundred microseconds on a scene of
    /// a few thousand commands.
    pub fn profile_kinds(&mut self, on: bool) -> &mut Self {
        self.kind_profile = on;
        self.kind_times = RasterKindTimes::default();
        self
    }

    /// The last frame's raster time by kind of command; `None` unless
    /// [`profile_kinds`](Self::profile_kinds) is on.
    #[must_use]
    pub fn last_kind_times(&self) -> Option<RasterKindTimes> {
        self.kind_profile.then_some(self.kind_times)
    }

    fn apply_timed(
        &mut self,
        command: &Command,
        root: &mut Target,
        stack: &mut Vec<LayerFrame>,
        surface: Rect,
        report: &mut SceneReport,
    ) -> Result<(), RendererError> {
        if !self.kind_profile {
            return self.apply(command, root, stack, surface, report);
        }
        let started = std::time::Instant::now();
        let result = self.apply(command, root, stack, surface, report);
        *self.kind_times.slot(command) += started.elapsed();
        result
    }

    fn apply(
        &mut self,
        command: &Command,
        root: &mut Target,
        stack: &mut Vec<LayerFrame>,
        surface: Rect,
        report: &mut SceneReport,
    ) -> Result<(), RendererError> {
        macro_rules! current {
            () => {
                match stack.last_mut() {
                    Some(frame) => (&mut frame.target, frame.origin),
                    None => (&mut *root, (0, 0)),
                }
            };
        }

        match command {
            Command::FillRect {
                rect,
                paint,
                transform,
                clip,
            } => {
                let polygon = rect_polygon(*rect, *transform);
                let (target, origin) = current!();
                self.paint_shape(
                    target,
                    origin,
                    &[polygon],
                    *rect,
                    *transform,
                    paint,
                    clip,
                    surface,
                    None,
                );
                report.shapes += 1;
                // Shaped clips are counted work on shapes exactly as they
                // are on glyphs — the `clips` field says "a clip mask was
                // resolved for this command", and most clipped commands are
                // shapes, so a counter that only ticked on glyph runs
                // understated the real clip cost by an order of magnitude.
                if !clip.shapes().is_empty() {
                    report.clips += 1;
                }
                report.translated_commands += 1;
            }
            Command::FillPath {
                path,
                paint,
                transform,
                clip,
            } => {
                let polylines = flatten_path(path, *transform);
                // **A rounded rectangle recognized from its verbs skips the
                // scanline walk over its middle.** The cards, pills, avatars
                // and panels of a marketwatch-class screen are exactly this
                // shape, and the walk spent most of its time on the rows
                // between the corner zones, crossing the same two vertical
                // edges four times per row to compute the same span — the
                // closed-form mask is that span, built once, byte for byte
                // (see `geometry/fill.rs`).
                let rrect = device_rrect(path, *transform);
                let (target, origin) = current!();
                self.paint_shape(
                    target,
                    origin,
                    &polylines,
                    path.bounds(),
                    *transform,
                    paint,
                    clip,
                    surface,
                    rrect,
                );
                report.shapes += 1;
                // The open-subpath census — counted at the verb that would
                // have to close them. One iteration over the verbs, no
                // allocation; a well-formed path reads a zero and pays only
                // the scan.
                report.open_subpath_fills += path.open_subpaths();
                if !clip.shapes().is_empty() {
                    report.clips += 1;
                }
                report.translated_commands += 1;
            }
            Command::StrokePath {
                path,
                stroke,
                paint,
                transform,
                clip,
            } => {
                // U-18: the hairline floor, applied in DEVICE space,
                // because that is where "below one pixel" means anything.
                // The transform's area scale is √|det|; a degenerate
                // transform leaves the width alone rather than dividing by
                // zero.
                let scale = transform.determinant().abs().sqrt();
                let (width, paint_used) = match self.hairline_floor {
                    Some(floor) if scale > 1e-6 && stroke.width > 0.0 => {
                        let device = stroke.width * scale;
                        if device < floor {
                            // widen to the floor, dim by exactly the factor
                            // widened: the total ink is unchanged, and it is
                            // now spread over something a screen can show.
                            (floor / scale, paint_faded(paint, device / floor))
                        } else {
                            (stroke.width, *paint)
                        }
                    }
                    _ => (stroke.width, *paint),
                };
                let polygons = stroke_to_polygons(path, width, &stroke.style, *transform);
                let bounds = path.bounds().inflate(stroke.reach().max(width * 0.5 + 1.0));
                let (target, origin) = current!();
                self.paint_shape(
                    target,
                    origin,
                    &polygons,
                    bounds,
                    *transform,
                    &paint_used,
                    clip,
                    surface,
                    None,
                );
                report.shapes += 1;
                if !clip.shapes().is_empty() {
                    report.clips += 1;
                }
                report.translated_commands += 1;
            }
            Command::DrawShadow {
                rect,
                radius,
                shadow,
                transform,
                clip,
                covered,
            } => {
                let (target, origin) = current!();
                let local_surface = Rect::new(
                    origin.0 as f32,
                    origin.1 as f32,
                    (origin.0 + target.width as i32) as f32,
                    (origin.1 + target.height as i32) as f32,
                )
                .intersect(surface);
                // The patch comes from the cache: a panel that has not moved
                // has the shadow it had last frame, and re-blurring it is the
                // single most expensive thing a repaint can do for no change.
                //
                // The two caches are borrowed disjointly rather than through
                // `self`, so the patch can be composited **by reference**. A
                // panel's patch is panel-sized plus the blur's reach on every
                // side; copying one out of the cache on every frame would give
                // back a good part of what caching it saved.
                //
                // **A covered shadow blends only its fringe.** The command
                // promises an opaque fill of the same rectangle follows under
                // the same clip and transform (`Canvas::draw_shadow_under`),
                // and an opaque fill at full coverage replaces whatever it
                // lands on — so the pixels this shadow would leave under the
                // card are pixels nobody will ever read. Skipping them is
                // byte-identical, not approximate: the fill writes the same
                // value over the blended shadow it would have written over
                // plain background. An inset shadow never qualifies (its ink
                // is inside the box, over the fill); a rotated or skewed
                // transform never qualifies (the interior is not two
                // axis-aligned bands); and the skip is inset a pixel from
                // every edge so the fill's antialiased rim is never inside it.
                let skip = if *covered && !shadow.is_inset && clip.shapes().is_empty() {
                    covered_bands(*rect, *radius, *transform)
                } else {
                    None
                };
                let Self {
                    shadows,
                    clips,
                    pipeline,
                    ..
                } = self;
                let pipeline = *pipeline;
                if let Some((patch, px0, py0)) =
                    shadows.patch(*rect, *radius, shadow, *transform, local_surface)
                {
                    let need = Rect::new(
                        px0 as f32,
                        py0 as f32,
                        (px0 + patch.width as i32) as f32,
                        (py0 + patch.height as i32) as f32,
                    );
                    let resolved = resolve_clip_cached(clips, clip, *transform, surface, need);
                    // The face only replaces what lies beneath it where its
                    // clip coverage is exactly one: the clip rectangle's
                    // whole-pixel interior. Along a clip edge (a card half
                    // out of the list viewport) the face is partial and the
                    // shadow under it still shows, so the carve stops there.
                    let skip = skip.map(|bands| {
                        let c = clip_bounds(clip, surface);
                        let (cx0, cy0) = (c.left.ceil() as i32, c.top.ceil() as i32);
                        let (cx1, cy1) = (c.right.floor() as i32, c.bottom.floor() as i32);
                        let cut = |(x0, y0, x1, y1): (i32, i32, i32, i32)| {
                            let b = (x0.max(cx0), y0.max(cy0), x1.min(cx1), y1.min(cy1));
                            if b.0 < b.2 && b.1 < b.3 {
                                b
                            } else {
                                (0, 0, 0, 0)
                            }
                        };
                        [cut(bands[0]), cut(bands[1])]
                    });
                    let (target, origin) = match stack.last_mut() {
                        Some(frame) => (&mut frame.target, frame.origin),
                        None => (&mut *root, (0, 0)),
                    };
                    // The patch is the shadow's whole extent (the same bytes
                    // wherever the card is, so the cache keeps it as the card
                    // moves); the surface cuts it here, where it is drawn.
                    // ...and the clip's rectangle cuts it too. A plain
                    // rectangular clip carries no mask, so nothing downstream
                    // would otherwise apply it: a card scrolled out of its
                    // list viewport kept painting its shadow over whatever
                    // sat above the list.
                    let drawn = local_surface.intersect(clip_bounds(clip, surface));
                    let (sx0, sy0, sx1, sy1) = super::shadow::pixel_bounds(drawn);
                    let (sx1, sy1) = (sx1.max(sx0), sy1.max(sy0));
                    let within = (
                        sx0 - origin.0,
                        sy0 - origin.1,
                        sx1 - origin.0,
                        sy1 - origin.1,
                    );
                    // A clip that carries no mask — no clip at all, or a plain
                    // rectangle, which the patch is already confined to —
                    // leaves every pixel at full coverage; only a shape clip
                    // scales the coverage, pixel by pixel.
                    let clip_coverage = |x: i32, y: i32| resolved.coverage_at(px0 + x, py0 + y);
                    // The skip bands are target-absolute; the composite takes
                    // them in that space and carves them out per row.
                    target.composite_tinted_within(
                        &patch.alpha,
                        (patch.width, patch.height),
                        (px0 - origin.0, py0 - origin.1),
                        Premul::from_straight(shadow.color),
                        resolved
                            .has_mask()
                            .then_some(&clip_coverage as &dyn Fn(i32, i32) -> f32),
                        pipeline,
                        within,
                        skip.map(|bands| (bands, origin)),
                    );
                }
                report.shadows += 1;
                report.translated_commands += 1;
            }
            Command::DrawImage {
                rect,
                image,
                transform,
                clip,
            } => {
                let (target, origin) = current!();
                self.paint_image(target, origin, image, *rect, *transform, clip, surface);
                report.images += 1;
                if !clip.shapes().is_empty() {
                    report.clips += 1;
                }
                report.translated_commands += 1;
            }
            Command::DrawGlyphs {
                run,
                transform,
                clip,
            } => {
                let bounds = clip_bounds(clip, surface);
                let color = Premul::from_straight(run.color);
                for glyph in run.glyphs.iter() {
                    // **Colour glyphs are asked about first**, because for
                    // the fonts that have them the monochrome answer is
                    // *wrong*, not merely incomplete: a bitmap-only emoji
                    // font has no outline to extract, so the path below
                    // skips the glyph as `NoOutline` and the run advances
                    // blank. For every font without colour tables the
                    // question costs one `HashMap` miss on the font id and
                    // falls straight through — see `native/color_glyphs.rs`.
                    let colour = self.color_glyphs.resolve(
                        &run.font,
                        glyph.id,
                        run.origin,
                        glyph.offset,
                        run.size,
                        *transform,
                    );
                    match colour {
                        Some(ColorGlyph::Layers(layers)) => {
                            for (layer_glyph, layer_color) in layers {
                                // Each layer is an ordinary glyph of the
                                // *same* font — same cache, same subpixel
                                // phase, same clip machinery — drawn in the
                                // layer's palette colour instead of the
                                // run's. Everything else about this loop is
                                // the monochrome one below, deliberately:
                                // two paths that differ in colour alone can
                                // be diffed by eye.
                                let Self {
                                    glyphs,
                                    glyph_rasters,
                                    clips,
                                    pipeline,
                                    ..
                                } = self;
                                let pipeline = *pipeline;
                                let font = &run.font;
                                // Colour layers are always gray coverage: LCD's
                                // per-channel blending would tint a
                                // palette-resolved layer colour, so the `lcd`
                                // flag below is unconditionally false here —
                                // see `AaMode`'s documentation.
                                let placed = glyph_rasters.coverage(
                                    font,
                                    layer_glyph,
                                    run.size,
                                    run.origin,
                                    glyph.offset,
                                    *transform,
                                    false,
                                    || {
                                        let (outline, upm) = glyphs.outline(font, layer_glyph);
                                        outline.map(|path| (path, upm))
                                    },
                                );
                                let (mask, gx, gy) = match placed {
                                    super::glyph_raster::Glyph::NoOutline => continue,
                                    super::glyph_raster::Glyph::Blank => continue,
                                    super::glyph_raster::Glyph::Inked { raster, x, y, .. } => {
                                        let Some(mask) = raster.as_gray() else {
                                            continue;
                                        };
                                        (mask, x, y)
                                    }
                                };
                                let Some(view) = mask.view_translated(gx, gy, bounds) else {
                                    continue;
                                };
                                let need = Rect::new(
                                    view.x0 as f32,
                                    view.y0 as f32,
                                    (view.x0 + view.width as i32) as f32,
                                    (view.y0 + view.height as i32) as f32,
                                );
                                let resolved =
                                    resolve_clip_cached(clips, clip, *transform, surface, need);
                                let layer_color = Premul::from_straight(layer_color);
                                let (target, origin) = match stack.last_mut() {
                                    Some(frame) => (&mut frame.target, frame.origin),
                                    None => (&mut *root, (0, 0)),
                                };
                                if resolved.has_mask() {
                                    target.composite_coverage(
                                        view,
                                        origin,
                                        vieww_foundation::BlendMode::Normal,
                                        pipeline,
                                        |x, y| layer_color.scaled(resolved.coverage_at(x, y)),
                                    );
                                } else {
                                    target.composite_flat(
                                        view,
                                        origin,
                                        vieww_foundation::BlendMode::Normal,
                                        pipeline,
                                        layer_color,
                                    );
                                }
                            }
                            report.glyphs += 1;
                            report.colour_glyphs += 1;
                            continue;
                        }
                        Some(ColorGlyph::Bitmap { image, rect }) => {
                            // The bitmap is drawn with the image sampler, so
                            // rotation, clips and the colour pipeline apply
                            // to it exactly as they do to any `DrawImage` —
                            // including the mip path, which a downscaled
                            // strike can genuinely benefit from.
                            let (target, origin) = match stack.last_mut() {
                                Some(frame) => (&mut frame.target, frame.origin),
                                None => (&mut *root, (0, 0)),
                            };
                            self.paint_image(
                                target, origin, &image, rect, *transform, clip, surface,
                            );
                            report.glyphs += 1;
                            report.colour_glyphs += 1;
                            continue;
                        }
                        None => {}
                    }
                    // **The glyph's coverage comes from the raster cache, not
                    // from a fresh rasterisation.**
                    //
                    // The three allocations and the scanline pass this used to
                    // run for every glyph of every frame are `glyph_raster`'s
                    // miss path now, and a window whose text has not moved
                    // takes none of them. `native/glyph_raster.rs` has the
                    // measurement and the reason the key is exact rather than
                    // phase-quantised.
                    //
                    // The clip is *not* part of that key — the same glyph is
                    // drawn under different clips — so the mask is cached
                    // unclipped and confined to the clip's bounds here, on the
                    // way out, by `view_at`. The clip's *mask*, when it has
                    // one, is still resolved over the glyph's own ink rather
                    // than over the whole clip: a line of code is a few hundred
                    // glyphs sharing one panel-sized clip, and the difference
                    // between those two is the difference between a frame and a
                    // stall.
                    // All four fields borrowed disjointly in one place: the
                    // cached mask is a borrow of `glyph_rasters`, and the clip
                    // resolution that follows needs `clips` mutably at the same
                    // time. Reaching through `self` for the second would be a
                    // second borrow of the whole struct.
                    let Self {
                        glyphs,
                        glyph_rasters,
                        clips,
                        pipeline,
                        lcd_frame,
                        ..
                    } = self;
                    let pipeline = *pipeline;
                    // **The LCD gate, per glyph run.** `lcd_frame` already
                    // holds the frame-level answer (mode on, opaque
                    // background, gamma-space pipeline — see `AaMode`); the
                    // one test left is the destination, because per-channel
                    // blending is only defined over the opaque root and a
                    // layer's glyphs must stay gray. A run that falls back
                    // here is a *separate cache entry*, not a conversion —
                    // the same glyph can be live both ways at once.
                    let use_lcd = *lcd_frame && stack.is_empty();
                    let font = &run.font;
                    let id = glyph.id;
                    let placed = glyph_rasters.coverage(
                        font,
                        id,
                        run.size,
                        run.origin,
                        glyph.offset,
                        *transform,
                        use_lcd,
                        || {
                            let (outline, upm) = glyphs.outline(font, id);
                            outline.map(|path| (path, upm))
                        },
                    );
                    // The count is of glyphs that reached the backend, which
                    // is not the same as glyphs that inked pixels: a space has
                    // no outline and was never drawn, while an outline too
                    // small to cover a pixel was. See `glyph_raster::Glyph`.
                    match placed {
                        super::glyph_raster::Glyph::NoOutline => continue,
                        super::glyph_raster::Glyph::Blank => {
                            report.glyphs += 1;
                            continue;
                        }
                        super::glyph_raster::Glyph::Inked {
                            raster: super::glyph_raster::Rasterized::Lcd(mask),
                            x,
                            y,
                            ..
                        } => {
                            // The LCD path: same clip machinery, same
                            // position arithmetic, a three-channel view and
                            // `composite_lcd` instead. The run's *straight*
                            // colour goes in — the per-channel blend wants to
                            // scale each channel by its own coverage, which a
                            // pre-scaled colour cannot do.
                            let Some(view) = mask.view_translated(x, y, bounds) else {
                                report.glyphs += 1;
                                continue;
                            };
                            let need = Rect::new(
                                view.x0 as f32,
                                view.y0 as f32,
                                (view.x0 + view.width as i32) as f32,
                                (view.y0 + view.height as i32) as f32,
                            );
                            let resolved =
                                resolve_clip_cached(clips, clip, *transform, surface, need);
                            let (target, origin) = match stack.last_mut() {
                                Some(frame) => (&mut frame.target, frame.origin),
                                None => (&mut *root, (0, 0)),
                            };
                            if resolved.has_mask() {
                                target.composite_lcd(view, origin, run.color, |x, y| {
                                    resolved.coverage_at(x, y)
                                });
                            } else {
                                target.composite_lcd(view, origin, run.color, |_, _| 1.0);
                            }
                            report.glyphs += 1;
                            continue;
                        }
                        super::glyph_raster::Glyph::Inked {
                            raster: super::glyph_raster::Rasterized::Gray(mask),
                            x,
                            y,
                            ..
                        } => {
                            // The gray path, unchanged — which includes being
                            // what an LCD renderer draws inside layers, and
                            // what every renderer drew before `AaMode` existed.
                            let Some(view) = mask.view_translated(x, y, bounds) else {
                                report.glyphs += 1;
                                continue;
                            };
                            let need = Rect::new(
                                view.x0 as f32,
                                view.y0 as f32,
                                (view.x0 + view.width as i32) as f32,
                                (view.y0 + view.height as i32) as f32,
                            );
                            let resolved =
                                resolve_clip_cached(clips, clip, *transform, surface, need);
                            let (target, origin) = match stack.last_mut() {
                                Some(frame) => (&mut frame.target, frame.origin),
                                None => (&mut *root, (0, 0)),
                            };
                            if resolved.has_mask() {
                                target.composite_coverage(
                                    view,
                                    origin,
                                    vieww_foundation::BlendMode::Normal,
                                    pipeline,
                                    |x, y| color.scaled(resolved.coverage_at(x, y)),
                                );
                            } else {
                                target.composite_flat(
                                    view,
                                    origin,
                                    vieww_foundation::BlendMode::Normal,
                                    pipeline,
                                    color,
                                );
                            }
                            report.glyphs += 1;
                        }
                    }
                }
                report.glyph_runs += 1;
                if !clip.shapes().is_empty() {
                    report.clips += 1;
                }
                report.translated_commands += 1;
            }
            Command::PushLayer {
                bounds,
                alpha,
                blend,
                clip,
                filter,
            } => {
                let parent_bounds = match stack.last() {
                    Some(frame) => Rect::new(
                        frame.origin.0 as f32,
                        frame.origin.1 as f32,
                        (frame.origin.0 + frame.target.width as i32) as f32,
                        (frame.origin.1 + frame.target.height as i32) as f32,
                    ),
                    None => surface,
                };
                // No `.inflate(filter.bounds_expansion())` here: `bounds` has
                // already been grown by exactly that margin. Every `PushLayer`
                // with real content behind it reaches this as the second half
                // of a push/pop pair (`Canvas::pop_layer` — `scene.rs`), and
                // `pop_layer` *replaces* the declared bounds outright with
                // `contents.inflate(reach)` — see its own doc comment ("the
                // single most recognisable way a blur is implemented wrong")
                // for why the margin has to be there at all. Adding `reach`
                // again here doubled it for every filtered layer this
                // renderer has ever drawn: an offscreen buffer (and the blur
                // that runs on it) roughly twice as large as the filter
                // actually reaches, silently, because the two call sites each
                // assumed they were the only one growing the bounds. Found
                // from a visibly oversized glow behind a studio tab
                // indicator — see `blur_bounds_are_expanded_exactly_once`
                // below.
                let dev_bounds = bounds
                    .intersect(parent_bounds)
                    // **The layer's own clip cuts its region.** The `Clip`
                    // recorded with a `PushLayer` is the canvas clip in force
                    // at push time, and this renderer used to discard it
                    // outright (`let _ = clip;`) — a layer pushed inside a
                    // rounded clip escaped the clip entirely, drawing its
                    // whole resolved rectangle over corners the clip was
                    // supposed to remove. The rect half of the clip narrows
                    // the offscreen buffer here, for free; the *shape* half
                    // is applied as a coverage multiply at pop, because
                    // clipping the buffer is not expressible as a rectangle.
                    .intersect(clip_bounds(clip, surface))
                    .intersect(surface);
                let x0 = dev_bounds.left.floor() as i32;
                let y0 = dev_bounds.top.floor() as i32;
                let x1 = dev_bounds.right.ceil() as i32;
                let y1 = dev_bounds.bottom.ceil() as i32;
                let w = (x1 - x0).max(0) as u32;
                let h = (y1 - y0).max(0) as u32;
                #[cfg(test)]
                LAST_LAYER_TARGET_SIZE.with(|cell| cell.set(Some((w, h))));
                let mut target = self.targets.acquire(w, h);
                if filter.backdrop {
                    // Real backdrop sampling: seed this layer's buffer with a
                    // copy of whatever the parent already has painted at this
                    // exact position, then apply the filter to *that* copy
                    // right now — before any of this layer's own content
                    // (the child commands between this `PushLayer` and its
                    // matching `PopLayer`) paints into the same buffer. That
                    // ordering is the whole difference between a real
                    // backdrop filter and a plain one: content painted after
                    // this point must land on top of an already-blurred
                    // background, sharp, not get blurred along with it — see
                    // `ImageFilter::backdrop`'s doc. `PopLayer` below
                    // deliberately does not filter again for a backdrop
                    // layer, because it already happened here.
                    let (parent, parent_origin) = current!();
                    target.snapshot_from(parent, parent_origin, (x0, y0));
                    if filter.blur_sigma > 0.0 {
                        effects::blur_cached(
                            &mut target,
                            filter.blur_sigma,
                            filter.blur_angle,
                            &mut self.blur_cache,
                        );
                    }
                    if let Some(matrix) = &filter.color_matrix {
                        effects::color_matrix(&mut target, matrix);
                    }
                    report.filtered_layers += 1;
                }
                stack.push(LayerFrame {
                    target,
                    origin: (x0, y0),
                    alpha: *alpha,
                    blend: *blend,
                    filter: *filter,
                    clip: clip.clone(),
                });
                report.layers += 1;
                report.translated_commands += 1;
            }
            Command::PopLayer => {
                let Some(mut frame) = stack.pop() else {
                    return Err(RendererError::Render(
                        "PopLayer with no matching PushLayer".into(),
                    ));
                };
                // A backdrop layer's filter already ran, in `PushLayer`
                // above, on the sampled backdrop alone — applying it again
                // here would additionally blur this layer's own content
                // (the tint, the children), which is exactly the ordering
                // bug a real backdrop filter must not have.
                if !frame.filter.is_noop() && !frame.filter.backdrop {
                    if frame.filter.blur_sigma > 0.0 {
                        effects::blur_cached(
                            &mut frame.target,
                            frame.filter.blur_sigma,
                            frame.filter.blur_angle,
                            &mut self.blur_cache,
                        );
                    }
                    if let Some(matrix) = &frame.filter.color_matrix {
                        effects::color_matrix(&mut frame.target, matrix);
                    }
                    report.filtered_layers += 1;
                }
                // **A shaped clip on the layer multiplies into the resolved
                // buffer, here, once.**
                //
                // Why at pop and not at push: a clip's *shape* cannot shrink
                // an offscreen buffer (that is a rectangle's job), and it
                // cannot be a per-draw clip inside the layer either — the
                // children already carry their own, tighter or equal, clip
                // states, so multiplying it in per child would be wasted
                // work. One coverage multiply over the finished layer, just
                // before it composites, is the whole cost — and it composites
                // through the ordinary path, so blends and group alpha still
                // apply to the clipped pixels exactly as they did before.
                //
                // The multiply itself is fused into the composite's walk
                // when the take kernel's conditions hold (`Target::
                // composite_clipped_layer_and_clear`): the row is scaled and
                // handed to the kernel while it is still in cache, instead of
                // the old pair — a whole-buffer scale pass, then a second
                // walk to read the scaled pixels back down. When they do not
                // hold, the fused method falls back to the scale-then-
                // composite pair itself, so this arm stays the one place a
                // layer's clip meets its pixels.
                let mut clip_mask = None;
                if !frame.clip.is_none() && !frame.clip.shapes().is_empty() {
                    let region = Rect::new(
                        frame.origin.0 as f32,
                        frame.origin.1 as f32,
                        (frame.origin.0 + frame.target.width as i32) as f32,
                        (frame.origin.1 + frame.target.height as i32) as f32,
                    );
                    clip_mask = resolve_clip_cached(
                        &mut self.clips,
                        &frame.clip,
                        Transform::IDENTITY,
                        surface,
                        region,
                    )
                    .into_mask();
                }
                let (parent, parent_origin) = current!();
                let (dx, dy) = (
                    frame.origin.0 - parent_origin.0,
                    frame.origin.1 - parent_origin.1,
                );
                match clip_mask {
                    Some(mask) => {
                        parent.composite_clipped_layer_and_clear(
                            &mut frame.target,
                            dx,
                            dy,
                            frame.blend,
                            frame.alpha,
                            self.pipeline,
                            mask,
                            frame.origin,
                        );
                    }
                    None => {
                        parent.composite_layer_and_clear(
                            &mut frame.target,
                            dx,
                            dy,
                            frame.blend,
                            frame.alpha,
                            self.pipeline,
                        );
                    }
                }
                self.targets.release(frame.target);
                report.translated_commands += 1;
            }
        }
        Ok(())
    }

    /// Draw `image` into `rect` through `transform`, confined to `clip` and
    /// `surface` — the shared body of `Command::DrawImage` and the bitmap
    /// colour-glyph path, extracted so the two cannot drift apart.
    ///
    /// # Minification goes to the mip pyramid
    ///
    /// Before the loop, the source-texels-per-destination-pixel rate is
    /// measured ([`minification_ratio`]); at `≥ 2` the sampler reads from the
    /// image's cached pyramid ([`MipCache`]) instead of the base image, which
    /// turns a moiré-producing undersample into a correct average. Below 2
    /// nothing changes: the plain bilinear path is byte-for-byte what it
    /// always was, which is what keeps every committed golden image valid.
    #[allow(clippy::too_many_arguments)]
    fn paint_image(
        &mut self,
        target: &mut Target,
        origin: (i32, i32),
        image: &vieww_foundation::Image,
        rect: Rect,
        transform: Transform,
        clip: &Clip,
        surface: Rect,
    ) {
        // Bounds first, then the mask over just the pixels this image
        // will be sampled into.
        let bounds = clip_bounds(clip, surface);
        let mut dev_bounds = transform
            .apply_rect(rect)
            .intersect(bounds)
            .intersect(surface);
        // **Under a region replay, only the region is drawn** — the rule
        // `paint_shape` already follows, for the reason given there. A picture
        // did not: with one strip of a scrolling library to repaint, every
        // tile the strip touched had its rounded clip rasterised over the
        // whole tile (the clip cache lasts a frame and is keyed in device
        // space, so a tile that moved is a miss) and was sampled top to
        // bottom, for the write mask to throw most of it away. A sample is
        // per pixel, so the narrower box gives the same values where it draws.
        if let (Some((x0, y0, x1, y1)), (0, 0)) = (target.write_mask(), origin) {
            #[expect(clippy::cast_precision_loss, reason = "surface pixel coordinates")]
            let region = Rect::new(x0 as f32, y0 as f32, x1 as f32, y1 as f32);
            dev_bounds = dev_bounds.intersect(region);
        }
        if dev_bounds.is_empty() {
            return;
        }
        let resolved = resolve_clip_cached(&mut self.clips, clip, transform, surface, dev_bounds);
        let x0 = dev_bounds.left.floor().max(origin.0 as f32) as i32;
        let x1 = dev_bounds.right.ceil() as i32;
        let y0 = dev_bounds.top.floor().max(origin.1 as f32) as i32;
        let y1 = dev_bounds.bottom.ceil() as i32;
        // **Inverted once, not once per pixel.** The mapping from
        // device space back into the image is the same for every pixel
        // of this command; inverting it inside the loop made drawing
        // one 860x538 screenshot cost 47 ms — 460 000 matrix
        // inversions — and was the whole reason a page with a picture
        // on it could not scroll. A transform that cannot be inverted
        // is degenerate and covers no pixels, so there is nothing to
        // draw and the command is skipped rather than looped over.
        let Some(inverse) = invert_transform(transform) else {
            return;
        };
        let ratio = minification_ratio(image, rect, &inverse);
        let chain = if ratio >= 2.0 {
            Some(self.image_mips.chain(image))
        } else {
            None
        };
        // # Row slicing, and the two hoists this loop lived without
        //
        // Every pixel of this draw paid three per-pixel costs that are
        // per-row or per-draw decisions in disguise: `target.get` and
        // `target.set` each re-derived `y * width + x` and re-checked the
        // pixel against all four buffer edges through an `Option`, and
        // `set` re-unioned the ink box per written pixel. The same bounds
        // arithmetic `composite_coverage` hoisted (see its own comment) is
        // done once per row here: `ty` either lands on the buffer for the
        // whole row or for none of it, and the written columns are one
        // contiguous clip of `x0..x1`. Pixels outside are exactly the ones
        // the old `get`/`set` pair silently dropped — `get` read
        // `TRANSPARENT`, the blend ran, `set` discarded — so excluding them
        // by the ranges is the same result computed once, not a behaviour
        // change.
        //
        // The **opaque fast path** is the same rule `composite_coverage`
        // established: an opaque source under the normal blend in gamma
        // space *replaces* the destination — nothing to read, mix and write
        // back. That is the interior of every photo, screenshot and opaque
        // icon drawn at 1:1, which before this paid a destination load and
        // a twenty-eight-way blend dispatch per pixel. Exactly `== 1.0`,
        // not `>=`: `over` with an alpha above one produces a *negative*
        // destination term, so an overshot alpha is not a replacement. At
        // exactly one it is.
        let normal = matches!(self.pipeline, ColorPipeline::GammaSpace);
        let (tw, th) = (target.width as i32, target.height as i32);
        // The written column window, in this buffer's own coordinates: the
        // same clip of `x0..x1` for every row, taken once.
        let tx_lo = (x0 - origin.0).max(0);
        let tx_hi = (x1 - origin.0).min(tw);
        // The bounding box of what actually lands, recorded once at the end —
        // the same union today's per-pixel `set` marks would have produced,
        // so `ink` neither over- nor under-reports against the old walk.
        let mut ink: Option<(i32, i32, i32, i32)> = None;
        // **An upright picture goes a row at a time** (`ImageRows`): the same
        // samples, bit for bit, with the work that is the same down a column
        // or along a row done once. That is every picture an app draws except
        // one that has been turned, which keeps the per-pixel loop below.
        if inverse.b == 0.0
            && inverse.c == 0.0
            && rect.width() > 0.0
            && rect.height() > 0.0
            && tx_lo < tx_hi
            && y0 < y1
        {
            let mask = resolved.into_mask();
            // `Transform::apply` adds a zero for the other axis; the same
            // zero is added here, from a point on this draw.
            let (px0, py0) = ((tx_lo + origin.0) as f32 + 0.5, y0 as f32 + 0.5);
            let us: Vec<f32> = (tx_lo..tx_hi)
                .map(|tx| {
                    let local = inverse.apply(Offset::new((tx + origin.0) as f32 + 0.5, py0));
                    (local.dx - rect.left) / rect.width()
                })
                .collect();
            let inside: Vec<bool> = us.iter().map(|u| (0.0..1.0).contains(u)).collect();
            // The columns that are inside the picture at all: one run, since
            // `u` only goes one way along a row. The copy below needs every
            // column of the run inside, so it is taken only when that is so.
            let span = {
                let first = inside.iter().position(|inside| *inside).unwrap_or(0);
                let last = inside
                    .iter()
                    .rposition(|inside| *inside)
                    .map_or(0, |i| i + 1);
                if inside[first..last].iter().all(|inside| *inside) {
                    (first, last)
                } else {
                    (0, inside.len())
                }
            };
            let one_run = inside[span.0..span.1].iter().all(|inside| *inside);
            let mut rows =
                ImageRows::new(image, chain.as_ref().map(|chain| (&chain[..], ratio)), &us);
            let mut samples = vec![Premul::TRANSPARENT; us.len()];
            for y in y0..y1 {
                let ty = y - origin.1;
                if ty < 0 || ty >= th {
                    continue;
                }
                let local = inverse.apply(Offset::new(px0, y as f32 + 0.5));
                let v = (local.dy - rect.top) / rect.height();
                if !(0.0..1.0).contains(&v) {
                    continue;
                }
                rows.row(v, &mut samples);
                let row = &mut target.pixels[ty as usize * target.width as usize..]
                    [tx_lo as usize..tx_hi as usize];
                let (mut first, mut last) = (usize::MAX, 0usize);
                // **A row of an opaque picture with nothing clipping it is a
                // copy.** Every sample replaces what is under it, so there is
                // nothing to decide per pixel — and that is the whole of a
                // photo, a 3D viewport or a game's room, on every frame it
                // changes.
                if one_run
                    && mask.is_none()
                    && normal
                    && span.0 < span.1
                    && samples[span.0..span.1].iter().all(|s| s.a == 1.0)
                {
                    row[span.0..span.1].copy_from_slice(&samples[span.0..span.1]);
                    (first, last) = (span.0, span.1 - 1);
                } else {
                    // **Most of a clipped or cut-out picture is still a copy.**
                    // A photo in a rounded tile is clipped along four corners
                    // and whole everywhere else; a figure on a clear ground is
                    // solid inside its outline. Walking either a pixel at a
                    // time — a mask lookup with four bounds checks, a scale,
                    // a three-way blend choice — was a hundred instructions a
                    // pixel and a quarter of everything a scrolling library
                    // drew (callgrind, 2026-12-26). So the row is taken in
                    // runs: where the clip covers a pixel wholly and the
                    // sample is opaque, the sample *is* the result (scaling
                    // by exactly one changes nothing, and an opaque source
                    // replaces what is under it), and the run is copied. The
                    // pixels between runs go the way they always did.
                    let coverage = match mask {
                        Some(mask) => mask.row_span(tx_lo + origin.0, y, samples.len()),
                        None => None,
                    };
                    let whole = |i: usize| match (mask, coverage) {
                        (None, _) => true,
                        (Some(_), Some(row)) => row[i] == 1.0,
                        (Some(mask), None) => {
                            mask.coverage_at(tx_lo + i as i32 + origin.0, y) == 1.0
                        }
                    };
                    let mut i = span.0;
                    while i < span.1 {
                        let start = i;
                        if normal {
                            while i < span.1 && inside[i] && samples[i].a == 1.0 && whole(i) {
                                i += 1;
                            }
                        }
                        if i > start {
                            row[start..i].copy_from_slice(&samples[start..i]);
                            first = first.min(start);
                            last = i - 1;
                            continue;
                        }
                        i += 1;
                        let (i, sample) = (start, &samples[start]);
                        if !inside[i] {
                            continue;
                        }
                        let src = match mask {
                            Some(mask) => {
                                let c = match coverage {
                                    Some(row) => row[i],
                                    None => mask.coverage_at(tx_lo + i as i32 + origin.0, y),
                                };
                                if c <= 0.0 {
                                    continue;
                                }
                                sample.scaled(c)
                            }
                            // Coverage of exactly one: `scaled(1.0)` is the sample.
                            None => *sample,
                        };
                        let dst = &mut row[i];
                        *dst = if normal && src.a == 1.0 {
                            src
                        } else if normal {
                            over(src, *dst)
                        } else {
                            blend_with_pipeline(
                                self.pipeline,
                                vieww_foundation::BlendMode::Normal,
                                src,
                                *dst,
                            )
                        };
                        first = first.min(i);
                        last = i;
                    }
                }
                if first != usize::MAX {
                    let (left, right) = (tx_lo + first as i32, tx_lo + last as i32 + 1);
                    ink = Some(match ink {
                        Some((ax0, ay0, ax1, ay1)) => {
                            (ax0.min(left), ay0.min(ty), ax1.max(right), ay1.max(ty + 1))
                        }
                        None => (left, ty, right, ty + 1),
                    });
                }
            }
            if let Some((x0, y0, x1, y1)) = ink {
                target.mark_ink_box(x0, y0, x1, y1);
            }
            return;
        }
        for y in y0..y1 {
            let ty = y - origin.1;
            if ty < 0 || ty >= th {
                continue;
            }
            if tx_lo >= tx_hi {
                continue;
            }
            let pixel_row = ty as usize * target.width as usize;
            for tx in tx_lo..tx_hi {
                let x = tx + origin.0;
                let c = resolved.coverage_at(x, y);
                if c <= 0.0 {
                    continue;
                }
                let sample = match &chain {
                    Some(chain) => sample_device_pixel_mipped(
                        chain,
                        image,
                        rect,
                        inverse,
                        x as f32 + 0.5,
                        y as f32 + 0.5,
                        ratio,
                    ),
                    None => sample_device_pixel_with(
                        image,
                        rect,
                        inverse,
                        x as f32 + 0.5,
                        y as f32 + 0.5,
                    ),
                };
                if let Some(sample) = sample {
                    let src = sample.scaled(c);
                    let index = pixel_row + tx as usize;
                    if normal && src.a == 1.0 {
                        target.pixels[index] = src;
                    } else {
                        let dst = target.pixels[index];
                        target.pixels[index] = if normal {
                            over(src, dst)
                        } else {
                            blend_with_pipeline(
                                self.pipeline,
                                vieww_foundation::BlendMode::Normal,
                                src,
                                dst,
                            )
                        };
                    }
                    ink = Some(match ink {
                        Some((ax0, ay0, ax1, ay1)) => {
                            (ax0.min(tx), ay0.min(ty), ax1.max(tx + 1), ay1.max(ty + 1))
                        }
                        None => (tx, ty, tx + 1, ty + 1),
                    });
                }
            }
        }
        if let Some((x0, y0, x1, y1)) = ink {
            target.mark_ink_box(x0, y0, x1, y1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_shape(
        &mut self,
        target: &mut Target,
        origin: (i32, i32),
        polylines: &[super::geometry::flatten::Polyline],
        local_bounds: Rect,
        transform: Transform,
        paint: &crate::Paint,
        clip: &Clip,
        surface: Rect,
        rrect: Option<super::geometry::fill::RoundedRect>,
    ) {
        if paint.is_invisible() {
            return;
        }
        // Rasterise the shape against the clip's bounding box first: that is
        // what decides which of its pixels can exist. Only then resolve the
        // clip's mask, and only over the region the shape actually inked.
        //
        // The walk goes through the fill cache: keyed on the exact geometry
        // bits and the clip, so a hit is the same bytes the walk would have
        // produced — see `native/fill_cache.rs`. The rectangle fast path
        // inside `rasterize` still runs first for axis-aligned panels; this
        // is the irregular-shape cost being memoised. A shape recognized as
        // a rounded rectangle takes its closed-form mask instead — the same
        // bytes, the middle band computed as spans rather than walked
        // (`geometry/fill.rs` holds the equivalence oracle).
        //
        // **Under a region replay, only the region is rasterised.** The
        // write mask already stops a shape's pixels landing outside the
        // region being repainted; until this, the shape's whole coverage was
        // still walked and composited first. A row's card is a few hundred
        // thousand device pixels and a ticking price cell inside it a few
        // thousand, so a live feed's ten small regions each paid for a whole
        // card — the replay cost more than the full frame it was avoiding
        // (the Redmi's CPU path, 2026-11-15). Coverage is per pixel, so the
        // narrower box yields the same values where the two overlap. It
        // bypasses the fill cache: a region is not a key worth keeping.
        let mut bound = clip_bounds(clip, surface);
        let mut narrowed = false;
        if let (Some((x0, y0, x1, y1)), (0, 0)) = (target.write_mask(), origin) {
            #[expect(clippy::cast_precision_loss, reason = "surface pixel coordinates")]
            let region = Rect::new(x0 as f32, y0 as f32, x1 as f32, y1 as f32);
            let held = bound.intersect(region);
            if held.is_empty() {
                return;
            }
            narrowed = held != bound;
            bound = held;
        }
        //
        // **A rectangle or a rounded rectangle comes as bands** where the
        // fill cache is not in play (off — every tier today — or bypassed by
        // the region above): its middle rows are one row, and a flat fill
        // composites them from that row instead of from a materialised mask
        // (`fill::BandedMask`). Anything else needs the mask, and gets it
        // assembled from the bands — the same mask `rect_mask` and
        // `rrect_mask` return, since that is how they build it.
        use super::geometry::fill;
        let banded = if narrowed || !self.fills.is_enabled() {
            match rrect {
                Some(rr) => Some(self.fills.rrect_bands(rr, polylines, bound)),
                None => fill::axis_aligned_rect(polylines)
                    .map(|r| fill::rect_bands(r, bound).map(std::rc::Rc::new)),
            }
        } else {
            None
        };
        let cover = match banded {
            Some(None) => return,
            Some(Some(bands)) => Coverage::Banded(bands),
            None => Coverage::Mask(match rrect {
                Some(rr) if narrowed => fill::rrect_mask(rr, polylines, bound),
                None if narrowed => fill::rasterize(polylines, bound),
                Some(rr) => self.fills.coverage_rrect(polylines, bound, rr),
                None => self.fills.coverage(polylines, bound),
            }),
        };
        let (nx0, ny0, nx1, ny1) = cover.bounds();
        if nx1 <= nx0 || ny1 <= ny0 {
            return;
        }
        let need = Rect::new(nx0 as f32, ny0 as f32, nx1 as f32, ny1 as f32);
        let resolved = resolve_clip_cached(&mut self.clips, clip, transform, surface, need);
        let inverse = invert(transform);
        let flat = Premul::from_straight(paint.color);

        // **The flat, unclipped fill does not need a closure at all.**
        //
        // It is also the overwhelming majority of what an interface draws:
        // every panel, every divider, every button face, every icon path, the
        // interior of every glyph-free rectangle in the window. Routing it
        // through the general `color_at` callback meant, per pixel, an indirect
        // call, a `resolved.coverage_at` that re-checked four bounds to answer
        // "1.0", and a match on a `gradient: Option` that is `None`. None of
        // those depend on the pixel. `composite_flat` is the same compositing
        // arithmetic with the three of them hoisted out, so the inner loop is a
        // coverage load, a scale and a blend.
        if paint.gradient.is_none() && !resolved.has_mask() {
            let normal = vieww_foundation::BlendMode::Normal;
            match &cover {
                Coverage::Mask(mask) => {
                    target.composite_flat(mask.view(), origin, normal, self.pipeline, flat);
                }
                Coverage::Banded(bands) => {
                    for view in bands.views() {
                        target.composite_flat(view, origin, normal, self.pipeline, flat);
                    }
                }
            }
            return;
        }
        let mask = cover.into_mask();

        // A gradient's stops, the shape's bounds and the inverse of its
        // transform are all the same for every pixel of the shape. Folding them
        // together once — see `gradient::DeviceRamp` — is what took this branch
        // from the most expensive per-pixel function in the renderer down to a
        // multiply and an add.
        let device_ramp = match (&paint.gradient, inverse) {
            (Some(gradient), Some(inv)) => {
                Some(gradient::DeviceRamp::new(gradient, local_bounds, inv))
            }
            _ => None,
        };

        // An unclipped gradient fill, like an unclipped flat one, does not need
        // a closure per pixel.
        if let (Some(ramp), false) = (&device_ramp, resolved.has_mask()) {
            target.composite_gradient(
                mask.view(),
                origin,
                vieww_foundation::BlendMode::Normal,
                self.pipeline,
                ramp,
            );
            return;
        }
        // What is left is the clipped cases: a shape with a real clip *mask*
        // over it. Under a normal blend in gamma space the walk is fused —
        // `composite_clipped_shape` reads the clip's cached rows in place
        // (no staging row, no per-pixel closure) and skips the coverage work
        // on the shape's opaque-interior rows, where a flat colour runs the
        // SIMD row kernel with the clip as the mask.
        //
        // A row-kernel version that *staged* each row's clip-scaled colour in
        // scratch for `over_masked_row` was tried first and REVERTED: on the
        // 2-core reference machine it measured *worse* on the clip-heavy
        // fixtures — `00-fills-rrect-clip` 5.00 -> 5.87 ms best of three,
        // `00-fills-nested-clips` 4.76 -> 5.44 — because a frame is hundreds
        // of *small* clipped fills and the staging pass (two scratch rows
        // written and read back per call) costs more than the indirect call
        // it removed. The fused form pays no staging at all; the closure's
        // per-pixel work is one bounds-checked lookup and a `scaled`, which
        // is what the non-gamma pipelines still run below.
        let normal = matches!(self.pipeline, ColorPipeline::GammaSpace);
        if normal {
            if let Some(clip_mask) = resolved.into_mask() {
                target.composite_clipped_shape(
                    mask.view(),
                    origin,
                    clip_mask,
                    flat,
                    device_ramp.as_ref(),
                );
                return;
            }
        }
        target.composite_coverage(
            mask.view(),
            origin,
            vieww_foundation::BlendMode::Normal,
            self.pipeline,
            |x, y| {
                let clip_c = resolved.coverage_at(x, y);
                if clip_c <= 0.0 {
                    return Premul::TRANSPARENT;
                }
                let color = match &device_ramp {
                    Some(ramp) => ramp.at_device(x, y),
                    None => flat,
                };
                color.scaled(clip_c)
            },
        );
    }
}

/// What `paint_shape` composites from: a mask, or a rectangle's bands.
enum Coverage {
    Mask(super::geometry::fill::CoverageMask),
    Banded(std::rc::Rc<super::geometry::fill::BandedMask>),
}

impl Coverage {
    /// Device bounds, `(x0, y0, x1, y1)` half-open.
    fn bounds(&self) -> (i32, i32, i32, i32) {
        match self {
            Self::Mask(m) => (m.x0, m.y0, m.x0 + m.width as i32, m.y0 + m.height as i32),
            Self::Banded(b) => b.bounds(),
        }
    }

    fn into_mask(self) -> super::geometry::fill::CoverageMask {
        match self {
            Self::Mask(m) => m,
            Self::Banded(b) => std::rc::Rc::unwrap_or_clone(b).assemble(),
        }
    }
}

/// This renderer's only cache is derived glyph outlines — it samples
/// [`vieww_foundation::Image`] data directly rather than holding a converted
/// copy of its own, so there is no image cache here to trim. Outlines are
/// cheap to re-extract and every visible run needs its font again on the very
/// next frame, so they are kept warm up to
/// [`MemoryPressure::trims_everything`] — matching the old vello-based
/// backends' "keep the small hot thing, drop the large idle one" trade, just
/// with nothing large and idle left to drop.
impl Trim for NativeRenderer {
    fn trim(&mut self, pressure: MemoryPressure) {
        if pressure.trims_everything() {
            self.glyphs.clear();
            self.glyph_rasters.clear();
            // Colour-glyph tables and mip pyramids are the same kind of
            // derived, re-buildable data the outline and raster caches are —
            // clear them under the same pressure, for the same reasons.
            self.color_glyphs.clear();
            self.image_mips.clear();
        }
    }
}

fn rect_polygon(rect: Rect, transform: Transform) -> super::geometry::flatten::Polyline {
    rounded_rect_polygon_transformed(rect, 0.0, transform)
}

/// The two bands of a rounded rectangle's guaranteed-full-coverage interior,
/// in device pixels, inset a pixel for the antialiased rim — or `None`.
///
/// This is what a **covered** shadow does not blend: the region the opaque
/// fill that follows it is about to replace wholesale. The two bands are the
/// "plus" a rounded rect covers at coverage exactly one — a horizontal strip
/// across the full width between the corner zones, and a vertical strip down
/// the full height between them — each pulled in a device pixel so the fill's
/// antialiased rim, where its coverage is fractional and the shadow beneath
/// would show through the blend, is never skipped.
///
/// `None` when the transform is not axis-aligned (the interior is not two
/// axis-aligned bands), or the rectangle is too small to leave anything worth
/// skipping — the caller then blends the whole patch, which is what every
/// shadow was before `covered` existed.
///
/// The bands' x-ranges are nested by construction — the horizontal strip
/// spans `[left + rx, right - rx]`, the vertical one the wider
/// `[left, right]` — so for any row the union of the bands that contain it
/// is one contiguous run, which is the shape [`Target::composite_tinted_within`]
/// carves out of each row.
fn covered_bands(
    rect: Rect,
    radius: f32,
    transform: Transform,
) -> Option<[(i32, i32, i32, i32); 2]> {
    if transform.b != 0.0 || transform.c != 0.0 {
        return None;
    }
    let corners = [
        transform.apply(Offset::new(rect.left, rect.top)),
        transform.apply(Offset::new(rect.right, rect.top)),
        transform.apply(Offset::new(rect.right, rect.bottom)),
        transform.apply(Offset::new(rect.left, rect.bottom)),
    ];
    let (mut l, mut t) = (f32::INFINITY, f32::INFINITY);
    let (mut r, mut b) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for c in corners {
        l = l.min(c.dx);
        r = r.max(c.dx);
        t = t.min(c.dy);
        b = b.max(c.dy);
    }
    if !(r - l).is_finite() || !(b - t).is_finite() || r - l <= 3.0 || b - t <= 3.0 {
        return None;
    }
    let rx = (radius * transform.a.abs()).clamp(0.0, (r - l) / 2.0);
    let ry = (radius * transform.d.abs()).clamp(0.0, (b - t) / 2.0);
    // A band is whole pixels: floor the low edges, ceil the high ones, and
    // drop it if nothing survives the one-pixel inset.
    let band = |x_lo: f32, y_lo: f32, x_hi: f32, y_hi: f32| -> Option<(i32, i32, i32, i32)> {
        let (x0, y0) = (x_lo.floor() as i32, y_lo.floor() as i32);
        let (x1, y1) = (x_hi.ceil() as i32, y_hi.ceil() as i32);
        (x0 < x1 && y0 < y1).then_some((x0, y0, x1, y1))
    };
    let horizontal = band(l + rx + 1.0, t + 1.0, r - rx - 1.0, b - 1.0)?;
    let vertical = band(l + 1.0, t + ry + 1.0, r - 1.0, b - ry - 1.0);
    Some([horizontal, vertical.unwrap_or(horizontal)])
}

/// The device-space form of a path recognized as a rounded rectangle, or
/// `None` — see [`paint_shape`]'s use of it.
///
/// `None` whenever the transform is not axis-aligned (skew or rotation turns
/// the straight edges away from the axes, and the closed form's whole
/// premise is that the device edges are vertical and horizontal), and for a
/// shape that collapses to nothing under the transform. The caller then takes
/// the general walk, which is always right.
fn device_rrect(
    path: &crate::Path,
    transform: Transform,
) -> Option<super::geometry::fill::RoundedRect> {
    let (rect, radius) = path.as_rounded_rect()?;
    if transform.b != 0.0 || transform.c != 0.0 {
        return None;
    }
    let corners = [
        transform.apply(Offset::new(rect.left, rect.top)),
        transform.apply(Offset::new(rect.right, rect.top)),
        transform.apply(Offset::new(rect.right, rect.bottom)),
        transform.apply(Offset::new(rect.left, rect.bottom)),
    ];
    let (mut l, mut t) = (f32::INFINITY, f32::INFINITY);
    let (mut r, mut b) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for c in corners {
        l = l.min(c.dx);
        r = r.max(c.dx);
        t = t.min(c.dy);
        b = b.max(c.dy);
    }
    if !(r - l).is_finite() || !(b - t).is_finite() || r - l <= 0.0 || b - t <= 0.0 {
        return None;
    }
    Some(super::geometry::fill::RoundedRect {
        left: l,
        top: t,
        right: r,
        bottom: b,
        ry: radius * transform.d.abs(),
    })
}

pub(crate) fn invert(t: Transform) -> Option<Transform> {
    let det = t.a * t.d - t.b * t.c;
    if det.abs() < 1e-9 {
        return None;
    }
    let inv_det = 1.0 / det;
    let a = t.d * inv_det;
    let b = -t.b * inv_det;
    let c = -t.c * inv_det;
    let d = t.a * inv_det;
    let tx = -(a * t.tx + c * t.ty);
    let ty = -(b * t.tx + d * t.ty);
    Some(Transform { a, b, c, d, tx, ty })
}

// Test-only record of the last offscreen buffer size a `PushLayer` asked
// `TargetPool::acquire` for — the only way to observe, from outside this
// module, whether a filtered layer's margin was applied once or twice. A
// pixel diff cannot see it: a box blur's kernel has finite support, so
// pixels within the correct margin come out identical whether the
// offscreen buffer is padded further beyond that margin or not — see
// `blur_bounds_are_expanded_exactly_once` below, which found that out the
// hard way before landing on this instead.
#[cfg(test)]
thread_local! {
    static LAST_LAYER_TARGET_SIZE: std::cell::Cell<Option<(u32, u32)>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Canvas, Paint};
    use vieww_foundation::{BlendMode, ImageFilter, Path};

    #[test]
    fn neighbouring_damage_is_one_replay_and_far_corners_stay_two() {
        // A scrolled panel: cards stacked with 2 px gaps.
        let cards: Vec<Rect> = (0..11)
            .map(|i| {
                Rect::new(
                    353.0,
                    119.0 + 54.0 * i as f32,
                    1105.0,
                    171.0 + 54.0 * i as f32,
                )
            })
            .collect();
        let merged = coalesce_for_replay(cards.clone());
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0], cards.iter().fold(cards[0], |a, b| a.union(*b)));
        // A caret blinking top left and a spinner bottom right: merging would
        // repaint the whole window for two small changes.
        let apart = coalesce_for_replay(vec![
            Rect::new(10.0, 10.0, 20.0, 30.0),
            Rect::new(1200.0, 760.0, 1230.0, 790.0),
        ]);
        assert_eq!(apart.len(), 2);
        assert!(coalesce_for_replay(Vec::new()).is_empty());
    }

    /// **The covered promise's whole licence to exist**: a shadow recorded as
    /// covered, behind an opaque card face, draws the frame the uncovered
    /// shadow draws — pixel for pixel, by byte comparison — because the pixels
    /// the skip does not blend are pixels the opaque fill replaces at full
    /// coverage anyway. Swept over a background (so the shadow blends over
    /// something), an offset shadow (so the fringe peeks out on one side), and
    /// a sub-pixel-placed card, because the skip bands are carved in whole
    /// device pixels.
    #[test]
    fn a_covered_shadow_is_the_frame_an_uncovered_one_draws() {
        use vieww_foundation::{Offset, Shadow};
        for (bg, card, offset, blur) in [
            (
                Color::WHITE,
                Color::rgb(250, 251, 253),
                Offset::new(0.0, 3.0),
                8.0,
            ),
            (
                Color::rgb(30, 34, 40),
                Color::WHITE,
                Offset::new(0.0, 0.0),
                12.0,
            ),
            (
                Color::WHITE,
                Color::rgb(64, 180, 150),
                Offset::new(2.5, 5.0),
                4.0,
            ),
        ] {
            let rect = Rect::new(37.25, 51.5, 310.75, 214.25);
            let shadow = Shadow::new(Color::rgba(20, 26, 38, 70), offset, blur);
            let build = |covered: bool| {
                let mut scene = Scene::new();
                scene.fill_rect(Rect::new(0.0, 0.0, 400.0, 300.0), bg.into());
                if covered {
                    scene.draw_shadow_under(rect, 14.0, shadow);
                } else {
                    scene.draw_shadow(rect, 14.0, shadow);
                }
                scene.fill_path(&Path::rounded_rect(rect, 14.0), Paint::solid(card));
                scene
            };
            let mut renderer = NativeRenderer::new();
            let (plain, _) = renderer
                .render_to_pixels(&build(false), 400, 300, Color::WHITE)
                .expect("render");
            let (covered, _) = renderer
                .render_to_pixels(&build(true), 400, 300, Color::WHITE)
                .expect("render");
            let (a, b) = (plain.data(), covered.data());
            assert_eq!(a.len(), b.len());
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                assert_eq!(
                    x, y,
                    "covered and uncovered differ at byte {i} for card {card:?} \
                     offset {offset:?} blur {blur}"
                );
            }
        }
    }

    /// A shadow honours a plain **rectangular** clip. Such a clip carries no
    /// mask, so before this was checked a card scrolled out of its list
    /// viewport still painted its whole shadow over whatever sat above the
    /// list (market-watch's header). Covered or not, nothing may land
    /// outside the clip.
    #[test]
    fn a_shadow_outside_its_rect_clip_draws_nothing() {
        use vieww_foundation::{Offset, Shadow};
        let shadow = Shadow::new(Color::rgba(20, 26, 38, 70), Offset::new(0.0, 3.0), 8.0);
        for covered in [false, true] {
            let mut scene = Scene::new();
            scene.fill_rect(Rect::new(0.0, 0.0, 400.0, 300.0), Color::WHITE.into());
            scene.save();
            scene.clip_rect(Rect::new(0.0, 160.4, 400.0, 300.0));
            let rect = Rect::new(20.0, 5.4, 380.0, 75.4); // wholly above the clip
            if covered {
                scene.draw_shadow_under(rect, 14.0, shadow);
            } else {
                scene.draw_shadow(rect, 14.0, shadow);
            }
            scene.fill_path(&Path::rounded_rect(rect, 14.0), Paint::solid(Color::WHITE));
            scene.restore();
            let (px, _) = NativeRenderer::new()
                .render_to_pixels(&scene, 400, 300, Color::WHITE)
                .expect("render");
            assert!(
                px.data().iter().all(|&b| b == 255),
                "a clipped-out shadow (covered: {covered}) leaked onto the frame"
            );
        }
    }

    /// The covered promise along a **clip edge**: a card half out of its
    /// viewport has a face whose coverage drops below one in the edge row,
    /// so the shadow beneath must still be blended there. Covered and
    /// uncovered draw the same bytes with the clip cutting through the card
    /// at a fractional row — the case market-watch's bottom row hits.
    #[test]
    fn a_covered_shadow_cut_by_its_clip_is_still_the_uncovered_frame() {
        use vieww_foundation::{Offset, Shadow};
        let rect = Rect::new(37.25, 51.5, 310.75, 214.25);
        let shadow = Shadow::new(Color::rgba(20, 26, 38, 70), Offset::new(0.0, 3.0), 8.0);
        for clip in [
            Rect::new(0.0, 0.0, 400.0, 130.4),
            Rect::new(0.0, 100.6, 400.0, 300.0),
            Rect::new(150.3, 0.0, 400.0, 300.0),
        ] {
            let build = |covered: bool| {
                let mut scene = Scene::new();
                scene.fill_rect(
                    Rect::new(0.0, 0.0, 400.0, 300.0),
                    Color::rgb(243, 245, 249).into(),
                );
                scene.save();
                scene.clip_rect(clip);
                if covered {
                    scene.draw_shadow_under(rect, 14.0, shadow);
                } else {
                    scene.draw_shadow(rect, 14.0, shadow);
                }
                scene.fill_path(&Path::rounded_rect(rect, 14.0), Paint::solid(Color::WHITE));
                scene.restore();
                scene
            };
            let mut renderer = NativeRenderer::new();
            let (plain, _) = renderer
                .render_to_pixels(&build(false), 400, 300, Color::WHITE)
                .expect("render");
            let (covered, _) = renderer
                .render_to_pixels(&build(true), 400, 300, Color::WHITE)
                .expect("render");
            assert!(
                plain.data() == covered.data(),
                "covered differs from uncovered under clip {clip:?}"
            );
        }
    }

    /// A covered shadow under a **translucent** face is nobody's promise: the
    /// recorder of such a scene must not claim coverage, and this test holds
    /// the line — the translucent scene drawn through `draw_shadow_under`
    /// anyway is *wrong*, and the framework's own decoration never records it.
    #[test]
    fn an_uncovered_shadow_under_a_translucent_face_is_the_truth() {
        use vieww_foundation::{Offset, Shadow};
        let rect = Rect::new(37.0, 51.0, 310.0, 214.0);
        let shadow = Shadow::new(Color::rgba(20, 26, 38, 70), Offset::new(0.0, 3.0), 8.0);
        let build = |under: bool| {
            let mut scene = Scene::new();
            scene.fill_rect(Rect::new(0.0, 0.0, 400.0, 300.0), Color::WHITE.into());
            if under {
                scene.draw_shadow_under(rect, 14.0, shadow);
            } else {
                scene.draw_shadow(rect, 14.0, shadow);
            }
            scene.fill_path(
                &Path::rounded_rect(rect, 14.0),
                Paint::solid(Color::rgba(255, 255, 255, 128)),
            );
            scene
        };
        let mut renderer = NativeRenderer::new();
        let (plain, _) = renderer
            .render_to_pixels(&build(false), 400, 300, Color::WHITE)
            .expect("render");
        let (under, _) = renderer
            .render_to_pixels(&build(true), 400, 300, Color::WHITE)
            .expect("render");
        // The two differ — the covered one has holes under the translucent
        // card — which is exactly why `RenderDecoratedBox` only claims
        // coverage for an opaque face. The oracle is that the difference
        // exists (the skip is real work being skipped) and lives inside the
        // card's interior, where the promise would have applied.
        let (a, b) = (plain.data(), under.data());
        let mut differing = 0usize;
        let mut outside = 0usize;
        for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
            if x != y {
                differing += 1;
                let px = i / 4;
                // `usize as f32` is a precision loss, not a truncation — the
                // expectation named the wrong lint and was unfulfilled.
                #[expect(clippy::cast_precision_loss, reason = "a pixel index")]
                let (dx, dy) = ((px % 400) as f32, (px / 400) as f32);
                let inside = dx >= 38.0 && dy >= 52.0 && dx < 310.0 && dy < 214.0;
                if !inside {
                    outside += 1;
                }
            }
        }
        assert!(differing > 1000, "the skip must actually skip something");
        assert_eq!(outside, 0, "the fringe outside the card must not differ");
    }

    /// A window-sized shadow and a small one, frame after frame, on a large
    /// (high-density) surface: both stay cached. With a fixed budget smaller
    /// than the big patch, each evicted the other and every frame missed.
    #[test]
    fn a_window_sized_shadow_does_not_thrash_the_cache() {
        use vieww_foundation::{Offset, Shadow};
        let mut scene = Scene::new();
        scene.draw_shadow(
            Rect::new(200.0, 100.0, 2360.0, 1500.0),
            16.0,
            Shadow::new(Color::rgba(0, 0, 0, 90), Offset::new(0.0, 40.0), 120.0),
        );
        scene.fill_rect(Rect::new(200.0, 100.0, 2360.0, 1500.0), Color::WHITE.into());
        scene.draw_shadow(
            Rect::new(300.0, 300.0, 700.0, 400.0),
            8.0,
            Shadow::new(Color::rgba(0, 0, 0, 40), Offset::new(0.0, 12.0), 40.0),
        );
        let mut renderer = NativeRenderer::new();
        for _ in 0..3 {
            renderer
                .render_in_place(&scene, 2560, 1600, Color::WHITE)
                .expect("render");
        }
        let (hits, misses) = renderer.shadow_cache_stats();
        assert_eq!(
            (hits, misses),
            (4, 2),
            "two misses on the first frame, then hits"
        );
    }

    /// The retained repaint of many neighbouring regions draws the same
    /// pixels as a full frame.
    #[test]
    fn coalesced_retained_repaint_matches_a_full_frame() {
        let mut before = Scene::new();
        let mut after = Scene::new();
        for i in 0..8u8 {
            let y = 10.0 + 20.0 * f32::from(i);
            before.fill_rect(
                Rect::new(10.0, y, 150.0, y + 18.0),
                Color::rgb(30 * i, 90, 160).into(),
            );
            after.fill_rect(
                Rect::new(10.0, y + 3.0, 150.0, y + 21.0),
                Color::rgb(30 * i, 90, 160).into(),
            );
        }
        let mut damage = Damage::new(Rect::new(0.0, 0.0, 200.0, 200.0));
        for i in 0..8 {
            let y = 10.0 + 20.0 * i as f32;
            damage.add(Rect::new(10.0, y, 150.0, y + 21.0));
        }
        let mut retained = NativeRenderer::new();
        retained
            .render_in_place(&before, 200, 200, Color::WHITE)
            .unwrap();
        retained
            .render_retained_in_place(&after, &damage, 200, 200, Color::WHITE)
            .unwrap();
        let mut full = NativeRenderer::new();
        full.render_in_place(&after, 200, 200, Color::WHITE)
            .unwrap();
        assert!(retained.last_frame() == full.last_frame());
    }

    /// A clip costs a bounded amount of mask, not a mask per command.
    ///
    /// # The bug this exists to keep dead
    ///
    /// Every command carries a clone of the `Canvas` clip state in force when
    /// it was recorded, and resolving that clip means rasterising its shapes
    /// into a coverage mask. Resolving it per command therefore cost
    /// `commands × clip area` — and a clip's area is the *panel's*, not the
    /// glyph's, so a rounded panel charged every piece of text inside it a
    /// full-panel rounded-rectangle rasterisation.
    ///
    /// Measured on a 1366x679 surface before the cache: 1600 unclipped
    /// commands rendered in 24 ms, and the same 1600 under one window-sized
    /// rounded clip took **15.7 seconds**. Not a slow frame — a hung window,
    /// and every queued repaint behind it another one. Damage-region
    /// rendering would have divided that number rather than fixed it.
    ///
    /// The assertion is on how many masks were *built* rather than on elapsed
    /// time, because a timing threshold on a shared runner is a flaky test and
    /// the thing that actually went wrong is how many times the mask was
    /// derived. It is not "one": masks are built per tile-aligned region (see
    /// `clip.rs`'s `TILE`), so a clip spanning many tiles legitimately builds
    /// several small ones. What must never come back is the number scaling
    /// with the *command count*.
    #[test]
    fn a_clip_costs_a_bounded_number_of_masks_not_one_per_command() {
        const COMMANDS: usize = 400;

        let mut scene = Scene::new();
        scene.save();
        scene.clip_rrect(Rect::new(0.0, 0.0, 600.0, 400.0), 12.0);
        for i in 0..COMMANDS {
            let x = (i % 20) as f32 * 30.0;
            let y = (i / 20) as f32 * 20.0;
            scene.fill_rect(
                Rect::new(x, y, x + 28.0, y + 18.0),
                Color::rgb(20, 120, 220).into(),
            );
        }
        scene.restore();

        let mut renderer = NativeRenderer::new();
        renderer
            .render_to_pixels(&scene, 600, 400, Color::WHITE)
            .expect("render");

        let (hits, misses) = renderer.clips.stats();
        assert!(
            misses * 4 < COMMANDS,
            "a clip should cost a bounded number of tile masks, not one per \
             command: {misses} masks for {COMMANDS} commands"
        );
        assert!(
            hits > misses,
            "most commands should reuse a mask a neighbour already built: \
             {hits} hits against {misses} misses"
        );
    }

    /// Doubling the commands inside one clip must not double the masks.
    ///
    /// The sharper half of the invariant above: a bound that happens to hold
    /// at one command count could still be linear in it. Two scenes over the
    /// same clip, one twice as dense as the other, must build the same masks —
    /// the mask count follows the *area* the clip covers, never the number of
    /// things drawn under it.
    #[test]
    fn twice_the_commands_under_one_clip_build_the_same_masks() {
        fn masks_for(step: f32) -> usize {
            let mut scene = Scene::new();
            scene.save();
            scene.clip_rrect(Rect::new(0.0, 0.0, 600.0, 400.0), 12.0);
            let mut y = 0.0;
            while y < 400.0 {
                let mut x = 0.0;
                while x < 600.0 {
                    scene.fill_rect(
                        Rect::new(x, y, x + step - 2.0, y + step - 2.0),
                        Color::rgb(20, 120, 220).into(),
                    );
                    x += step;
                }
                y += step;
            }
            let mut renderer = NativeRenderer::new();
            renderer
                .render_to_pixels(&scene, 600, 400, Color::WHITE)
                .expect("render");
            renderer.clips.stats().1
        }

        let coarse = masks_for(40.0);
        let fine = masks_for(20.0);
        assert_eq!(
            coarse, fine,
            "four times as many commands over the same clip built {fine} masks \
             against {coarse} — the mask count is following the command count"
        );
    }

    /// The cached mask must produce the *same pixels* the uncached one did.
    ///
    /// A cache keyed on the wrong thing is worse than no cache: it is fast
    /// and wrong, and a clip that quietly resolves to a neighbour's mask is
    /// exactly the kind of fault that reads as a layout bug for a week. Two
    /// different rounded clips over identical content, rendered in one scene,
    /// must each cut their own shape.
    #[test]
    fn two_different_clips_in_one_scene_do_not_share_a_mask() {
        let mut scene = Scene::new();
        // Left: a rounded clip. Right: a rounded clip of a different radius,
        // so a cache keyed only on bounds — or on nothing — would show it.
        scene.save();
        scene.clip_rrect(Rect::new(0.0, 0.0, 100.0, 100.0), 40.0);
        scene.fill_rect(Rect::new(0.0, 0.0, 100.0, 100.0), Color::RED.into());
        scene.restore();
        scene.save();
        scene.clip_rrect(Rect::new(100.0, 0.0, 200.0, 100.0), 0.5);
        scene.fill_rect(Rect::new(100.0, 0.0, 200.0, 100.0), Color::RED.into());
        scene.restore();

        let mut renderer = NativeRenderer::new();
        let (pixels, _) = renderer
            .render_to_pixels(&scene, 200, 100, Color::WHITE)
            .expect("render");
        let data = pixels.data();
        let red_at =
            |x: usize, y: usize| data[(y * 200 + x) * 4] > 200 && data[(y * 200 + x) * 4 + 1] < 80;

        // The heavily rounded clip's corner is cut away...
        assert!(!red_at(2, 2), "the r=40 clip should not ink its own corner");
        // ...and the barely-rounded one's corner is not.
        assert!(red_at(102, 2), "the r=0.5 clip should ink its corner");
    }

    /// A filtered layer's offscreen target should be exactly the content
    /// bounds grown by the filter's reach once — not the content bounds
    /// grown by the reach, then grown by the reach again.
    ///
    /// `Scene::pop_layer` already replaces a filtered `PushLayer`'s declared
    /// bounds with `contents.inflate(reach)` (see its own doc comment), so a
    /// renderer that also inflates by `reach` when it *reads* that command
    /// back double-counts the margin. Regression test for exactly that: a
    /// 50x20 fill, blurred with sigma 5.0 (`reach` = `(5.0 * 3.0).ceil()` =
    /// 15.0), on a surface large enough that nothing clamps the layer —
    /// the acquired target must be exactly `50 + 2*15` by `20 + 2*15`.
    #[test]
    fn blur_bounds_are_expanded_exactly_once() {
        LAST_LAYER_TARGET_SIZE.with(|cell| cell.set(None));

        let content = Rect::new(100.0, 100.0, 150.0, 120.0); // 50 wide, 20 tall
        let sigma = 5.0f32;
        let mut scene = Scene::new();
        scene.push_filtered_layer(content, 1.0, BlendMode::Normal, ImageFilter::blur(sigma));
        scene.fill_path(&Path::rect(content), Color::WHITE.into());
        scene.pop_layer();

        let mut renderer = NativeRenderer::new();
        renderer
            .render_to_pixels(&scene, 400, 400, Color::TRANSPARENT)
            .expect("render");

        let reach = ImageFilter::blur(sigma).bounds_expansion();
        assert_eq!(reach, 15.0, "test assumes a round-number reach");
        let expected = (
            (content.width() + 2.0 * reach).round() as u32,
            (content.height() + 2.0 * reach).round() as u32,
        );
        let got = LAST_LAYER_TARGET_SIZE
            .with(std::cell::Cell::get)
            .expect("PushLayer ran");
        assert_eq!(
            got, expected,
            "offscreen target should be grown by the blur's reach exactly once, not twice"
        );
    }

    /// The open-subpath census: a fill whose path carries one open subpath
    /// is counted, and still renders (the fill closes it along the chord —
    /// the *silence* in the count is the symptom, not a rasterization
    /// failure).
    #[test]
    fn an_open_subpath_fill_is_counted_and_chord_closed() {
        // Three closed petals and one missing its `close()`.
        let mut path = Path::new();
        for i in 0..4 {
            let x = i as f32 * 30.0;
            path.move_to(vieww_foundation::Offset::new(x + 10.0, 10.0));
            path.line_to(vieww_foundation::Offset::new(x + 20.0, 50.0));
            path.line_to(vieww_foundation::Offset::new(x, 50.0));
            if i < 3 {
                path.close();
            }
        }
        let mut scene = Scene::new();
        scene.fill_path(&path, Color::WHITE.into());

        let mut renderer = NativeRenderer::new();
        let (pixels, report) = renderer
            .render_to_pixels(&scene, 130, 60, Color::TRANSPARENT)
            .expect("render");

        assert_eq!(report.shapes, 1, "one fill command");
        assert_eq!(
            report.open_subpath_fills, 1,
            "the fourth petal is the open one, and the count says so"
        );
        // The chord through the open petal's endpoints is a horizontal line
        // at y = 50 — inside it, the fill still landed.
        assert_eq!(
            pixels.pixel(100, 30),
            Color::WHITE,
            "the open petal renders closed along the chord, not empty"
        );
    }

    /// U-18, the measurement that justified the policy — and it is worse
    /// than the entry recorded.
    ///
    /// The probe plate measured its hairline ladder inside a busy frame and
    /// found four sub-pixel widths landing on one shared ink value of
    /// 26/255. On a bare axis-aligned stroke the collapse is not to a floor
    /// but to **nothing**: 0.25 px reads 64/255 and 0.12, 0.06 and 0.03 all
    /// read exactly 0. The plate's 26 was neighbouring ink, not the
    /// stroke's. "Sub-proportional below half a pixel" understated it;
    /// below about an eighth of a pixel the stroke is simply absent.
    #[test]
    fn sub_pixel_strokes_vanish_entirely_without_a_floor() {
        assert_eq!(
            brightest_stroke_ink(0.12, None),
            0,
            "a 0.12px stroke draws nothing at all"
        );
        assert_eq!(brightest_stroke_ink(0.06, None), 0);
        assert_eq!(brightest_stroke_ink(0.03, None), 0);
        // and with the floor on, every one of them is visible
        for w in [0.12_f32, 0.06, 0.03] {
            assert!(
                brightest_stroke_ink(w, Some(1.0)) > 0,
                "the floor must make a {w}px stroke visible"
            );
        }
    }

    /// And with the floor on, they separate again: each rung is drawn one
    /// pixel wide and dimmed by its own width, so the ladder counts.
    #[test]
    fn the_hairline_floor_separates_the_rungs_it_was_asked_to_separate() {
        let with: Vec<u8> = [0.25_f32, 0.12, 0.06]
            .iter()
            .map(|&w| brightest_stroke_ink(w, Some(1.0)))
            .collect();
        assert!(
            with[0] > with[1] && with[1] > with[2],
            "the floor should make thinner strokes measurably dimmer, got {with:?}"
        );
        // and it is a floor, not a multiplier: a stroke already wider than
        // the floor is untouched.
        assert_eq!(
            brightest_stroke_ink(3.0, Some(1.0)),
            brightest_stroke_ink(3.0, None),
            "a stroke above the floor must render identically with it on"
        );
    }

    /// The brightest pixel of a horizontal stroke of `width`, rendered with
    /// or without a hairline floor.
    fn brightest_stroke_ink(width: f32, floor: Option<f32>) -> u8 {
        let mut path = Path::new();
        path.move_to(vieww_foundation::Offset::new(4.0, 16.0));
        path.line_to(vieww_foundation::Offset::new(60.0, 16.0));
        let mut scene = Scene::new();
        scene.stroke_path(&path, crate::Stroke::new(width), Color::WHITE.into());
        let mut renderer = NativeRenderer::new();
        if let Some(px) = floor {
            renderer.hairline_floor(px);
        }
        let (pixels, _) = renderer
            .render_to_pixels(&scene, 64, 32, Color::BLACK)
            .expect("render");
        pixels.data().chunks(4).map(|p| p[0]).max().unwrap_or(0)
    }

    /// A guard set above the frame's filtered-layer count stays quiet and
    /// changes nothing — it is a ceiling, not a quota.
    /// The kind profile is off unless asked for, and on it puts the time
    /// where the work was: a frame of one big blurred layer spends its time
    /// in the layer's composite (the blur runs at `PopLayer`), and its kinds
    /// add up to no more than the walk took.
    #[test]
    fn raster_time_by_kind_is_opt_in_and_lands_on_the_kind_that_did_the_work() {
        let content = Rect::new(0.0, 0.0, 400.0, 400.0);
        let mut scene = Scene::new();
        scene.push_filtered_layer(content, 1.0, BlendMode::Normal, ImageFilter::blur(12.0));
        scene.fill_path(&Path::rect(content), Color::WHITE.into());
        scene.pop_layer();

        let mut renderer = NativeRenderer::new();
        renderer
            .render_in_place(&scene, 400, 400, Color::TRANSPARENT)
            .expect("render");
        assert_eq!(renderer.last_kind_times(), None, "off by default");

        renderer.profile_kinds(true);
        let started = std::time::Instant::now();
        renderer
            .render_in_place(&scene, 400, 400, Color::TRANSPARENT)
            .expect("render");
        let walk = started.elapsed();
        let kinds = renderer.last_kind_times().expect("on");
        assert!(kinds.composite > Duration::ZERO, "{kinds:?}");
        assert!(kinds.paths > Duration::ZERO, "{kinds:?}");
        // The ordering is a property of the optimised build. Under coverage
        // instrumentation (LLVM_PROFILE_FILE is how an instrumented binary
        // finds where to write) the scalar path filler slows far more than
        // the SIMD blur, and on CI the fill came out 33 ms to the
        // composite's 21 ms - the test failing aborted the whole coverage
        // run. The attribution checks above and below still hold there.
        //
        // The ordering is also a timing claim, and one frame of it is at the
        // mercy of the scheduler: in CI, with the rest of the suite running
        // alongside, a preempted 400x400 rect fill once read 2.2 ms against
        // the blur's 1.4 ms. The best of a few frames is what the claim is
        // about.
        if std::env::var_os("LLVM_PROFILE_FILE").is_none() {
            let (mut paths, mut composite) = (kinds.paths, kinds.composite);
            for _ in 0..7 {
                renderer
                    .render_in_place(&scene, 400, 400, Color::TRANSPARENT)
                    .expect("render");
                let again = renderer.last_kind_times().expect("on");
                paths = paths.min(again.paths);
                composite = composite.min(again.composite);
            }
            assert!(
                composite > paths,
                "the blur is the work: best paths {paths:?}, best composite {composite:?}"
            );
        }
        assert_eq!(kinds.text, Duration::ZERO);
        assert!(kinds.total() <= walk, "{kinds:?} against {walk:?}");

        // A second frame starts from zero rather than accumulating.
        renderer
            .render_in_place(&Scene::new(), 400, 400, Color::TRANSPARENT)
            .expect("render");
        assert_eq!(renderer.last_kind_times(), Some(RasterKindTimes::default()));
    }

    #[test]
    fn a_guard_above_the_filtered_layer_count_stays_quiet() {
        let content = Rect::new(10.0, 10.0, 60.0, 40.0);
        let mut scene = Scene::new();
        scene.push_filtered_layer(content, 1.0, BlendMode::Normal, ImageFilter::blur(2.0));
        scene.fill_path(&Path::rect(content), Color::WHITE.into());
        scene.pop_layer();

        let mut renderer = NativeRenderer::new();
        renderer.guard_filtered_layers_below(4);
        let (_, report) = renderer
            .render_to_pixels(&scene, 100, 100, Color::TRANSPARENT)
            .expect("render");
        assert_eq!(report.filtered_layers, 1);
    }

    /// The guard's whole point: a frame that pushes more blurred layers than
    /// the ceiling fails *named*, at the seam where the number is known —
    /// not as a frame-rate regression nobody can attribute. Debug builds
    /// only; the assertion is a `debug_assert`.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "filtered layers, above the guarded")]
    fn the_filtered_layer_guard_fires_above_its_limit() {
        let one = Rect::new(10.0, 10.0, 30.0, 20.0);
        let two = Rect::new(60.0, 10.0, 30.0, 20.0);
        let mut scene = Scene::new();
        // Two separate blurred layers — the "one per shaft" shape U-06
        // describes, priced twice.
        scene.push_filtered_layer(one, 1.0, BlendMode::Normal, ImageFilter::blur(2.0));
        scene.fill_path(&Path::rect(one), Color::WHITE.into());
        scene.pop_layer();
        scene.push_filtered_layer(two, 1.0, BlendMode::Normal, ImageFilter::blur(2.0));
        scene.fill_path(&Path::rect(two), Color::WHITE.into());
        scene.pop_layer();

        let mut renderer = NativeRenderer::new();
        renderer.guard_filtered_layers_below(1);
        let _ = renderer.render_to_pixels(&scene, 100, 100, Color::TRANSPARENT);
    }

    /// Identity colour matrix — `is_noop()` is still `false` (it checks
    /// `color_matrix.is_none()`, not "is the matrix a no-op"), so a real
    /// `PushLayer { filter, .. }` with `backdrop: true` is recorded and this
    /// renderer runs the whole backdrop path, but the pixels it produces are
    /// mathematically untouched — which turns "did this copy the real
    /// destination pixels" into a plain equality check instead of a fuzzy
    /// one.
    const IDENTITY_MATRIX: vieww_foundation::ColorMatrix = [
        1.0, 0.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 0.0, 1.0, 0.0,
    ];

    /// Proves `ImageFilter::backdrop` samples the *real, position-correct*
    /// destination pixels rather than degrading to a flat wash — the
    /// behaviour `vieww-effects::BackdropBlur` used to have before this
    /// feature existed (see that crate's `widgets.rs` module docs).
    ///
    /// Commands are built by hand via [`Scene::commands_mut`] rather than
    /// through the [`Canvas`] trait: that lets this test place a `PushLayer`
    /// with an exact, unexpanded `bounds` straddling a hard colour edge in
    /// the background, and know precisely what the sampled backdrop should
    /// look like at every pixel, without `Canvas::pop_layer`'s
    /// contents-replacement or empty-layer pruning (documented on
    /// `Scene::pop_layer`) rewriting the bounds this test depends on.
    #[test]
    fn a_backdrop_layer_samples_real_destination_pixels_not_a_flat_stand_in() {
        let red = Color::rgba(255, 0, 0, 255);
        let blue = Color::rgba(0, 0, 255, 255);
        let green = Color::rgba(0, 255, 0, 255);

        let mut scene = Scene::new();
        let commands = scene.commands_mut();
        // Background: a hard vertical edge at x = 100 across the whole 200x100
        // surface.
        commands.push(Command::FillRect {
            rect: Rect::new(0.0, 0.0, 100.0, 100.0),
            paint: red.into(),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        commands.push(Command::FillRect {
            rect: Rect::new(100.0, 0.0, 200.0, 100.0),
            paint: blue.into(),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        // A backdrop layer straddling the edge, with no blur — an identity
        // colour matrix so the sampled backdrop should come out byte-for-byte
        // unchanged.
        commands.push(Command::PushLayer {
            bounds: Rect::new(80.0, 20.0, 120.0, 80.0),
            alpha: 1.0,
            blend: BlendMode::Normal,
            clip: Clip::NONE,
            filter: ImageFilter {
                blur_sigma: 0.0,
                blur_angle: None,
                color_matrix: Some(IDENTITY_MATRIX),
                backdrop: true,
            },
        });
        // Sharp content painted *after* the backdrop is sampled — this must
        // land on top untouched, not get folded into the (no-op, here, but
        // this is what the ordering guarantees in general) filter.
        commands.push(Command::FillRect {
            rect: Rect::new(110.0, 70.0, 120.0, 80.0),
            paint: green.into(),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        commands.push(Command::PopLayer);

        let mut renderer = NativeRenderer::new();
        let (pixels, report) = renderer
            .render_to_pixels(&scene, 200, 100, Color::TRANSPARENT)
            .expect("render");

        assert_eq!(
            report.filtered_layers, 1,
            "the backdrop path should have run exactly once"
        );

        // Inside the layer, on the red side, away from the child: must be the
        // *real* background colour sampled from underneath, not transparent,
        // not black, not some placeholder tint.
        assert_eq!(pixels.pixel(85, 30), red, "backdrop sample on the red side");
        // Inside the layer, on the blue side: proves the sample is
        // position-correct across the edge, not e.g. reading everything from
        // one corner.
        assert_eq!(
            pixels.pixel(115, 30),
            blue,
            "backdrop sample on the blue side"
        );
        // The child painted after the backdrop was captured: sharp, on top.
        assert_eq!(
            pixels.pixel(115, 75),
            green,
            "foreground content stays on top of the sampled backdrop"
        );
        // Outside the layer entirely: the background must be exactly as
        // painted, untouched by the filter.
        assert_eq!(
            pixels.pixel(10, 10),
            red,
            "background outside the layer is untouched (red side)"
        );
        assert_eq!(
            pixels.pixel(190, 10),
            blue,
            "background outside the layer is untouched (blue side)"
        );
    }

    /// Proves the backdrop path runs a *real* blur over the sampled
    /// destination — not a flat tint standing in for one — and that the
    /// blur is confined to the backdrop, never reaching the foreground
    /// content this layer paints on top of it.
    #[test]
    fn a_backdrop_blur_genuinely_blurs_the_background_but_not_the_foreground() {
        let red = Color::rgba(255, 0, 0, 255);
        let blue = Color::rgba(0, 0, 255, 255);
        let green = Color::rgba(0, 255, 0, 255);
        let sigma = 5.0f32;
        let reach = ImageFilter::backdrop_blur(sigma).bounds_expansion();
        assert_eq!(reach, 15.0, "test assumes a round-number reach");

        let mut scene = Scene::new();
        let commands = scene.commands_mut();
        commands.push(Command::FillRect {
            rect: Rect::new(0.0, 0.0, 100.0, 100.0),
            paint: red.into(),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        commands.push(Command::FillRect {
            rect: Rect::new(100.0, 0.0, 200.0, 100.0),
            paint: blue.into(),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        // The whole surface, so every sample point below has plenty of margin
        // (well over `reach`) from both the colour edge and the target's own
        // border.
        commands.push(Command::PushLayer {
            bounds: Rect::new(0.0, 0.0, 200.0, 100.0),
            alpha: 1.0,
            blend: BlendMode::Normal,
            clip: Clip::NONE,
            filter: ImageFilter::backdrop_blur(sigma),
        });
        commands.push(Command::FillRect {
            rect: Rect::new(180.0, 80.0, 195.0, 95.0),
            paint: green.into(),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        commands.push(Command::PopLayer);

        let mut renderer = NativeRenderer::new();
        let (pixels, report) = renderer
            .render_to_pixels(&scene, 200, 100, Color::TRANSPARENT)
            .expect("render");

        assert_eq!(report.filtered_layers, 1);

        // Deep inside a uniform region, far outside the blur's reach from
        // both the colour edge and the layer's own border: a box blur has
        // finite support, so this must come back exactly as painted.
        assert_eq!(
            pixels.pixel(30, 50),
            red,
            "well outside blur reach, still exactly the background red"
        );
        assert_eq!(
            pixels.pixel(170, 50),
            blue,
            "well outside blur reach, still exactly the background blue"
        );

        // Right on the colour edge: real sampled data, genuinely blurred,
        // must be a mix of both neighbours — neither pure colour, and
        // nothing close to the old flat-tint degradation (which would not
        // vary with position at all).
        let at_edge = pixels.pixel(100, 50);
        assert_ne!(at_edge, red, "the edge sample must not be untouched red");
        assert_ne!(at_edge, blue, "the edge sample must not be untouched blue");
        assert!(
            at_edge.r > 0,
            "a real blur of red-then-blue leaves red in the mix at the edge"
        );
        assert!(
            at_edge.b > 0,
            "a real blur of red-then-blue leaves blue in the mix at the edge"
        );

        // The child painted after the backdrop blur ran: sharp, not blurred
        // into the background it sits over.
        assert_eq!(
            pixels.pixel(187, 87),
            green,
            "foreground content is not blurred along with the backdrop"
        );
    }

    /// A backdrop-filtered layer must not touch anything outside its own
    /// bounds — not even the blur's nominal reach. The region the layer
    /// snapshots, blurs and composites back is its declared box; a
    /// blur-spreading margin belongs to *plain* filters, whose own ink has
    /// somewhere to spread to. Applied to a backdrop layer, that margin
    /// samples the **neighbours'** paint and composites the blurred copy over
    /// it, which is how vavlt's outcome screen lost the right 36 px of the
    /// solid white `Done` button to the Glass `Restore` button's backdrop
    /// blur: the chip's edge came back as a 3σ ramp and read as a smear
    /// bleeding under the frosted button. This is the renderer-side pin of
    /// `Scene`'s `a_backdrop_layers_region_is_its_declared_bounds_not_grown_by_reach`.
    ///
    /// Built through the `Canvas` trait (unlike the two tests above) so the
    /// bounds the renderer reads have passed through `push_filtered_layer`'s
    /// growth decision — this is the path the widget tree actually takes.
    #[test]
    fn a_backdrop_layer_leaves_the_paint_beside_it_alone() {
        let white = Color::rgba(255, 255, 255, 255);
        let bg = Color::rgba(14, 15, 17, 255);
        let sigma = 12.0_f32;

        // A 200×60 surface at the dark window colour, with an opaque white
        // "button" filling x = 20..110 — the neighbour the layer must not
        // touch. The backdrop layer ("the glass panel") sits at x = 120..190,
        // a 10 px gutter away, and paints only a translucent chip of its own.
        let mut scene = Scene::new();
        scene.fill_rect(Rect::new(0.0, 0.0, 200.0, 60.0), bg.into());
        scene.fill_rect(Rect::new(20.0, 2.0, 110.0, 58.0), white.into());
        scene.push_filtered_layer(
            Rect::new(120.0, 2.0, 190.0, 58.0),
            1.0,
            BlendMode::Normal,
            ImageFilter::backdrop_blur(sigma),
        );
        scene.fill_rect(
            Rect::new(120.0, 2.0, 190.0, 58.0),
            Color::rgba(45, 46, 48, 200).into(),
        );
        scene.pop_layer();

        let mut renderer = NativeRenderer::new();
        let (pixels, report) = renderer
            .render_to_pixels(&scene, 200, 60, Color::TRANSPARENT)
            .expect("render");
        assert_eq!(report.filtered_layers, 1, "the backdrop path ran");

        // The neighbour's right edge: exactly white at the last column of the
        // chip and every column of the gutter — with the old reach-grown
        // region this came back as a Gaussian ramp from 110 down to ~140.
        assert_eq!(
            pixels.pixel(109, 30),
            white,
            "the last column of the neighbour's edge is uneroded"
        );
        // The gutter between the two, where the old glow smeared white
        // through the neighbour's blur: exactly the background.
        for x in [112, 115, 118] {
            assert_eq!(
                pixels.pixel(x, 30),
                bg,
                "the gutter at x = {x} is the background, not a blurred halo"
            );
        }
        // The layer's own interior: the translucent chip over the blurred
        // flat backdrop — the glass look, unchanged by the fix. A flat
        // backdrop is blur-invariant, so this is just the chip's fill
        // composited over the background: (45·200 + 14·55)/255 ≈ 38.
        let inside = pixels.pixel(155, 30);
        assert_eq!(
            inside,
            Color::rgba(38, 39, 41, 255),
            "the chip still shows its translucent fill over the (flat, so \
             blur-invariant) backdrop"
        );
    }
}

#[cfg(test)]
mod replay_tests {
    //! The replay index against the walk it replaced: the applied list and
    //! the skipped count must be the full walk's, command for command, for
    //! every region shape - the identity `render_retained_in_place`'s pixels
    //! and `SceneReport` ride on. The walk below is the old one, verbatim.

    use crate::canvas::Canvas;
    use crate::scene::Command;
    use crate::{Paint, Path, Scene};
    use vieww_foundation::{BlendMode, Color, Rect};

    use super::{skippable_layers, ReplayIndex};

    /// The old per-region walk, verbatim: returns the applied command
    /// indices in order and the skipped count it accumulated.
    fn walk_applied(
        commands: &[Command],
        ends: &[Option<usize>],
        region: Rect,
    ) -> (Vec<u32>, usize) {
        let mut applied = Vec::new();
        let mut skipped = 0usize;
        let mut index = 0;
        while index < commands.len() {
            let command = &commands[index];
            if let Some(pop) = ends[index] {
                if command.bounds().intersect(region).is_empty() {
                    skipped += pop - index + 1;
                    index = pop + 1;
                    continue;
                }
            }
            index += 1;
            let is_layer = matches!(command, Command::PushLayer { .. } | Command::PopLayer);
            if !is_layer && command.bounds().intersect(region).is_empty() {
                skipped += 1;
                continue;
            }
            applied.push((index - 1) as u32);
        }
        (applied, skipped)
    }

    /// A scene shaped like the ones the replay actually serves: a full-
    /// surface background, plain groups that hit and miss a given region, a
    /// non-plain group (never group-skipped), content inside and outside
    /// every group, and empty-bounds content.
    fn sample_scene() -> Scene {
        let mut scene = Scene::new();
        scene.fill_rect(
            Rect::new(0.0, 0.0, 400.0, 300.0),
            Paint::solid(Color::WHITE),
        );
        // Plain group near the top (y 20..90), content inside it.
        scene.push_layer(Rect::new(10.0, 20.0, 200.0, 90.0), 1.0, BlendMode::Normal);
        scene.fill_rect(
            Rect::new(30.0, 40.0, 160.0, 80.0),
            Paint::solid(Color::rgba(0, 0, 0, 255)),
        );
        scene.pop_layer();
        // Plain group far below (y 400..470): misses every top region.
        scene.push_layer(Rect::new(10.0, 400.0, 200.0, 470.0), 1.0, BlendMode::Normal);
        scene.fill_rect(
            Rect::new(30.0, 420.0, 160.0, 460.0),
            Paint::solid(Color::rgba(0, 0, 0, 255)),
        );
        scene.pop_layer();
        // Non-plain group: a Multiply blend is never group-skipped, however
        // far away it sits.
        scene.push_layer(
            Rect::new(220.0, 400.0, 390.0, 470.0),
            1.0,
            BlendMode::Multiply,
        );
        scene.fill_path(
            &Path::rounded_rect(Rect::new(230.0, 410.0, 380.0, 460.0), 8.0),
            Paint::solid(Color::rgba(120, 120, 120, 255)),
        );
        scene.pop_layer();
        // Ungrouped content, above and below; a PopLayer-shaped bounds is
        // Rect::ZERO only for real pops, but empty content bounds happen.
        scene.draw_shadow(
            Rect::new(50.0, 120.0, 150.0, 170.0),
            10.0,
            vieww_foundation::Shadow::new(
                Color::rgba(0, 0, 0, 40),
                vieww_foundation::Offset::new(0.0, 3.0),
                8.0,
            ),
        );
        scene.fill_rect(
            Rect::new(0.0, 480.0, 400.0, 500.0),
            Paint::solid(Color::BLUE),
        );
        scene
    }

    /// Every region shape the walk and the index must agree on: hitting a
    /// group, missing one, spanning bands, off-surface, empty, and the whole
    /// surface.
    #[test]
    fn damage_replay_index_matches_the_full_walk() {
        let scene = sample_scene();
        let commands = scene.commands();
        let ends = skippable_layers(commands);
        let mut index = ReplayIndex::build(commands, 500);
        let mut applied: Vec<u32> = Vec::new();
        let regions = [
            Rect::new(20.0, 30.0, 180.0, 85.0),
            Rect::new(20.0, 430.0, 180.0, 465.0),
            Rect::new(240.0, 415.0, 370.0, 455.0),
            Rect::new(0.0, 0.0, 400.0, 500.0),
            Rect::new(55.0, 125.0, 145.0, 165.0),
            Rect::new(-20.0, -20.0, 420.0, 520.0),
            Rect::new(0.0, 0.0, 0.0, 0.0),
            Rect::new(210.0, 350.0, 220.0, 360.0),
        ];
        for region in regions {
            let (walk_list, walk_skipped) = walk_applied(commands, &ends, region);
            index.applied_for(&ends, region, &mut applied);
            assert_eq!(
                applied, walk_list,
                "applied list for {region:?}: the index must be the walk"
            );
            assert_eq!(
                commands.len() - applied.len(),
                walk_skipped,
                "skipped count for {region:?}: len - applied must be the walk's sum"
            );
        }
    }

    /// And end to end: a damaged retained repaint through the index equals
    /// the same scene rendered in full, byte for byte - the no-exception
    /// identity the retained path owes.
    #[test]
    fn damaged_replay_through_the_index_matches_a_full_render() {
        use super::super::NativeRenderer;
        use crate::Damage;
        let scene = sample_scene();
        let mut renderer = NativeRenderer::new();
        let (full, _) = renderer
            .render_to_pixels(&scene, 400, 500, Color::WHITE)
            .expect("full render");
        for region in [
            Rect::new(20.0, 30.0, 180.0, 85.0),
            Rect::new(0.0, 470.0, 400.0, 500.0),
            Rect::new(40.0, 100.0, 300.0, 200.0),
        ] {
            let mut damage = Damage::new(Rect::new(0.0, 0.0, 400.0, 500.0));
            damage.add(region);
            let damaged = renderer
                .render_retained(&scene, &damage, 400, 500, Color::WHITE)
                .expect("retained render");
            assert_eq!(
                damaged.0.data(),
                full.data(),
                "damaged repaint equals a full repaint for {region:?}"
            );
        }
    }
}
