//! Turning a `vieww_paint::Scene` into something a GPU backend can execute.
//!
//! # Where this sits, and why it is here rather than in a backend
//!
//! `vieww-hal`'s Vulkan backend could walk a `Scene` itself. Then Metal would
//! walk it again, and D3D12 a third time, and the three would disagree about
//! what a `Clip` means long before any of them disagreed about a Vulkan call.
//! Everything on this page is backend-independent by construction — path
//! flattening, tessellation, batching, clip resolution, layer structure,
//! colour conversion — so it is computed exactly once, on the CPU, and handed
//! to whichever backend is executing the frame.
//!
//! ```text
//!   vieww_paint::Scene          (what to draw, in vieww's own vocabulary)
//!         │
//!         ▼   Planner::plan()   ← this module: one implementation, no GPU
//!   ScenePlan { vertices, indices, runs, steps, unsupported }
//!         │
//!         ▼
//!   Vulkan │ Metal │ D3D12      ← backends: targets, pipelines, submit
//! ```
//!
//! # The plan is a program, not a mesh
//!
//! A frame with no layers is still one vertex buffer and a handful of
//! `draw_indexed` calls. But a UI is not only fills: a sheet fades as a
//! *group*, a toolbar multiplies over a photo, a glass panel blurs what is
//! behind it, a card casts a shadow. None of those is expressible as geometry
//! drawn straight into the frame, so the plan carries an ordered list of
//! [`Step`]s a backend executes in order:
//!
//! ```text
//!   Draw        runs[a..b] into the current target
//!   PushLayer   open an offscreen target (optionally seeded with the backdrop,
//!               then filtered — CSS backdrop-filter)
//!   PopLayer    filter → shaped-clip multiply → blend (28 modes) × alpha into
//!               the parent
//!   Shadow      colour × cached coverage [× clip], source-over, one pass
//! ```
//!
//! Every step mirrors, operation for operation, what
//! `vieww_paint::native::NativeRenderer` does for the same command, because
//! that renderer is the oracle `vieww-hal`'s parity suite compares against.
//! Where the CPU renderer's *definition* of something lives in its own code —
//! the antialiased coverage of a rounded clip, a shadow's silhouette, a
//! gradient's colour ramp, an image's mip pyramid — the planner takes it
//! through `vieww_paint::native::GpuSeam` rather than re-deriving it, so a
//! disagreement between the two renderers is always an *executor* bug.
//!
//! # Coverage contract
//!
//! [`ScenePlan::unsupported`] is the hard coverage boundary, and it is now a
//! list of **resource limits**, not missing features: an atlas that cannot
//! grow further, a layer stack deeper than [`MAX_TARGET_DEPTH`], an image
//! larger than the image atlas. A plan whose `unsupported` is empty is the
//! whole scene. A backend must not show an incomplete plan — see
//! [`ScenePlan::is_complete`].

use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

use vieww_foundation::{
    BlendMode, Color, FastMap, GradientGeometry, Offset, Path, PathVerb, Rect, Transform,
};
use vieww_paint::native::{
    ColorGlyphParts, CoveragePatch, GlyphAlpha, GlyphCoverage, GpuSeam, SeamShape,
};
use vieww_paint::{Clip, Command, Paint, Scene};

use crate::atlas::{Atlas, AtlasKey};
use crate::image_atlas::{ImageAtlas, ImageSlot};
use crate::mask_atlas::{MaskAtlas, MaskKey, MaskSlot};
use crate::ramp_atlas::RampAtlas;
use crate::tessellate::{tessellate_fill, tessellate_stroke, TessellationCache};

/// What a vertex's fragment computes. Carried in
/// [`DrawConstants::uv_kind`](super::DrawConstants::uv_kind)'s `z`.
pub mod material {
    /// A flat colour.
    pub const SOLID: f32 = 0.0;
    /// Colour × glyph-atlas coverage, fetched at an integer texel.
    pub const GLYPH: f32 = 1.0;
    /// A bilinear (optionally mip-blended) image sample.
    pub const IMAGE: f32 = 2.0;
    /// A per-fragment gradient: geometry in `params`, ramp row in `extra`.
    pub const GRADIENT: f32 = 3.0;
    /// A flat colour × analytic rounded-rect coverage (see
    /// [`DrawConstants::shape`](super::DrawConstants::shape)).
    pub const SHAPE_SOLID: f32 = 4.0;
    /// A per-fragment gradient × analytic rounded-rect coverage.
    pub const SHAPE_GRADIENT: f32 = 5.0;
}

/// The half of the old vertex every vertex of one draw item shares.
///
/// `#[repr(C)]` because it is uploaded verbatim: one table per frame, a
/// storage buffer the scene shader indexes with [`Vertex::draw`]. Six
/// `vec4`s — 96 bytes, written once per draw item instead of once per
/// vertex. This is the flat payload the 96-byte vertex carried in every one
/// of its (at least four) copies; the shader's arithmetic is bit-for-bit what
/// it was, because every field holds the same f32s the vertex attributes
/// used to decode to.
///
/// | field          | SOLID | GLYPH                    | IMAGE                        | GRADIENT                         | SHAPE_SOLID / SHAPE_GRADIENT      |
/// |----------------|-------|--------------------------|------------------------------|----------------------------------|-----------------------------------|
/// | `color`        | paint | run colour               | unused (white)               | unused (white)                   | paint / unused                    |
/// | `uv`           | —     | glyph atlas fetch offset | —                            | —                                | `[0]` = shape radius in device px |
/// | `kind`         | SOLID | GLYPH                    | IMAGE                        | GRADIENT                         | SHAPE_SOLID / SHAPE_GRADIENT      |
/// | `params`       | —     | —                        | lower mip patch `x, y, w, h` | geometry (see `gradient_params`) | geometry for SHAPE_GRADIENT       |
/// | `extra`        | —     | —                        | upper mip patch `x, y, w, h` | `row, dither, kind, 0`           | `row, dither, kind, 0`            |
/// | `shape`        | —     | —                        | —                            | —                                | device-space rect `l, t, r, b`    |
/// | `mask`         | `ox, oy, enabled, _` for a shaped clip; `mask[3]` is the mip blend for IMAGE |
///
/// `uv` and `kind` share a `vec4` (`uv_kind`: `xy` the uv, `z` the
/// material, `w` spare) so the table is six aligned `vec4`s and the WGSL
/// struct mirrors it field for field.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct DrawConstants {
    /// Straight-alpha RGBA, pre-decoded to `k/255` per channel — exactly the
    /// f32s the packed UNORM8 vertex colour used to decode to on every
    /// backend, computed the same way on this side of the upload. The shader
    /// premultiplies.
    pub color: [f32; 4],
    /// `xy`: the uv. `z`: the material ([`material`]). `w`: spare.
    pub uv_kind: [f32; 4],
    pub params: [f32; 4],
    pub extra: [f32; 4],
    /// The analytic shape's device-space edges, for the SHAPE materials: a
    /// rounded rectangle's `left, top, right, bottom`, with its radius in
    /// `uv[0]`. Unused (zero) by every other material.
    pub shape: [f32; 4],
    pub mask: [f32; 4],
}

impl DrawConstants {
    /// A SOLID material's entry: a paint colour over a (possibly shaped)
    /// clip mask.
    const fn solid(color: [f32; 4], mask: [f32; 4]) -> Self {
        Self {
            color,
            uv_kind: [0.0, 0.0, material::SOLID, 0.0],
            params: [0.0; 4],
            extra: [0.0; 4],
            shape: [0.0; 4],
            mask,
        }
    }
}

/// One vertex: what varies corner to corner, plus which [`DrawConstants`]
/// entry every vertex of its draw item shares.
///
/// `#[repr(C)]` because it is uploaded verbatim and a backend's vertex
/// attribute descriptions are offsets into exactly this layout. Three
/// fields, 20 bytes, no padding to get wrong.
///
/// The old vertex was 96 bytes (27 floats before the packed colour): the
/// flat half — colour, uv, material, params, extra, shape, mask — rode in
/// every copy, four per quad and hundreds per tessellated mesh, though a
/// triangle's three vertices always agreed on it. It moved behind
/// [`Vertex::draw`]'s index into [`ScenePlan::constants`], which is why the
/// stride is what it is: the per-vertex upload a card-list frame pays drops
/// by three quarters against the 108-byte plan figure, and the table it
/// fetches from is read once per triangle and cached, not once per vertex.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Vertex {
    pub position: [f32; 2],
    /// The paint-space coordinate the IMAGE, GRADIENT and SHAPE materials
    /// interpolate across the draw — the inverse transform of `position`,
    /// normalised to the paint bounds. Zero for the materials that do not
    /// look at it.
    pub local: [f32; 2],
    /// The index of this draw item's [`DrawConstants`] in
    /// [`ScenePlan::constants`].
    pub draw: u32,
}

/// A contiguous run of indices sharing one scissor rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawRun {
    /// Offset of this run's first index into [`ScenePlan::indices`].
    pub first_index: u32,
    /// How many indices this run covers — always a multiple of three.
    pub index_count: u32,
    /// The scissor rectangle in device pixels (integral), or `None` for the
    /// whole target. Already intersected with the frame, every enclosing clip
    /// and every enclosing layer.
    pub scissor: Option<Rect>,
    /// Every triangle of it is one opaque flat colour with no mask, so a
    /// backend may draw it with nothing fetched and nothing blended
    /// (`vieww_shaders::library::FLAT_WGSL`). Drawn as any other run it is the
    /// same pixels.
    pub flat: bool,
}

/// An integral device-pixel rectangle, `x0..x1` × `y0..y1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PixelRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl PixelRect {
    pub const EMPTY: Self = Self {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };

    /// `rect` rounded outward — the same floor/ceil `NativeRenderer` sizes its
    /// buffers with.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, reason = "device pixel coordinates")]
    pub fn round_out(rect: Rect) -> Self {
        Self {
            x0: rect.left.floor() as i32,
            y0: rect.top.floor() as i32,
            x1: rect.right.ceil() as i32,
            y1: rect.bottom.ceil() as i32,
        }
        .normalized()
    }

    fn normalized(self) -> Self {
        if self.x1 <= self.x0 || self.y1 <= self.y0 {
            Self {
                x1: self.x0,
                y1: self.y0,
                ..self
            }
        } else {
            self
        }
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    #[must_use]
    pub const fn width(&self) -> u32 {
        if self.is_empty() {
            0
        } else {
            (self.x1 - self.x0) as u32
        }
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        if self.is_empty() {
            0
        } else {
            (self.y1 - self.y0) as u32
        }
    }

    #[must_use]
    pub fn intersect(self, other: Self) -> Self {
        Self {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        }
        .normalized()
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    #[must_use]
    pub fn inflate(self, by: i32) -> Self {
        if self.is_empty() {
            return self;
        }
        Self {
            x0: self.x0 - by,
            y0: self.y0 - by,
            x1: self.x1 + by,
            y1: self.y1 + by,
        }
    }

    #[must_use]
    #[expect(clippy::cast_precision_loss, reason = "device pixel coordinates")]
    pub fn to_rect(self) -> Rect {
        Rect::new(
            self.x0 as f32,
            self.y0 as f32,
            self.x1 as f32,
            self.y1 as f32,
        )
    }
}

/// An `ImageFilter`, resolved into what a backend executes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilterOp {
    /// Radius of each of the three horizontal+vertical box passes; `None` for
    /// no blur. `vieww_paint::native::box_radius_for_sigma` of the sigma.
    pub box_radius: Option<u32>,
    /// A 4×5 colour matrix on unpremultiplied RGBA, applied after the blur.
    pub color_matrix: Option<[f32; 20]>,
}

/// A mask in [`MaskAtlas`], addressed by fetch offset. A mask always covers
/// the whole region its step (or its run's scissor) touches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaskRef {
    /// `device pixel - offset = atlas texel`.
    pub offset: [f32; 2],
}

impl MaskRef {
    /// [`DrawConstants::mask`] for it: read texel for texel, or between them
    /// when it is not at a whole pixel.
    fn slot(self) -> [f32; 4] {
        let [x, y] = self.offset;
        let whole = x.fract() == 0.0 && y.fract() == 0.0;
        [x, y, if whole { 1.0 } else { 2.0 }, 0.0]
    }
}

impl From<MaskSlot> for MaskRef {
    fn from(slot: MaskSlot) -> Self {
        Self {
            offset: slot.fetch_offset(),
        }
    }
}

/// One instruction in a frame's program. See the module doc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Draw `runs[first_run .. first_run + run_count]` into the current target.
    Draw { first_run: usize, run_count: usize },
    /// Open an offscreen target covering `rect` (transparent outside `rect`).
    ///
    /// With `backdrop: Some(filter)` the target starts as a copy of the
    /// parent's pixels inside `rect`, and `filter` runs on that copy **before**
    /// any of the layer's own content draws — CSS `backdrop-filter`.
    PushLayer {
        rect: PixelRect,
        backdrop: Option<FilterOp>,
    },
    /// Close the innermost layer.
    ///
    /// In order: run `filter` over `rect`; multiply `mask` over `rect`; then
    /// composite `layer × alpha` into the parent through `blend`, touching only
    /// `composite` (the layer's ink inside `rect`, or nothing when `None`).
    PopLayer {
        rect: PixelRect,
        composite: Option<PixelRect>,
        filter: Option<FilterOp>,
        mask: Option<MaskRef>,
        blend: BlendMode,
        alpha: f32,
    },
    /// A blurred rounded-rect shadow, drawn source-over into the current
    /// target within `scissor`: `color × coverage`, one pass.
    ///
    /// `coverage` is the shadow's *finished* coverage over `patch` — blurred,
    /// complemented for an inset shadow, cropped to the surface — computed
    /// once by the CPU renderer's own code (`GpuSeam::shadow_coverage`) and
    /// cached in the mask atlas by shape, not position, so a card that
    /// scrolls keeps it. It used to be the unblurred caster, blurred here by
    /// six passes in a cleared scratch target: eight render passes a shadow,
    /// each a whole-target load and store on a tiling GPU, every frame.
    ///
    /// A shadow under a shaped clip arrives with the clip already folded
    /// into `coverage` (`plan_shadow`'s multiply), so there is no second
    /// mask to carry — which is the whole point: one mask is what a vertex
    /// holds, so every shadow, clipped or not, can join the geometry run
    /// as a quad. This step is what `VIEWW_GPU_SHADOW_PASS=1` forces back
    /// on, for an A/B on one device.
    Shadow {
        patch: PixelRect,
        scissor: PixelRect,
        coverage: MaskRef,
        /// Premultiplied.
        color: [f32; 4],
    },
}

/// A command this planner could not express, by kind.
///
/// Every remaining entry is a resource limit. See the module doc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unsupported {
    /// A glyph that could not be given atlas texels (the atlas is at
    /// [`Atlas::MAX_SIDE`]), or any glyph in a plan built without a
    /// [`Planner`].
    Glyphs,
    /// An image larger than, or not fitting into, the image atlas.
    Image,
    /// A shadow whose masks do not fit the mask atlas, or whose work target
    /// would exceed [`MAX_TARGET_DEPTH`].
    Shadow,
    /// A gradient whose ramp does not fit the ramp atlas.
    Gradient,
    /// A shaped clip whose mask does not fit the mask atlas.
    ShapedClip,
    /// A layer nested deeper than [`MAX_TARGET_DEPTH`].
    Layer,
}

impl Unsupported {
    /// A short, stable name for reports and test failures.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Glyphs => "glyphs",
            Self::Image => "image",
            Self::Shadow => "shadow",
            Self::Gradient => "gradient",
            Self::ShapedClip => "shaped-clip",
            Self::Layer => "layer",
        }
    }
}

/// How many render targets a backend may be asked to hold at once: the frame
/// itself plus offscreen layers plus one shadow work target.
///
/// A full-frame target per level is what a backend allocates, so this is a
/// memory bound as much as a feature bound. Thirty-two is deeper than any
/// fixture in this workspace nests (the layout stress suite's deepest stack
/// is twenty-four).
pub const MAX_TARGET_DEPTH: usize = 32;

/// A whole frame, ready for a backend.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScenePlan {
    /// Every draw's vertices, concatenated.
    pub vertices: Vec<Vertex>,
    /// Every draw's indices, already offset into [`vertices`](Self::vertices).
    pub indices: Vec<u32>,
    /// One entry per draw item, addressed by [`Vertex::draw`] — the flat
    /// half of the frame's geometry, uploaded as one storage buffer. Exactly
    /// as long as there are draw items: a mesh that emitted nothing leaves
    /// no entry behind.
    pub constants: Vec<DrawConstants>,
    /// The draw calls, in paint order. [`Step::Draw`] addresses them.
    pub runs: Vec<DrawRun>,
    /// The frame's program. See the module doc.
    pub steps: Vec<Step>,
    /// The deepest target index any step uses (0 = the frame). A backend
    /// allocates `target_depth + 1` targets.
    pub target_depth: usize,
    /// What this planner could not express, by kind and count. Empty means
    /// the plan is the whole scene.
    pub unsupported: BTreeMap<Unsupported, usize>,
}

impl ScenePlan {
    /// `true` when every command in the scene is in the plan.
    ///
    /// **The gate a caller must check before showing a GPU frame.** An
    /// incomplete plan is not a slightly worse frame; it is one with pieces
    /// missing.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.unsupported.is_empty()
    }

    /// Total triangles across every run.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// The constants entry a vertex's [`draw`](Vertex::draw) index addresses.
    ///
    /// The CPU-side lens onto a draw item's flat payload — what the vertex
    /// carried inline before the table existed, and what the scene shader
    /// fetches per draw. Panics on an out-of-range index, which only a
    /// hand-built (or corrupted) plan can produce.
    #[must_use]
    pub fn draw_constants(&self, vertex: &Vertex) -> &DrawConstants {
        &self.constants[vertex.draw as usize]
    }

    /// How many `draw_indexed` calls executing this plan's geometry costs.
    #[must_use]
    pub fn draw_call_count(&self) -> usize {
        self.runs.len()
    }

    /// How many offscreen compositing steps (layers and shadows) the plan has.
    #[must_use]
    pub fn offscreen_step_count(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, Step::PushLayer { .. } | Step::Shadow { .. }))
            .count()
    }

    fn note(&mut self, what: Unsupported) {
        *self.unsupported.entry(what).or_insert(0) += 1;
    }
}

/// Assembles geometry into runs and runs into [`Step::Draw`]s.
struct Builder {
    plan: ScenePlan,
    /// Index of the first run not yet sealed into a `Draw` step.
    open_run: usize,
    /// What every draw is faded by: the alphas of the layers it is inside
    /// that opened no target ([`Planner::fade_without_layers`]), multiplied.
    fade: f32,
}

impl Builder {
    fn new() -> Self {
        Self {
            plan: ScenePlan::default(),
            open_run: 0,
            fade: 1.0,
        }
    }

    fn push_mesh(
        &mut self,
        constants: DrawConstants,
        corners: impl Iterator<Item = ([f32; 2], [f32; 2])>,
        indices: &[u32],
        scissor: Rect,
    ) {
        self.push_run(constants, corners, indices, scissor, false);
    }

    /// Opaque interiors: `rects` of one colour, in a flat run.
    #[expect(clippy::cast_precision_loss, reason = "device pixels")]
    fn push_flat(&mut self, color: [f32; 4], rects: &[PixelRect], scissor: Rect) {
        for r in rects.iter().filter(|r| !r.is_empty()) {
            let [x0, y0, x1, y1] = [r.x0, r.y0, r.x1, r.y1].map(|v| v as f32);
            self.push_run(
                DrawConstants::solid(color, [0.0; 4]),
                [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
                    .into_iter()
                    .map(|p| (p, [0.0; 2])),
                &[0, 1, 2, 0, 2, 3],
                scissor,
                true,
            );
        }
    }

    fn push_run(
        &mut self,
        constants: DrawConstants,
        corners: impl Iterator<Item = ([f32; 2], [f32; 2])>,
        indices: &[u32],
        scissor: Rect,
        flat: bool,
    ) {
        // Inside a layer that fades without a target, the draw carries the
        // fade — in its colour's alpha, which every material is multiplied
        // by — and is not opaque whatever it was.
        let (constants, flat) = if self.fade < 1.0 {
            let mut faded = constants;
            faded.color[3] *= self.fade;
            (faded, false)
        } else {
            (constants, flat)
        };
        let base = u32::try_from(self.plan.vertices.len()).unwrap_or(u32::MAX);
        let before = self.plan.vertices.len();
        // The mesh's own entry, shared by every vertex below — the index a
        // vertex's `draw` carries into the frame's constants table.
        let draw = u32::try_from(self.plan.constants.len()).unwrap_or(u32::MAX);
        self.plan.constants.push(constants);
        self.plan
            .vertices
            .extend(corners.map(|(position, local)| Vertex {
                position,
                local,
                draw,
            }));
        if self.plan.vertices.len() == before || indices.is_empty() {
            self.plan.vertices.truncate(before);
            self.plan.constants.pop();
            return;
        }
        let first_index = u32::try_from(self.plan.indices.len()).unwrap_or(u32::MAX);
        self.plan.indices.extend(indices.iter().map(|i| base + i));
        let added = u32::try_from(indices.len()).unwrap_or(u32::MAX);
        let scissor = Some(scissor);
        let growable = self.plan.runs.len() > self.open_run;
        match self.plan.runs.last_mut() {
            // Only runs that are not sealed into an earlier step may grow.
            Some(run) if growable && run.scissor == scissor && run.flat == flat => {
                run.index_count += added;
            }
            _ => self.plan.runs.push(DrawRun {
                first_index,
                index_count: added,
                scissor,
                flat,
            }),
        }
    }

    fn quad(
        &mut self,
        constants: DrawConstants,
        corners: [([f32; 2], [f32; 2]); 4],
        scissor: Rect,
    ) {
        self.push_mesh(constants, corners.into_iter(), &[0, 1, 2, 0, 2, 3], scissor);
    }

    fn seal(&mut self) {
        let len = self.plan.runs.len();
        if len > self.open_run {
            self.plan.steps.push(Step::Draw {
                first_run: self.open_run,
                run_count: len - self.open_run,
            });
        }
        self.open_run = len;
    }

    fn step(&mut self, step: Step) {
        self.seal();
        self.plan.steps.push(step);
    }

    fn finish(mut self) -> ScenePlan {
        self.seal();
        self.plan
    }
}

/// A scene planner with the state a real frame needs.
///
/// Hold one per surface and keep it between frames: the atlases and the
/// rasterizer caches live here, and a steady frame adds to none of them.
#[derive(Debug, Default)]
pub struct Planner {
    atlas: Atlas,
    images: ImageAtlas,
    masks: MaskAtlas,
    ramps: RampAtlas,
    glyphs: GlyphCoverage,
    seam: GpuSeam,
    tessellation: TessellationCache,
    motion: Motion,
    /// The last few shadows blurred small, to be stretched to size.
    corners: Vec<([u32; 16], vieww_paint::native::CoveragePatch)>,
    /// Masks kept as pieces: how many, and the frame they were last drawn in.
    pieces: FastMap<u64, (u32, u64)>,
    /// Large shapes' cuts, by [`Planner::shape_key`].
    cells: HashMap<MaskKey, Cells>,
    /// See [`Planner::fade_without_layers`].
    fades_flat: bool,
    /// See [`Self::first_sight`].
    image_time: std::time::Duration,
    shadow_time: std::time::Duration,
}

/// How many shadows blurred small are kept: four phases of two that change
/// size at once.
const CORNERS: usize = 16;

/// A shadow covering no more device pixels than this is blurred whole even
/// where only part of it is in sight — see [`Planner::shadow_pieces`].
const WHOLE_SHADOW_PIXELS: f32 = 1_500_000.0;

/// A shadow blurred by at least this many device pixels is placed and sized
/// to the whole pixel — see [`Planner::sliced_shadow`].
const COARSE_SHADOW_FROM: f32 = 8.0;

impl Planner {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Fade a group by fading what is in it, instead of drawing the group
    /// somewhere else and fading that.
    ///
    /// A layer that only fades — no blend mode, no filter, no shaped clip —
    /// is, drawn exactly, a second target: its content goes there, and the
    /// target is laid over the frame at the layer's alpha. On a phone's
    /// tiling GPU every such target is two more render passes, each loading
    /// and storing whole tiles, and a screen arriving block by block fades
    /// five or thirty of them a frame: a page change on a Redmi Note 7 spent
    /// 100 to 300 ms on single frames there, and a Galaxy A04s dropped to
    /// half its rate through every one (2026-12-31). With this on, such a
    /// layer opens no target; each thing in it is drawn at the layer's alpha
    /// times its own, straight into the frame.
    ///
    /// **It is not the same picture where the group's contents overlap.**
    /// Text on a card shows the card through it while both fade, by at most
    /// a quarter of the difference between the card and what is behind it, at
    /// the middle of the fade and nowhere else. A group whose contents do not
    /// overlap — a line of text, an icon, an image — is exact. That is the
    /// trade Android makes with `hasOverlappingRendering` and iOS with
    /// `allowsGroupOpacity`, and it is the caller's to make: off by default.
    pub fn fade_without_layers(&mut self, on: bool) {
        self.fades_flat = on;
    }

    /// The glyph coverage atlas (`R8`).
    #[must_use]
    pub const fn atlas(&self) -> &Atlas {
        &self.atlas
    }

    /// The image atlas (straight-alpha `RGBA8`).
    #[must_use]
    pub const fn image_atlas(&self) -> &ImageAtlas {
        &self.images
    }

    /// The clip/shadow mask atlas (`R8`).
    #[must_use]
    pub const fn mask_atlas(&self) -> &MaskAtlas {
        &self.masks
    }

    /// The gradient ramp atlas (premultiplied `RGBA32F`).
    #[must_use]
    pub const fn ramp_atlas(&self) -> &RampAtlas {
        &self.ramps
    }

    /// The tessellation cache's counters, so a test or a benchmark can see
    /// whether lyon actually ran. A steady frame's whole claim is that it did
    /// not.
    #[must_use]
    pub fn tessellation_stats(&self) -> (u64, u64, u64, usize, usize) {
        (
            self.tessellation.hits(),
            self.tessellation.misses(),
            self.tessellation.evictions(),
            self.tessellation.bytes(),
            self.tessellation.len(),
        )
    }

    /// Plan `scene` for execution at `width` x `height` device pixels.
    ///
    /// Never fails: what cannot be expressed is recorded in
    /// [`ScenePlan::unsupported`].
    /// Time the last plan spent making masks it did not hold, and reducing
    /// and placing images: what a frame's first sight of something costs.
    #[must_use]
    pub const fn first_sight(&self) -> (std::time::Duration, std::time::Duration) {
        (self.masks.spent(), self.image_time)
    }

    /// Time the last plan spent blurring shadows it did not hold.
    #[must_use]
    pub const fn shadows_blurred(&self) -> std::time::Duration {
        self.shadow_time
    }

    pub fn plan(&mut self, scene: &Scene, width: f32, height: f32) -> ScenePlan {
        self.image_time = std::time::Duration::ZERO;
        self.shadow_time = std::time::Duration::ZERO;
        self.atlas.begin_frame();
        self.masks.begin_frame();
        self.motion.begin_frame();
        if self.pieces.len() > 256 {
            let now = self.motion.frame;
            self.pieces.retain(|_, (_, used)| *used + 120 > now);
        }
        self.ramps.begin_frame();
        self.images.begin_frame();
        let frame = self.motion.frame;
        self.cells.retain(|_, c| c.last_used + CELLS_KEPT >= frame);
        let plan = plan_with(scene, width, height, Some(&mut *self));
        // **A frame refused room for a mask or a letter is planned again with
        // room made.**
        // What it could not draw it would hand, whole, to the CPU, and what
        // filled the atlas is mostly the frames before it: a mask is kept a
        // few frames in case it comes back, which is no use to a frame that
        // cannot be drawn. Planning twice is a few milliseconds, once; the
        // other is the frame at a tenth of the speed.
        let has = |what: Unsupported| plan.unsupported.contains_key(&what);
        let masks = (has(Unsupported::Shadow) || has(Unsupported::ShapedClip))
            && self.masks.refused()
            && self.masks.make_room();
        let glyphs = has(Unsupported::Glyphs) && self.atlas.refused() && self.atlas.make_room();
        if masks || glyphs {
            self.motion.again();
            self.pieces.clear();
            self.cells.clear();
            return plan_with(scene, width, height, Some(self));
        }
        plan
    }
}

/// Plan `scene` without atlases.
///
/// Geometry, rectangular clips and layers without shaped clips plan normally;
/// anything that needs an atlas — glyphs, images, gradients, shaped clips,
/// shadows — is reported as unsupported. Kept because most of the planner is
/// much easier to test without a font. **Not the entry point for a real
/// frame**: use [`Planner`].
#[must_use]
pub fn plan(scene: &Scene, width: f32, height: f32) -> ScenePlan {
    plan_with(scene, width, height, None)
}

#[derive(Clone, Copy)]
enum FrameKind {
    Root,
    /// A layer that needs no target of its own: `Normal`, opaque, unfiltered,
    /// unshaped. Drawing its children straight into the parent is exactly
    /// equivalent, because source-over is associative — confined to the
    /// layer's rectangle by scissor, as `NativeRenderer` confines them to its
    /// buffer.
    PassThrough,
    Offscreen {
        backdrop: bool,
    },
    /// A layer that exceeded [`MAX_TARGET_DEPTH`]; everything inside is
    /// skipped (and was reported once, at the push).
    Skipped,
}

struct Frame {
    kind: FrameKind,
    rect: PixelRect,
    /// Where this frame's target has been written, as `NativeRenderer`'s
    /// `Target::ink` tracks it.
    ink: PixelRect,
    /// Target index this frame's content draws into.
    level: usize,
    // PopLayer inputs, for offscreen frames.
    alpha: f32,
    blend: BlendMode,
    filter: vieww_foundation::ImageFilter,
    clip: Clip,
    /// What draws into this frame are faded by ([`Builder::fade`]).
    fade: f32,
}

fn plan_with(
    scene: &Scene,
    width: f32,
    height: f32,
    mut planner: Option<&mut Planner>,
) -> ScenePlan {
    let surface = Rect::new(0.0, 0.0, width, height);
    let mut out = Builder::new();
    let mut stack: Vec<Frame> = vec![Frame {
        kind: FrameKind::Root,
        rect: PixelRect::round_out(surface),
        ink: PixelRect::EMPTY,
        level: 0,
        alpha: 1.0,
        blend: BlendMode::Normal,
        filter: vieww_foundation::ImageFilter::NONE,
        clip: Clip::NONE,
        fade: 1.0,
    }];
    let fades_flat = planner.as_ref().is_some_and(|p| p.fades_flat);

    for command in scene.commands() {
        if stack.iter().any(|f| matches!(f.kind, FrameKind::Skipped)) {
            match command {
                Command::PushLayer { .. } => stack.push(skipped_frame()),
                Command::PopLayer if stack.len() > 1 => {
                    stack.pop();
                }
                _ => {}
            }
            continue;
        }

        match command {
            Command::PushLayer {
                bounds,
                alpha,
                blend,
                clip,
                filter,
            } => {
                let top = stack.last().expect("root frame");
                // `NativeRenderer`: bounds ∩ parent buffer ∩ the layer's clip
                // rectangle ∩ surface, rounded out.
                let dev = bounds
                    .intersect(top.rect.to_rect())
                    .intersect(clip.bounds().map_or(surface, |b| b.intersect(surface)))
                    .intersect(surface);
                let rect = PixelRect::round_out(dev);
                // A backdrop that nothing is done to is the parent's own
                // pixels: copying them into a target to lay them back is the
                // same picture as drawing in place — and a frosted sheet on
                // a device whose tier has turned the blur off is exactly
                // that, a whole-screen copy every frame it slides.
                let backdrop_wanted = filter.backdrop && !filter.is_noop();
                let needs_target = *alpha < 1.0
                    || *blend != BlendMode::Normal
                    || !filter.is_noop()
                    || backdrop_wanted
                    || !clip.shapes().is_empty();
                // A layer that only fades, and may do it without a target.
                let fades = fades_flat
                    && *alpha < 1.0
                    && *blend == BlendMode::Normal
                    && filter.is_noop()
                    && !backdrop_wanted
                    && clip.shapes().is_empty();
                if !needs_target || fades {
                    let level = top.level;
                    let fade = top.fade * alpha.clamp(0.0, 1.0);
                    stack.push(Frame {
                        kind: FrameKind::PassThrough,
                        rect,
                        ink: PixelRect::EMPTY,
                        level,
                        alpha: 1.0,
                        blend: BlendMode::Normal,
                        filter: *filter,
                        clip: Clip::NONE,
                        fade,
                    });
                    out.fade = fade;
                    continue;
                }
                // Nothing of it can show: no room, or no strength. It is not
                // worth a target, and what is in it is not worth planning.
                if !backdrop_wanted && (rect.is_empty() || *alpha <= 1.0 / 512.0) {
                    stack.push(skipped_frame());
                    continue;
                }
                let level = top.level + 1;
                // One more level is reserved for a shadow's work target.
                if level + 1 >= MAX_TARGET_DEPTH {
                    out.plan.note(Unsupported::Layer);
                    stack.push(skipped_frame());
                    continue;
                }
                out.plan.target_depth = out.plan.target_depth.max(level);
                let backdrop = backdrop_wanted.then(|| filter_op(filter));
                out.step(Step::PushLayer { rect, backdrop });
                stack.push(Frame {
                    kind: FrameKind::Offscreen {
                        backdrop: backdrop_wanted,
                    },
                    rect,
                    // A backdrop copy writes every pixel of the buffer.
                    ink: if backdrop_wanted {
                        rect
                    } else {
                        PixelRect::EMPTY
                    },
                    level,
                    alpha: *alpha,
                    blend: *blend,
                    filter: *filter,
                    clip: clip.clone(),
                    // The target's own content is whole; the fade it is
                    // inside is taken when it is laid over its parent.
                    fade: 1.0,
                });
                out.fade = 1.0;
            }
            Command::PopLayer => {
                if stack.len() <= 1 {
                    continue;
                }
                let frame = stack.pop().expect("checked above");
                let around = stack.last().map_or(1.0, |f| f.fade);
                out.fade = around;
                match frame.kind {
                    FrameKind::Root | FrameKind::Skipped => {}
                    FrameKind::PassThrough => {
                        let parent = stack.last_mut().expect("root frame");
                        parent.ink = parent.ink.union(frame.ink);
                    }
                    FrameKind::Offscreen { backdrop } => {
                        let mut ink = frame.ink;
                        let filter = (!backdrop && !frame.filter.is_noop()).then(|| {
                            let op = filter_op(&frame.filter);
                            if !ink.is_empty() {
                                if let Some(r) = op.box_radius {
                                    ink = ink.inflate(3 * r as i32).intersect(frame.rect);
                                }
                                if op.color_matrix.is_some() {
                                    ink = frame.rect;
                                }
                            }
                            op
                        });
                        let mut mask = None;
                        if !frame.clip.shapes().is_empty() && !frame.rect.is_empty() {
                            match planner.as_mut() {
                                Some(p) => match p.clip_mask(&frame.clip, frame.rect) {
                                    Some(m) => mask = Some(m),
                                    None => out.plan.note(Unsupported::ShapedClip),
                                },
                                None => out.plan.note(Unsupported::ShapedClip),
                            }
                        }
                        let composite = ink.intersect(frame.rect);
                        let composite = (!composite.is_empty()).then_some(composite);
                        out.step(Step::PopLayer {
                            rect: frame.rect,
                            composite,
                            filter,
                            mask,
                            blend: frame.blend,
                            alpha: (frame.alpha * around).clamp(0.0, 1.0),
                        });
                        if let Some(region) = composite {
                            let parent = stack.last_mut().expect("root frame");
                            parent.ink = parent.ink.union(region);
                        }
                    }
                }
            }
            Command::DrawShadow {
                rect,
                radius,
                shadow,
                transform,
                clip,
                covered,
            } => {
                let Some(p) = planner.as_mut() else {
                    out.plan.note(Unsupported::Shadow);
                    continue;
                };
                // Drawn straight into the current target: a shadow needs no
                // target of its own any more, so it neither deepens the plan
                // nor counts against `MAX_TARGET_DEPTH`.
                let top = stack.last().expect("root frame");
                let local_surface = top.rect.to_rect().intersect(surface);
                let cells = if clip.shapes().is_empty() {
                    vec![None]
                } else {
                    clip_region(clip, PixelRect::round_out(local_surface), local_surface)
                        .map(|region| {
                            let inked = PixelRect::round_out(
                                transform.apply_rect(shadow.bounds(*rect)).inflate(1.0),
                            )
                            .intersect(region);
                            clip_cells(clip, region, inked)
                        })
                        .unwrap_or_default()
                        .into_iter()
                        .map(Some)
                        .collect()
                };
                // **A covered shadow is only its fringe.** The command promises
                // an opaque fill of the same rectangle next, under the same
                // clip, and that fill's core replaces whatever is under it.
                // `NativeRenderer` leaves the same pixels out, for the same
                // reason. Under a shaped clip the fill is partial along the
                // clip's edge, so nothing is left out there.
                let hidden = (*covered
                    && !shadow.is_inset
                    && clip.shapes().is_empty()
                    && is_axis_aligned_uniform(*transform))
                .then(|| {
                    Core::of(
                        device_rect(*rect, *transform),
                        (*radius * transform.a.abs()).max(0.0),
                    )
                })
                .flatten();
                let pieces =
                    match p.shadow_pieces(*rect, *radius, shadow, *transform, local_surface) {
                        Some(pieces) => pieces,
                        None => {
                            out.plan.note(Unsupported::Shadow);
                            continue;
                        }
                    };
                for (piece, cell) in pieces
                    .iter()
                    .flat_map(|piece| cells.iter().map(move |cell| (*piece, *cell)))
                {
                    let (patch, scissor, coverage, color) =
                        match p.plan_shadow(piece, shadow, clip, cell, local_surface) {
                            ShadowPlan::Nothing => continue,
                            ShadowPlan::Gap => {
                                out.plan.note(Unsupported::Shadow);
                                break;
                            }
                            ShadowPlan::Draw {
                                patch,
                                scissor,
                                coverage,
                                color,
                            } => (patch, scissor, coverage, color),
                        };
                    // **A shadow is geometry, not a pass.** It is
                    // `color x coverage`, source-over, the coverage a
                    // mask-atlas region addressed `device - offset = texel` -
                    // exactly what a masked solid primitive is in the scene
                    // pipeline (`emit_covered`'s fills use the same mask slot,
                    // the same convention). As a step it sealed the open
                    // geometry run and issued a post draw of its own: a card
                    // list paid one sealed run plus one shadow draw per card.
                    // As a quad it joins the run. A clipped shadow used to
                    // stay a pass - two masks where a vertex carries one -
                    // until `plan_shadow` learned to fold the clip into the
                    // coverage. `VIEWW_GPU_SHADOW_PASS=1` keeps every shadow
                    // with a mask a pass, for an A/B on one device.
                    match coverage {
                        Some(coverage) if shadow_as_pass() => out.step(Step::Shadow {
                            patch,
                            scissor,
                            coverage,
                            color,
                        }),
                        _ => {
                            let mask =
                                coverage.map_or([0.0; 4], |m| [m.offset[0], m.offset[1], 1.0, 0.0]);
                            let constants = DrawConstants::solid(decoded_rgba(shadow.color), mask);
                            let mut quad = |r: PixelRect| {
                                let r = r.to_rect();
                                out.push_mesh(
                                    constants,
                                    [
                                        [r.left, r.top],
                                        [r.right, r.top],
                                        [r.right, r.bottom],
                                        [r.left, r.bottom],
                                    ]
                                    .into_iter()
                                    .map(|p| (p, [0.0; 2])),
                                    &[0, 1, 2, 0, 2, 3],
                                    scissor.to_rect(),
                                );
                            };
                            match hidden {
                                Some(core) => core.around(scissor).for_each(&mut quad),
                                None => quad(patch),
                            }
                        }
                    }
                    let top = stack.last_mut().expect("root frame");
                    top.ink = top.ink.union(scissor);
                }
            }
            primitive => {
                let top = stack.last().expect("root frame");
                let Some(target) = clip_region(primitive.clip(), top.rect, surface) else {
                    continue;
                };
                let cells = if primitive.clip().shapes().is_empty() {
                    vec![ClipCell::plain(target)]
                } else {
                    clip_cells(primitive.clip(), target, reach_of(primitive, target))
                };
                let cells = match ring_bands(primitive) {
                    Some(bands) => bands
                        .into_iter()
                        .flat_map(|band| {
                            cells.iter().filter_map(move |cell| {
                                let rect = cell.rect.intersect(band);
                                (!rect.is_empty()).then_some(ClipCell { rect, ..*cell })
                            })
                        })
                        .collect(),
                    None => cells,
                };
                let before = out.plan.vertices.len();
                for cell in cells {
                    let mask = if cell.masked {
                        // A gap is counted per command, not per cell it was
                        // cut into: one refused is enough, the frame is not
                        // complete.
                        let made = planner
                            .as_mut()
                            .and_then(|p| p.clip_mask(primitive.clip(), cell.mask));
                        let Some(m) = made else {
                            out.plan.note(Unsupported::ShapedClip);
                            break;
                        };
                        [m.offset[0], m.offset[1], 1.0, 0.0]
                    } else {
                        [0.0; 4]
                    };
                    plan_primitive(&mut out, planner.as_deref_mut(), primitive, cell.rect, mask);
                }
                // Ink: the device bounds of what was emitted, confined to the
                // scissor — `NativeRenderer` marks the bounding box of the
                // coverage it composites.
                if out.plan.vertices.len() > before {
                    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                    for v in &out.plan.vertices[before..] {
                        // An analytic shape's quad is inflated by the one-pixel
                        // ramp, but its *coverage* never extends past the
                        // shape — the SDF is zero at half a pixel out. The ink
                        // is the coverage's bounds, and using the quad's would
                        // grow every layer's composite region by a pixel of
                        // nothing: harmless for source-over, wrong for the
                        // blend modes that treat a transparent source as an
                        // instruction (Clear erases wherever it is composited,
                        // so a ring of `blend(Clear, transparent, dst)`
                        // erases a ring the CPU never touches).
                        let c = &out.plan.constants[v.draw as usize];
                        let analytic = c.uv_kind[2] == material::SHAPE_SOLID
                            || c.uv_kind[2] == material::SHAPE_GRADIENT;
                        let (px, py) = if analytic {
                            ([c.shape[0], c.shape[2]], [c.shape[1], c.shape[3]])
                        } else {
                            (
                                [v.position[0], v.position[0]],
                                [v.position[1], v.position[1]],
                            )
                        };
                        x0 = x0.min(px[0]);
                        y0 = y0.min(py[0]);
                        x1 = x1.max(px[1]);
                        y1 = y1.max(py[1]);
                    }
                    let bounds = PixelRect::round_out(Rect::new(x0, y0, x1, y1));
                    let top = stack.last_mut().expect("root frame");
                    top.ink = top.ink.union(bounds.intersect(target));
                }
            }
        }
    }

    out.finish()
}

fn skipped_frame() -> Frame {
    Frame {
        kind: FrameKind::Skipped,
        rect: PixelRect::EMPTY,
        ink: PixelRect::EMPTY,
        level: 0,
        alpha: 1.0,
        blend: BlendMode::Normal,
        filter: vieww_foundation::ImageFilter::NONE,
        clip: Clip::NONE,
        fade: 1.0,
    }
}

fn filter_op(filter: &vieww_foundation::ImageFilter) -> FilterOp {
    FilterOp {
        box_radius: (filter.blur_sigma > 0.0)
            .then(|| vieww_paint::native::box_radius_for_sigma(filter.blur_sigma)),
        color_matrix: filter.color_matrix,
    }
}

/// The scissor a primitive draws within: its clip's rectangle ∩ the enclosing
/// target's rectangle. `None` when nothing can be drawn — which is a complete
/// rendering of the command, not a gap.
fn clip_region(clip: &Clip, layer: PixelRect, surface: Rect) -> Option<PixelRect> {
    let bounds = clip.bounds().map_or(surface, |b| b.intersect(surface));
    let region = PixelRect::round_out(bounds).intersect(layer);
    (!region.is_empty()).then_some(region)
}

/// One piece of a clipped draw: the pixels it owns, and whether the clip's
/// antialiased edge runs through them. A draw's cells never overlap, so
/// drawing it once per cell, each under its own scissor, draws it once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ClipCell {
    rect: PixelRect,
    masked: bool,
    /// The pixels the mask is made over: `rect`, or the whole of the corner
    /// or edge `rect` is the visible part of ([`clip_cells`]).
    mask: PixelRect,
}

impl ClipCell {
    const fn plain(rect: PixelRect) -> Self {
        Self {
            rect,
            masked: false,
            mask: rect,
        }
    }
}

/// The most device pixels a corner or edge may have for its mask to be made
/// whole when only part of it shows ([`clip_cells`]).
const WHOLE_CELL_MASK_PIXELS: i64 = 160 * 1024;

/// The device pixels `command` can ink, generously, inside `target`.
fn reach_of(command: &Command, target: PixelRect) -> PixelRect {
    // A glyph's ink may overhang its run's box (an italic, an accent, a wide
    // emoji), so a run is given its own size all round; everything else, the
    // pixel an antialiased edge needs.
    let around = match command {
        Command::DrawGlyphs { run, transform, .. } => {
            let scale = [transform.a, transform.b, transform.c, transform.d]
                .into_iter()
                .fold(1.0_f32, |most, v| most.max(v.abs()));
            // `bounds` is clamped to the clip, so it is read unclamped here.
            let local = run.bounds().inflate(run.size);
            return PixelRect::round_out(transform.apply_rect(local).inflate(scale))
                .intersect(target);
        }
        Command::FillRect { .. }
        | Command::FillPath { .. }
        | Command::StrokePath { .. }
        | Command::DrawImage { .. } => 1.0,
        _ => return target,
    };
    PixelRect::round_out(command.bounds().inflate(around)).intersect(target)
}

#[cfg(test)]
thread_local! {
    /// Plan with one whole mask per clip, shadow and border, as before they
    /// were cut: what a test compares the cut plan's picture with.
    static WHOLE_MASKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn whole_masks() -> bool {
    #[cfg(test)]
    return WHOLE_MASKS.with(std::cell::Cell::get);
    #[cfg(not(test))]
    false
}

/// Cut `target` into the cells a draw touching `inked` needs under `clip`.
///
/// # Why
///
/// A shaped clip used to be one mask the size of the whole clipped region,
/// and it is keyed by where the region is. A card at rest pays for that once.
/// A pane sliding is a new mask for every card in it, every frame: on the
/// studio's shell each frame of a slide rasterised twelve megapixels of masks
/// (250-340 ms), overflowed the 4096-square atlas, and was then drawn by the
/// CPU after all.
///
/// A rounded rectangle's coverage is exactly one everywhere but its corners
/// and the pixel its edge runs through. So the region is cut in nine at the
/// corners' inner edges; a cell every shape covers whole needs only a scissor,
/// and a mask is made for the others alone. Each pixel is still drawn exactly
/// once, with the coverage it had: the picture is the same to the byte.
///
/// A clip with any other shape keeps its one mask.
///
/// # A corner half out of sight
///
/// A mask is keyed by its shape *as seen from its own corner*, so every photo
/// in a grid shares four. But a tile crossing the edge of a scrolling list
/// shows a different slice of its corners each frame, and a mask of just the
/// slice was a new mask per tile per frame: scrolling a photo grid spent more
/// time making masks than drawing. So a masked cell names the **whole**
/// corner or edge it is part of ([`ClipCell::mask`]) and the scissor shows
/// the slice. A very large edge (a rounded panel taller than the window) is
/// the exception: its mask is of what shows, as before.
fn clip_cells(clip: &Clip, target: PixelRect, inked: PixelRect) -> Vec<ClipCell> {
    let whole = vec![ClipCell {
        rect: target,
        masked: true,
        mask: target,
    }];
    if whole_masks() {
        return whole;
    }
    if inked.is_empty() {
        return Vec::new();
    }
    let mut shapes = Vec::with_capacity(clip.shapes().len());
    for path in clip.shapes() {
        match as_rounded_rect(path) {
            Some(shape) => shapes.push(shape),
            None => return whole,
        }
    }
    let covered = |r: PixelRect| {
        shapes
            .iter()
            .all(|(rect, radius)| covers(*rect, *radius, r))
    };
    // The common case by far: text, an icon, a row, nowhere near an edge. It
    // is drawn under the clip's own rectangle, so it still batches with its
    // neighbours.
    if covered(inked) {
        return vec![ClipCell::plain(target)];
    }
    // All of the shapes, in sight or not. Nothing shows outside it, so
    // nothing is drawn there either.
    let Some(natural) = shapes
        .iter()
        .map(|(rect, _)| PixelRect::round_out(*rect))
        .reduce(PixelRect::intersect)
    else {
        return whole;
    };
    let target = target.intersect(natural);
    if target.is_empty() {
        return Vec::new();
    }
    #[expect(clippy::cast_possible_truncation, reason = "device pixels")]
    let cuts = |low: fn(&(Rect, f32)) -> f32, high: fn(&(Rect, f32)) -> f32, from: i32, to: i32| {
        let a = shapes.iter().map(low).fold(f32::MIN, f32::max).ceil() as i32;
        let b = shapes.iter().map(high).fold(f32::MAX, f32::min).floor() as i32;
        let a = a.clamp(from, to);
        [from, a, b.clamp(a, to), to]
    };
    let across = |from: i32, to: i32| cuts(|s| s.0.left + s.1, |s| s.0.right - s.1, from, to);
    let down = |from: i32, to: i32| cuts(|s| s.0.top + s.1, |s| s.0.bottom - s.1, from, to);
    let (xs, ys) = (across(target.x0, target.x1), down(target.y0, target.y1));
    // The same cuts over the whole of it.
    let (nxs, nys) = (across(natural.x0, natural.x1), down(natural.y0, natural.y1));
    let mut cells: Vec<ClipCell> = Vec::with_capacity(7);
    for (j, y) in ys.windows(2).enumerate() {
        for (i, x) in xs.windows(2).enumerate() {
            let rect = PixelRect {
                x0: x[0],
                y0: y[0],
                x1: x[1],
                y1: y[1],
            };
            if rect.is_empty() || rect.intersect(inked).is_empty() {
                continue;
            }
            let masked = !covered(rect);
            let all = PixelRect {
                x0: nxs[i],
                y0: nys[j],
                x1: nxs[i + 1],
                y1: nys[j + 1],
            };
            // **An edge is one pixel deep.** Between two corners the shape's
            // side is a straight line through one row or column of pixels,
            // and everything further in is covered whole. So the band keeps a
            // mask for that line alone and the rest of it is plain: a photo
            // tile 600 pixels tall had two masks of 33 by 530 for its sides,
            // new for every tile of another height, where it needs two of 1
            // by 530.
            let (rect, all, inner) = if masked && ((i == 1) != (j == 1)) {
                #[expect(clippy::cast_possible_truncation, reason = "device pixels")]
                let (lo, hi) = match (i, j) {
                    (0, _) => (
                        None,
                        Some(
                            shapes
                                .iter()
                                .map(|s| s.0.left)
                                .fold(f32::MIN, f32::max)
                                .ceil() as i32,
                        ),
                    ),
                    (2, _) => (
                        Some(
                            shapes
                                .iter()
                                .map(|s| s.0.right)
                                .fold(f32::MAX, f32::min)
                                .floor() as i32,
                        ),
                        None,
                    ),
                    (_, 0) => (
                        None,
                        Some(
                            shapes
                                .iter()
                                .map(|s| s.0.top)
                                .fold(f32::MIN, f32::max)
                                .ceil() as i32,
                        ),
                    ),
                    _ => (
                        Some(
                            shapes
                                .iter()
                                .map(|s| s.0.bottom)
                                .fold(f32::MAX, f32::min)
                                .floor() as i32,
                        ),
                        None,
                    ),
                };
                // The band cut at `at` along the axis it is thin on: the edge
                // side of the cut, and what is further in.
                let across = i != 1;
                let cut = |r: PixelRect, at: i32, edge_first: bool| {
                    let (mut edge, mut rest) = (r, r);
                    match (across, edge_first) {
                        (true, true) => (edge.x1, rest.x0) = (at, at),
                        (true, false) => (edge.x0, rest.x1) = (at, at),
                        (false, true) => (edge.y1, rest.y0) = (at, at),
                        (false, false) => (edge.y0, rest.y1) = (at, at),
                    }
                    (edge, rest)
                };
                let (at, edge_first) = match (lo, hi) {
                    (None, Some(at)) => (at, true),
                    (Some(at), _) => (at, false),
                    (None, None) => unreachable!("one of the two is set above"),
                };
                let (low, high) = if across {
                    (rect.x0, rect.x1)
                } else {
                    (rect.y0, rect.y1)
                };
                let (edge, rest) = cut(rect, at.clamp(low, high), edge_first);
                if !rest.is_empty() && covered(rest) {
                    let (all_low, all_high) = if across {
                        (all.x0, all.x1)
                    } else {
                        (all.y0, all.y1)
                    };
                    let (all_edge, _) = cut(all, at.clamp(all_low, all_high), edge_first);
                    (edge, all_edge, Some(rest))
                } else {
                    (rect, all, None)
                }
            } else {
                (rect, all, None)
            };
            if let Some(inner) = inner {
                if !inner.intersect(inked).is_empty() {
                    cells.push(ClipCell::plain(inner));
                }
            }
            if rect.is_empty() || rect.intersect(inked).is_empty() {
                continue;
            }
            let mask = if masked
                && all.intersect(rect) == rect
                && i64::from(all.width()) * i64::from(all.height()) <= WHOLE_CELL_MASK_PIXELS
            {
                all
            } else {
                rect
            };
            // Two plain cells side by side are one.
            if let Some(last) = cells.last_mut() {
                if !masked
                    && !last.masked
                    && last.rect.x1 == rect.x0
                    && (last.rect.y0, last.rect.y1) == (rect.y0, rect.y1)
                {
                    last.rect.x1 = rect.x1;
                    continue;
                }
            }
            cells.push(ClipCell { rect, masked, mask });
        }
    }
    cells
}

/// The four bands that hold all the ink of a large rounded rectangle's
/// outline — a card's border — or `None` for anything else.
///
/// The outline is antialiased by a coverage mask over its box, and the box of
/// a card's border is the card: six hundred thousand pixels of mask, new for
/// every frame the card changes size, to hold a line one pixel wide. Drawn as
/// a top, a bottom, a left and a right that do not overlap, the masks are the
/// line's own neighbourhood and every pixel is the one it was.
fn ring_bands(command: &Command) -> Option<[PixelRect; 4]> {
    /// Below this on a side the one mask is small enough.
    const LARGE: f32 = 96.0;
    if whole_masks() {
        return None;
    }
    // How far the ink reaches inside and outside the outline's own rectangle.
    let (rect, radius, inside, outside, transform) = match command {
        Command::StrokePath {
            path,
            stroke,
            transform,
            ..
        } => {
            if !stroke
                .style
                .dash
                .as_ref()
                .is_none_or(|dash| dash.is_solid())
            {
                return None;
            }
            let (rect, radius) = as_rounded_rect(path)?;
            let half = stroke.reach().max(stroke.width * 0.5);
            (rect, radius, half, half, transform)
        }
        Command::FillPath {
            path, transform, ..
        } => {
            let (rect, radius, width) = as_rounded_ring(path)?;
            (rect, radius, width, 0.0, transform)
        }
        _ => return None,
    };
    if !is_axis_aligned_uniform(*transform) {
        return None;
    }
    let scale = transform.a.abs();
    let device = device_rect(rect, *transform);
    if device.width() < LARGE || device.height() < LARGE {
        return None;
    }
    let outer = PixelRect::round_out(device.inflate(outside * scale + 1.0));
    #[expect(clippy::cast_possible_truncation, reason = "device pixels")]
    let depth = ((radius.max(0.0) + inside + outside) * scale + 3.0).ceil() as i32;
    if outer.x1 - outer.x0 <= 2 * depth || outer.y1 - outer.y0 <= 2 * depth {
        return None;
    }
    let (top, bottom) = (outer.y0 + depth, outer.y1 - depth);
    Some([
        PixelRect { y1: top, ..outer },
        PixelRect {
            y0: bottom,
            ..outer
        },
        PixelRect {
            x1: outer.x0 + depth,
            y0: top,
            y1: bottom,
            ..outer
        },
        PixelRect {
            x0: outer.x1 - depth,
            y0: top,
            y1: bottom,
            ..outer
        },
    ])
}

/// The whole pixels an analytic shape covers completely, as three rectangles
/// that do not overlap: the full-width band between its corners, and what is
/// above and below it between them.
///
/// Every pixel of it has coverage one by [`shape_distance`] — with a pixel to
/// spare along an edge that is not on the grid, so rounding in the shader
/// cannot say 254/255 — so an opaque fill there is its colour, and nothing
/// under it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Core {
    middle: PixelRect,
    above: PixelRect,
    below: PixelRect,
}

/// A core smaller than this is not worth its own quads.
const CORE_FROM: i64 = 64 * 64;

impl Core {
    #[expect(clippy::cast_possible_truncation, reason = "bounded device pixels")]
    fn of(rect: Rect, radius: f32) -> Option<Self> {
        let sane = |v: f32| v.is_finite() && v.abs() < 1.0e6;
        if ![rect.left, rect.top, rect.right, rect.bottom, radius]
            .into_iter()
            .all(sane)
        {
            return None;
        }
        let low = |v: f32| v.ceil() as i32 + i32::from(v.fract() != 0.0);
        let high = |v: f32| v.floor() as i32 - i32::from(v.fract() != 0.0);
        let (x0, y0) = (low(rect.left), low(rect.top));
        let (x1, y1) = (high(rect.right), high(rect.bottom));
        let top = y0.max(low(rect.top + radius));
        let bottom = y1.min(high(rect.bottom - radius));
        if x0 >= x1 || top >= bottom {
            return None;
        }
        let left = x0.max(low(rect.left + radius)).min(x1);
        let right = x1.min(high(rect.right - radius)).max(left);
        let core = Self {
            middle: PixelRect {
                x0,
                y0: top,
                x1,
                y1: bottom,
            },
            above: PixelRect {
                x0: left,
                y0,
                x1: right,
                y1: top,
            },
            below: PixelRect {
                x0: left,
                y0: bottom,
                x1: right,
                y1,
            },
        };
        let area = i64::from(core.middle.width()) * i64::from(core.middle.height());
        (area >= CORE_FROM).then_some(core)
    }

    const fn rects(self) -> [PixelRect; 3] {
        [self.middle, self.above, self.below]
    }

    /// `outer` without the core, as rectangles that do not overlap.
    fn around(self, outer: PixelRect) -> impl Iterator<Item = PixelRect> {
        let Self {
            middle,
            above,
            below,
        } = self;
        let band = |x0, y0, x1, y1| PixelRect { x0, y0, x1, y1 };
        let far = i32::MAX / 4;
        [
            band(-far, -far, far, above.y0),
            band(-far, above.y0, above.x0, above.y1),
            band(above.x1, above.y0, far, above.y1),
            band(-far, middle.y0, middle.x0, middle.y1),
            band(middle.x1, middle.y0, far, middle.y1),
            band(-far, below.y0, below.x0, below.y1),
            band(below.x1, below.y0, far, below.y1),
            band(-far, below.y1, far, far),
        ]
        .into_iter()
        .map(move |r| r.intersect(outer))
        .filter(|r| !r.is_empty())
    }
}

/// Whether every pixel of `r` lies wholly inside the rounded rectangle.
fn covers(rect: Rect, radius: f32, r: PixelRect) -> bool {
    let r = r.to_rect();
    if r.left < rect.left || r.right > rect.right || r.top < rect.top || r.bottom > rect.bottom {
        return false;
    }
    // Clear of all four corner squares: inside the full-width band or the
    // full-height one.
    (r.top >= rect.top + radius && r.bottom <= rect.bottom - radius)
        || (r.left >= rect.left + radius && r.right <= rect.right - radius)
}

enum ShadowPlan {
    Nothing,
    Gap,
    Draw {
        patch: PixelRect,
        scissor: PixelRect,
        /// `None` is full coverage: the solid middle of a sliced shadow.
        coverage: Option<MaskRef>,
        /// Premultiplied.
        color: [f32; 4],
    },
}

/// A rectangle of a shadow and its coverage in the mask atlas, or `None`
/// where it is solid. See [`Planner::shadow_pieces`].
#[derive(Debug, Clone, Copy)]
struct ShadowPiece {
    area: PixelRect,
    coverage: Option<MaskKey>,
}

impl ShadowPiece {
    /// The slot's device position is the canonical one; the placement's
    /// whole-pixel shift puts it where this shadow is.
    #[expect(clippy::cast_possible_wrap, reason = "mask extents fit a frame")]
    fn of(key: MaskKey, slot: MaskSlot, (sx, sy): (i32, i32)) -> Self {
        let (x0, y0) = (slot.device_x + sx, slot.device_y + sy);
        Self {
            area: PixelRect {
                x0,
                y0,
                x1: x0 + slot.width as i32,
                y1: y0 + slot.height as i32,
            },
            coverage: Some(key),
        }
    }
}

/// The key of the `i`th piece of a mask kept in pieces.
fn piece_key(whole: MaskKey, i: u32) -> MaskKey {
    MaskKey::of(&("piece", whole, i))
}

/// Where a mostly empty mask has ink, as rectangles `[x, y, w, h]` of it that
/// do not overlap; `None` for one that is small or mostly inked.
///
/// The box of a thin line is what is around the line: a chart's, or an
/// outline's that turns, is a tenth ink or less. Kept whole, one such outline
/// turning was 230 000 texels made, sent and blended every frame, and two of
/// them filled the largest atlas there is every few.
fn inked_runs(alpha: &[u8], width: u32, height: u32) -> Option<Vec<[u32; 4]>> {
    const CELL: u32 = 32;
    const SMALL: u32 = 128 * 128;
    let area = width * height;
    if area < SMALL || whole_masks() {
        return None;
    }
    let mut runs: Vec<[u32; 4]> = Vec::new();
    let mut kept = 0;
    for y in (0..height).step_by(CELL as usize) {
        let h = CELL.min(height - y);
        let mut open: Option<[u32; 4]> = None;
        for x in (0..width).step_by(CELL as usize) {
            let w = CELL.min(width - x);
            let inked = (y..y + h).any(|row| {
                let from = (row * width + x) as usize;
                alpha[from..from + w as usize].iter().any(|&a| a != 0)
            });
            if inked {
                kept += w * h;
                match &mut open {
                    Some(run) => run[2] += w,
                    None => open = Some([x, y, w, h]),
                }
            } else {
                runs.extend(open.take());
            }
        }
        runs.extend(open);
    }
    (kept * 2 < area).then_some(runs)
}

fn shape_hash(shape: SeamShape<'_>, state: &mut impl Hasher) {
    match shape {
        SeamShape::Rect(r) => {
            (0u8, [r.left, r.top, r.right, r.bottom].map(f32::to_bits)).hash(state);
        }
        SeamShape::Fill(path) => {
            1u8.hash(state);
            hash_path(path, state);
        }
        SeamShape::Stroke(path, stroke) => {
            2u8.hash(state);
            hash_path(path, state);
            // `Debug` of the stroke prints every field, floats in their
            // shortest round-trip form — a complete key.
            format!("{stroke:?}").hash(state);
        }
    }
}

/// Where each masked shape was in the last frame, to tell one that drifts
/// from one that stands still. See [`Planner::shape_mask`].
#[derive(Debug, Default)]
struct Motion {
    /// By shape and linear transform, and which of the frame's shapes of that
    /// kind it is: a row of the same icon is several, each in its own place.
    last: FastMap<(u64, u32), Place>,
    now: FastMap<(u64, u32), Place>,
    seen: FastMap<u64, u32>,
    frame: u64,
}

#[derive(Debug, Clone, Copy)]
struct Place {
    at: [f32; 2],
    /// How many frames it has been exactly there, for one that drifted;
    /// [`Motion::REST`] for one that has not.
    still: u8,
}

impl Motion {
    /// Frames without moving after which a shape has stopped. More than one:
    /// an animation stepped at half the display's rate holds every other
    /// frame, and one at the top of its rise barely moves for a few.
    const REST: u8 = 12;

    fn begin_frame(&mut self) {
        std::mem::swap(&mut self.last, &mut self.now);
        self.now.clear();
        self.frame += 1;
        self.seen.clear();
    }

    /// The frame is being planned again from its start.
    fn again(&mut self) {
        self.now.clear();
        self.seen.clear();
    }

    /// Whether the shape is moving by parts of a pixel, and has not since
    /// stopped. Asked once for every draw of it.
    fn drifting(&mut self, shape: u64, at: [f32; 2]) -> bool {
        let nth = self.seen.entry(shape).or_insert(0);
        let key = (shape, *nth);
        *nth += 1;
        let still = match self.last.get(&key) {
            None => Self::REST,
            Some(was) => {
                let part = |i: usize| {
                    let by = at[i] - was.at[i];
                    (by - by.round()).abs() > 1.0 / 1024.0
                };
                if part(0) || part(1) {
                    0
                } else {
                    was.still.saturating_add(1).min(Self::REST)
                }
            }
        };
        self.now.insert(key, Place { at, still });
        still < Self::REST
    }
}

fn hash_path(path: &Path, state: &mut impl Hasher) {
    for verb in path.verbs() {
        match *verb {
            PathVerb::MoveTo(p) => (0u8, p.dx.to_bits(), p.dy.to_bits()).hash(state),
            PathVerb::LineTo(p) => (1u8, p.dx.to_bits(), p.dy.to_bits()).hash(state),
            PathVerb::CubicTo(a, b, c) => {
                (2u8, [a.dx, a.dy, b.dx, b.dy, c.dx, c.dy].map(f32::to_bits)).hash(state)
            }
            PathVerb::Close => 3u8.hash(state),
        }
    }
}

/// A clip's coverage over a region, wherever the two are together: the shapes
/// relative to the region's corner, to a thousandth of a pixel. Their points
/// are absolute floats, whose own rounding is finer than that but differs from
/// one place to the next, so comparing them exactly would never match; and a
/// thousandth of a pixel is a quarter of one step of an eight-bit edge.
struct ClipCoverageKey<'a>(&'a Clip, PixelRect);

impl Hash for ClipCoverageKey<'_> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "a key; saturates"
    )]
    fn hash<H: Hasher>(&self, state: &mut H) {
        let Self(clip, region) = self;
        ("clip coverage", region.width(), region.height()).hash(state);
        let point = |state: &mut H, p: &Offset| {
            [
                ((p.dx - region.x0 as f32) * 1024.0).round() as i64,
                ((p.dy - region.y0 as f32) * 1024.0).round() as i64,
            ]
            .hash(state);
        };
        for shape in clip.shapes() {
            for verb in shape.verbs() {
                match verb {
                    PathVerb::MoveTo(p) => {
                        0u8.hash(state);
                        point(state, p);
                    }
                    PathVerb::LineTo(p) => {
                        1u8.hash(state);
                        point(state, p);
                    }
                    PathVerb::CubicTo(a, b, c) => {
                        2u8.hash(state);
                        point(state, a);
                        point(state, b);
                        point(state, c);
                    }
                    PathVerb::Close => 3u8.hash(state),
                }
            }
            0xffu8.hash(state);
        }
    }
}

struct ClipMaskKey<'a>(&'a Clip, PixelRect);

impl Hash for ClipMaskKey<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        "clip".hash(state);
        self.1.hash(state);
        for shape in self.0.shapes() {
            hash_path(shape, state);
            0xffu8.hash(state);
        }
    }
}

/// The most mask texels one shape may put in the atlas. Above it the shape is
/// tessellated with hard edges instead. A shape is counted by its *edge*
/// ([`CELLS_FROM`]), so only one that is nothing but edges — a dense scribble
/// across a whole window — comes near.
const MAX_SHAPE_MASK_PIXELS: u64 = 1366 * 1024;

/// A shape spanning at least this many device pixels is cut into cells along
/// its edge ([`GpuSeam::shape_cells`]) instead of being one mask the size of
/// its bounding box. An icon stays whole: one quad and one mask, for fewer
/// texels than its cells' padding would save.
const CELLS_FROM: u64 = 128 * 128;

/// Frames a large shape's cut is remembered after its last use, as
/// [`crate::MaskAtlas`] remembers its masks.
const CELLS_KEPT: u64 = 4;

/// A large shape's pieces, at the position its key holds it at.
#[derive(Debug)]
struct Cells {
    solid: Vec<PixelRect>,
    /// How many masks the atlas holds for it: `cell_key(key, 0..partial)`.
    partial: usize,
    /// Too much edge to be worth masks; do not work that out again.
    too_much: bool,
    last_used: u64,
}

fn cell_key(shape: MaskKey, index: usize) -> MaskKey {
    MaskKey::of(&("cell", shape, index))
}

/// Where a shape's coverage comes from.
struct ShapeKey {
    key: MaskKey,
    /// What the coverage is made with: the draw's own transform, or for a
    /// shape that drifts the nearby one its mask is kept at.
    transform: Transform,
    /// Whole device pixels between where the atlas holds it and where it is.
    shift: (i32, i32),
    /// The part of a pixel a drifting shape's one mask is read off by.
    slide: Option<[f32; 2]>,
    /// The device pixels its coverage is made over: the region it is drawn
    /// in, or all of it when it is kept whole though part is out of sight.
    limit: PixelRect,
    /// Kept whole: not cut by the region.
    whole: bool,
    /// All the device pixels it can touch, in sight or not.
    reach: PixelRect,
}

impl ShapeKey {
    /// A slot put back where its shape is now.
    fn placed(&self, mut slot: MaskSlot) -> (MaskRef, PixelRect) {
        slot.device_x += self.shift.0;
        slot.device_y += self.shift.1;
        let mut rect = PixelRect {
            x0: slot.device_x,
            y0: slot.device_y,
            x1: slot.device_x + i32::try_from(slot.width).unwrap_or(i32::MAX),
            y1: slot.device_y + i32::try_from(slot.height).unwrap_or(i32::MAX),
        };
        let mut mask = MaskRef::from(slot);
        if let Some([dx, dy]) = self.slide {
            mask.offset = [mask.offset[0] + dx, mask.offset[1] + dy];
            (rect.x1, rect.y1) = (rect.x1 + 1, rect.y1 + 1);
        }
        (mask, rect)
    }
}

/// A shape's coverage, ready to draw.
#[derive(Default)]
struct Coverage {
    solid: Vec<PixelRect>,
    masked: Vec<(MaskRef, PixelRect)>,
}

impl Coverage {
    const fn masks(masked: Vec<(MaskRef, PixelRect)>) -> Self {
        Self {
            solid: Vec::new(),
            masked,
        }
    }
}

fn area_of(r: PixelRect) -> u64 {
    u64::from(r.width()) * u64::from(r.height())
}

/// Whether a shape spanning `spans` is cut into cells along its edge.
///
/// An outline that fits in one mask is not: the CPU has a quicker way to make
/// a stroke whole than to walk it cell by cell, and [`inked_runs`] then keeps
/// only its ink. One that does not fit had hard edges; its cells do fit.
fn in_cells(shape: SeamShape<'_>, spans: PixelRect) -> bool {
    let from = match shape {
        SeamShape::Stroke(..) => MAX_SHAPE_MASK_PIXELS + 1,
        SeamShape::Rect(_) | SeamShape::Fill(_) => CELLS_FROM,
    };
    !whole_masks() && area_of(spans) >= from
}

const fn moved(r: PixelRect, (dx, dy): (i32, i32)) -> PixelRect {
    PixelRect {
        x0: r.x0 + dx,
        y0: r.y0 + dy,
        x1: r.x1 + dx,
        y1: r.y1 + dy,
    }
}

/// The device pixels `shape` can reach, generously.
fn reach_of_shape(shape: SeamShape<'_>, transform: Transform) -> Rect {
    let linear = (transform.a.abs() + transform.c.abs()).max(transform.b.abs() + transform.d.abs());
    let local = match shape {
        SeamShape::Rect(r) => r,
        SeamShape::Fill(path) => path.bounds(),
        SeamShape::Stroke(path, stroke) => path.bounds().inflate(stroke.reach()),
    };
    transform.apply_rect(local).inflate(2.0 + linear)
}

/// `patch`'s bytes multiplied by the clip's over `region`, which holds it.
fn fold_clip(patch: &mut CoveragePatch, clip: &[u8], region: PixelRect) {
    let across = region.width() as usize;
    let left = usize::try_from(patch.x - region.x0).unwrap_or(0);
    let top = usize::try_from(patch.y - region.y0).unwrap_or(0);
    let width = patch.width as usize;
    for (y, row) in patch.alpha.chunks_exact_mut(width.max(1)).enumerate() {
        let from = (top + y) * across + left;
        let clip = clip.get(from..from + width).unwrap_or(&[]);
        for (x, byte) in row.iter_mut().enumerate() {
            let product = u16::from(*byte) * u16::from(clip.get(x).copied().unwrap_or(0));
            #[expect(clippy::cast_possible_truncation, reason = "<= 255")]
            let folded = ((product + 127) / 255) as u8;
            *byte = folded;
        }
    }
}

impl Planner {
    /// What a shape's coverage over `region` depends on, and nothing else, and
    /// where that coverage is kept and drawn. Asked once for every draw: it is
    /// also what notices a shape that drifts.
    fn shape_key(
        &mut self,
        shape: SeamShape<'_>,
        transform: Transform,
        region: PixelRect,
        spans: PixelRect,
        clip: &Clip,
        clipped: bool,
    ) -> ShapeKey {
        // **Translation-invariant when it can be.** A shape's coverage
        // depends on its geometry, the transform's linear part, the
        // sub-pixel phase of its position and — only where the clip cuts it —
        // the clip. Keyed by the absolute position, every scroll step missed
        // for every shape on screen and re-rasterised it on the CPU (85% of
        // the planner's time, ~13 ms a frame on the Redmi). Keyed by phase,
        // the same mask comes back one whole-pixel shift later, and is placed
        // there by moving the slot.
        //
        // **Keyed by the phase to a 1024th of a pixel, not by its bits.** A
        // page that rises into place on whole pixels is at 145.625, then
        // 144.625, and the two differ in their last bit, as any two sums of
        // the same fractions do. Keyed by the bits, every shape on the page
        // was made again on every frame of every page change (travelnn's
        // Leaves tab: 852 masks in its three quarters of a second, 5 to 12 ms
        // a frame of them on a desktop core). A mask is made where its shape
        // first is and drawn for one within a 2048th of a pixel of there,
        // which is an eighth of one step of an eight-bit edge.
        //
        // **A shaped clip folds its own coverage in**, so what the mask holds
        // depends on where the shape is in the clip. But not on where the two
        // are on the screen: a card sliding in with its page carries its clip
        // along. Such a mask is kept from the corner of the region it is cut
        // to (the clip's own cell), and is the same mask wherever that is.
        let free = !clipped;
        let fits = transform.tx.abs() < 1.0e6 && transform.ty.abs() < 1.0e6;
        #[expect(clippy::cast_possible_truncation, reason = "bounded above")]
        let parts = |v: f32| (f64::from(v) * 1024.0).round() as i64;
        let whole_of = |t: Transform| {
            #[expect(clippy::cast_possible_truncation, reason = "bounded above")]
            let whole = (
                parts(t.tx).div_euclid(1024) as i32,
                parts(t.ty).div_euclid(1024) as i32,
            );
            whole
        };
        let shift = fits.then(|| {
            if clipped {
                (region.x0, region.y0)
            } else {
                whole_of(transform)
            }
        });
        let linear_key = {
            let mut h = std::hash::DefaultHasher::new();
            shape_hash(shape, &mut h);
            [transform.a, transform.b, transform.c, transform.d]
                .map(f32::to_bits)
                .hash(&mut h);
            h.finish()
        };
        let contained = free && shift.is_some() && {
            let device = reach_of_shape(shape, transform);
            let r = region.to_rect();
            device.left >= r.left
                && device.top >= r.top
                && device.right <= r.right
                && device.bottom <= r.bottom
        };
        // **A shape that drifts keeps one mask, and the mask slides.** One that
        // floats, pulls or springs is at a new fraction of a pixel every frame,
        // and by its exact phase that is a new mask every frame: a letter
        // bobbing by ten pixels re-rasterised its fifty strokes thirty times a
        // second, 83 ms a frame on a Galaxy A04s. Its mask is made at a whole
        // pixel and read between its texels by the rest. One that stands
        // still, or moves by whole pixels, keeps its exact phase and its exact
        // pixels.
        //
        // One cut by the edge of what it is drawn in cannot slide: the cut
        // would go with it. It is drawn to the nearest quarter pixel, which is
        // what the shadows are kept by, and is a few masks.
        //
        // Nor does one too big to be one mask: it is cut into cells along its
        // edge ([`Self::shape_in_cells`]), and between two of those is
        // neither's texel. It goes by quarters of a pixel as well.
        // **One mostly in sight is kept whole.** A page sliding in is cut by
        // the screen's edge at a new place every frame, and by its cut every
        // shape that reaches the edge was a new mask every frame: travelnn's
        // map coming in from the side made a megapixel and a half of them a
        // frame, filled the atlas with masks drawn once and had a frame drawn
        // by the CPU when it ran out. Whole, it is one mask the scissor cuts,
        // and the same one for the row half under the bottom of a list as it
        // scrolls up. Not one that is mostly out of sight: a coastline that
        // leaves the screen is not rasterised to where it ends.
        let reach = PixelRect::round_out(reach_of_shape(shape, transform));
        let whole = contained
            || (free
                && shift.is_some()
                && area_of(reach) <= area_of(spans) * 4
                && area_of(reach) <= MAX_SHAPE_MASK_PIXELS);
        let slides = whole && area_of(reach) <= MAX_SHAPE_MASK_PIXELS;
        let mut transform = transform;
        let mut shift = shift;
        let mut slide = None;
        if free
            && shift.is_some()
            && self
                .motion
                .drifting(linear_key, [transform.tx, transform.ty])
        {
            let to = |v: f32| {
                if slides {
                    v.floor()
                } else {
                    (v * 4.0).round() / 4.0
                }
            };
            let (tx, ty) = (to(transform.tx), to(transform.ty));
            slide = slides.then_some([transform.tx - tx, transform.ty - ty]);
            (transform.tx, transform.ty) = (tx, ty);
            shift = Some(whole_of(transform));
        }
        let key = {
            let mut h = std::hash::DefaultHasher::new();
            "shape".hash(&mut h);
            linear_key.hash(&mut h);
            match shift {
                Some((ix, iy)) => {
                    let phase = [
                        parts(transform.tx) - i64::from(ix) * 1024,
                        parts(transform.ty) - i64::from(iy) * 1024,
                    ];
                    phase.hash(&mut h);
                    if clipped {
                        (region.width(), region.height()).hash(&mut h);
                        ClipCoverageKey(clip, region).hash(&mut h);
                    } else if whole {
                        "contained".hash(&mut h);
                    } else {
                        PixelRect {
                            x0: region.x0 - ix,
                            y0: region.y0 - iy,
                            x1: region.x1 - ix,
                            y1: region.y1 - iy,
                        }
                        .hash(&mut h);
                    }
                }
                None => {
                    [transform.tx, transform.ty].map(f32::to_bits).hash(&mut h);
                    region.hash(&mut h);
                    if clipped {
                        ClipMaskKey(clip, region).hash(&mut h);
                    }
                }
            }
            slide.is_some().hash(&mut h);
            MaskKey(h.finish())
        };
        let limit = if whole && !contained {
            PixelRect::round_out(reach_of_shape(shape, transform))
        } else {
            region
        };
        ShapeKey {
            key,
            transform,
            shift: shift.unwrap_or((0, 0)),
            slide,
            limit,
            whole,
            reach,
        }
    }

    /// The clip mask at `offset` over `region`, copied out of the atlas so
    /// that a build may write to it.
    fn clip_bytes(&self, offset: [f32; 2], region: PixelRect) -> Vec<u8> {
        let side = self.masks.side() as usize;
        let texels = self.masks.texels();
        let (w, h) = (region.width() as usize, region.height() as usize);
        let mut out = vec![0u8; w * h];
        #[expect(clippy::cast_possible_truncation, reason = "integral offsets")]
        let (ox, oy) = (offset[0] as i32, offset[1] as i32);
        for y in 0..h {
            for x in 0..w {
                let tx = usize::try_from(region.x0 + x as i32 - ox).ok();
                let ty = usize::try_from(region.y0 + y as i32 - oy).ok();
                if let (Some(tx), Some(ty)) = (tx, ty) {
                    if tx < side {
                        out[y * w + x] = texels.get(ty * side + tx).copied().unwrap_or(0);
                    }
                }
            }
        }
        out
    }

    /// The CPU renderer's own coverage for a non-analytic shape over
    /// `region`, multiplied by the clip mask the draw already carries, in the
    /// atlas. `None` when nothing is inked, there is too much of it to be
    /// worth it, or the atlas is full — the caller then falls back to
    /// hard-edged tessellation.
    ///
    /// The solid part is *not* multiplied by the clip: it draws under the
    /// clip's own mask, as any solid draw does.
    fn shape_mask(
        &mut self,
        shape: SeamShape<'_>,
        transform: Transform,
        region: PixelRect,
        clip: &Clip,
        clip_mask: Option<[f32; 2]>,
    ) -> Option<Coverage> {
        let spans = PixelRect::round_out(reach_of_shape(shape, transform)).intersect(region);
        if spans.is_empty() {
            return None;
        }
        let at = self.shape_key(shape, transform, region, spans, clip, clip_mask.is_some());
        // Whole when it slides: between two pieces is neither's texel.
        let extent = if at.whole { at.reach } else { spans };
        if at.slide.is_none() && in_cells(shape, extent) {
            return self.shape_in_cells(&at, shape, region, clip_mask);
        }
        if let Some(slot) = self.masks.get(at.key) {
            return Some(Coverage::masks(vec![at.placed(slot)]));
        }
        // Kept as pieces, and all of them still here.
        if let Some((pieces, used)) = self.pieces.get_mut(&at.key.0) {
            *used = self.motion.frame;
            let found: Option<Vec<_>> = (0..*pieces)
                .map(|i| self.masks.get(piece_key(at.key, i)).map(|s| at.placed(s)))
                .collect();
            if let Some(found) = found {
                return Some(Coverage::masks(found));
            }
        }
        let mut patch = self
            .seam
            .shape_coverage(shape, at.transform, at.limit.to_rect())?;
        if u64::from(patch.width) * u64::from(patch.height) > MAX_SHAPE_MASK_PIXELS {
            return None;
        }
        if let Some(offset) = clip_mask {
            fold_clip(&mut patch, &self.clip_bytes(offset, region), region);
        }
        let runs = (at.slide.is_none() && matches!(shape, SeamShape::Stroke(..)))
            .then(|| inked_runs(&patch.alpha, patch.width, patch.height))
            .flatten();
        let Some(runs) = runs else {
            let slot = self.insert_patch(at.key, patch, at.shift)?;
            return Some(Coverage::masks(vec![at.placed(slot)]));
        };
        let count = u32::try_from(runs.len()).unwrap_or(u32::MAX);
        self.pieces.insert(at.key.0, (count, self.motion.frame));
        let (x0, y0) = (patch.x - at.shift.0, patch.y - at.shift.1);
        runs.into_iter()
            .zip(0..)
            .map(|([x, y, w, h], i)| {
                let slot = self.masks.get_or_insert(piece_key(at.key, i), || {
                    let mut bytes = Vec::with_capacity((w * h) as usize);
                    for row in y..y + h {
                        let from = (row * patch.width + x) as usize;
                        bytes.extend_from_slice(&patch.alpha[from..from + w as usize]);
                    }
                    #[expect(clippy::cast_possible_wrap, reason = "inside a patch")]
                    let corner = (x0 + x as i32, y0 + y as i32);
                    Some((corner.0, corner.1, w, h, bytes))
                })?;
                Some(at.placed(slot))
            })
            .collect::<Option<Vec<_>>>()
            .map(Coverage::masks)
    }

    /// Put a patch in the atlas, held `shift` back from where it is.
    fn insert_patch(
        &mut self,
        key: MaskKey,
        patch: CoveragePatch,
        (sx, sy): (i32, i32),
    ) -> Option<MaskSlot> {
        self.masks.get_or_insert(key, || {
            Some((
                patch.x - sx,
                patch.y - sy,
                patch.width,
                patch.height,
                patch.alpha,
            ))
        })
    }

    /// [`Self::shape_mask`] for a large shape: masks along its edge, and
    /// rectangles for the solid middle.
    ///
    /// # Why
    ///
    /// The mask of a whole bounding box is right for an icon and ruinous for
    /// a map: a coast, a route, a ring drawn across a phone's screen each
    /// asked for a screenful of coverage, on the CPU, uploaded, then blended
    /// pixel by pixel where there is nothing to blend. What changes every
    /// frame — a map under a finger, a panel growing — never hits a cache, so
    /// it paid that every frame. See `vieww_paint`'s `geometry::sparse`.
    fn shape_in_cells(
        &mut self,
        at: &ShapeKey,
        shape: SeamShape<'_>,
        region: PixelRect,
        clip_mask: Option<[f32; 2]>,
    ) -> Option<Coverage> {
        let &ShapeKey { key, shift, .. } = at;
        let frame = self.motion.frame;
        if let Some(cells) = self.cells.get_mut(&key) {
            cells.last_used = frame;
            if cells.too_much {
                return None;
            }
            let slots: Option<Vec<MaskSlot>> = (0..cells.partial)
                .map(|i| self.masks.get(cell_key(key, i)))
                .collect();
            if let Some(slots) = slots {
                return Some(Coverage {
                    solid: cells.solid.iter().map(|r| moved(*r, shift)).collect(),
                    masked: slots.into_iter().map(|s| at.placed(s)).collect(),
                });
            }
        }
        let cut = self
            .seam
            .shape_cells(shape, at.transform, at.limit.to_rect());
        let texels: u64 = cut
            .partial
            .iter()
            .map(|p| u64::from(p.width) * u64::from(p.height))
            .sum();
        let too_much = texels > MAX_SHAPE_MASK_PIXELS;
        let back = (-shift.0, -shift.1);
        let solid: Vec<PixelRect> = cut
            .solid
            .iter()
            .map(|&(x0, y0, x1, y1)| PixelRect { x0, y0, x1, y1 })
            .collect();
        self.cells.insert(
            key,
            Cells {
                solid: solid.iter().map(|r| moved(*r, back)).collect(),
                partial: cut.partial.len(),
                too_much,
                last_used: frame,
            },
        );
        if too_much || (solid.is_empty() && cut.partial.is_empty()) {
            return None;
        }
        let clip = clip_mask.map(|offset| self.clip_bytes(offset, region));
        let mut masked = Vec::with_capacity(cut.partial.len());
        for (i, mut patch) in cut.partial.into_iter().enumerate() {
            if let Some(clip) = &clip {
                fold_clip(&mut patch, clip, region);
            }
            let slot = self.insert_patch(cell_key(key, i), patch, shift)?;
            masked.push(at.placed(slot));
        }
        Some(Coverage { solid, masked })
    }

    /// The mask for `clip`'s shapes over `region`. `None` only when the atlas
    /// is full; an empty region never reaches here.
    ///
    /// Keyed relative to the region, not to the screen: a list of round
    /// avatars has one of these a row, and by absolute position every scroll
    /// step missed for all of them. A row further down, or the same row a
    /// whole number of pixels on, is the same mask moved.
    fn clip_mask(&mut self, clip: &Clip, region: PixelRect) -> Option<MaskRef> {
        let key = MaskKey::of(&ClipCoverageKey(clip, region));
        let seam = &self.seam;
        let mut slot = self.masks.get_or_insert(key, || {
            let patch = seam.clip_mask(clip, region.to_rect())?;
            Some((
                patch.x - region.x0,
                patch.y - region.y0,
                patch.width,
                patch.height,
                patch.alpha,
            ))
        })?;
        slot.device_x += region.x0;
        slot.device_y += region.y0;
        Some(MaskRef::from(slot))
    }

    /// A shadow's coverage as pieces that together are the whole of it, each
    /// in the mask atlas (or solid). `Some(empty)` when it draws nothing,
    /// `None` when the atlas has no room.
    ///
    /// # Why pieces
    ///
    /// A card that changes size has a new shadow every frame, and blurring a
    /// 1100 by 620 one takes longer than the frame has (and three of them
    /// overflow the atlas). But a blurred rounded box is the same all along
    /// each edge and solid in the middle. So a large one is blurred **small**,
    /// with the same corners, edges and sub-pixel phases and whole pixels
    /// taken out of its middle, and those pixels are put back by repeating the
    /// middle row and column. Four border strips and a solid centre.
    ///
    /// The small shadow is checked to be flat where it is stretched; one that
    /// is not is blurred whole, as is an inset or a rotated one.
    fn shadow_pieces(
        &mut self,
        rect: Rect,
        radius: f32,
        shadow: &vieww_foundation::Shadow,
        transform: Transform,
        local_surface: Rect,
    ) -> Option<Vec<ShadowPiece>> {
        if let Some(pieces) = self.sliced_shadow(rect, radius, shadow, transform, local_surface) {
            return pieces;
        }
        // **A soft shadow blurred whole sits on the whole pixel.** One too
        // short to cut into corners and sides (a button under an 18-point
        // blur) is blurred whole for each quarter-pixel place it is drawn
        // at, and a page sliding in showed it at four: 60 ms of a Redmi Note
        // 7's frame each. Its size is untouched, so the most it moves is half
        // a pixel, which a blur of a quarter of its alpha keeps under a
        // level (`sliced_shadow` has the arithmetic).
        let scale = transform.a;
        let rect = if !shadow.is_inset
            && is_axis_aligned_uniform(transform)
            && scale > 0.0
            && transform.d > 0.0
            && shadow.blur * scale >= COARSE_SHADOW_FROM.max(f32::from(shadow.color.a) / 4.0)
        {
            let at = transform.apply(Offset::new(rect.left, rect.top));
            rect.translate(Offset::new(
                (at.dx.round() - at.dx) / scale,
                (at.dy.round() - at.dy) / transform.d,
            ))
        } else {
            rect
        };
        // **And is made whole wherever it shows.** A shadow larger than what
        // is in sight of it is cut to that before it is blurred, and keyed by
        // where it is: a card on a page that slides in was in sight a little
        // more each frame, and its shadow was blurred again for each. A
        // shadow of modest size is blurred whole once; the scissor shows what
        // is in sight, as it does for every other shadow.
        let whole = transform.apply_rect(shadow.bounds(rect)).inflate(2.0);
        let local_surface = if !shadow.is_inset
            && whole.area().is_finite()
            && whole.area() <= WHOLE_SHADOW_PIXELS
        {
            local_surface.union(whole)
        } else {
            local_surface
        };
        let placement = self
            .seam
            .shadow_placement(rect, radius, shadow, transform, local_surface);
        // Keyed by what the coverage depends on — the shape, the blur, the
        // sub-pixel phase — and not where it is: the same card one scroll
        // step on, or the next card down, is a hit.
        let key = MaskKey::of(&("shadow-coverage", placement.key));
        let slot = match self.masks.get(key) {
            Some(slot) => slot,
            None => {
                let blurring = std::time::Instant::now();
                let coverage = self.seam.shadow_coverage(&placement, radius, shadow);
                self.shadow_time += blurring.elapsed();
                let Some(coverage) = coverage else {
                    return Some(Vec::new());
                };
                self.masks.get_or_insert(key, || {
                    Some((
                        coverage.x,
                        coverage.y,
                        coverage.width,
                        coverage.height,
                        coverage.alpha,
                    ))
                })?
            }
        };
        Some(vec![ShadowPiece::of(key, slot, placement.shift)])
    }

    /// See [`Self::shadow_pieces`]. The outer `None` is "not one that can be
    /// sliced"; the inner answer is that function's own.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "device pixels, checked finite and positive"
    )]
    fn sliced_shadow(
        &mut self,
        rect: Rect,
        radius: f32,
        shadow: &vieww_foundation::Shadow,
        transform: Transform,
        local_surface: Rect,
    ) -> Option<Option<Vec<ShadowPiece>>> {
        /// Fewer pixels than this out of the middle save nothing.
        const WORTH_IT: i32 = 48;
        let scale = transform.a;
        if whole_masks()
            || shadow.is_inset
            || !is_axis_aligned_uniform(transform)
            || scale <= 0.0
            || transform.d <= 0.0
        {
            return None;
        }
        // From the caster's edge to where the shadow is flat: the blur's
        // reach (three boxes, about 1.4 of the blur), the corner and the
        // spread, with room to spare. Checked below, not trusted.
        let edge = (2.0 * shadow.blur + radius + 2.0 * shadow.spread.abs()) * scale + 4.0;
        let spare = |extent: f32| {
            let spare = extent * scale - (2.0 * edge + 3.0);
            if spare.is_finite() && spare >= WORTH_IT as f32 && spare < 1.0e6 {
                spare.floor() as i32
            } else {
                0
            }
        };
        let (kx, ky) = (spare(rect.width()), spare(rect.height()));
        if kx == 0 || ky == 0 {
            return None;
        }
        // Its size to a quarter of a pixel, as its place already is
        // (`shadow_placement`): a sheet that opens is a new height every
        // frame, and the corners of its shadow are four pictures and not one
        // a frame.
        //
        // **A wide blur, to the whole pixel, place and size.** A quarter of a
        // pixel either way is sixteen places and sixteen sizes, and a card
        // that rises and grows at once (Soma's answer, under a 34-point
        // blur) met a new pair most frames: its small shadow is 517 pixels
        // square there, blurred again for each, 15 to 45 ms of a Redmi Note
        // 7's frame while the card moved.
        //
        // Soft *enough*: the steepest a shadow falls is about its strength
        // over 2.8 of its blur a pixel, so a blur of half its alpha (in 255ths)
        // keeps a whole pixel's move under a level.
        let coarse = shadow.blur * scale >= COARSE_SHADOW_FROM.max(f32::from(shadow.color.a) / 2.0);
        let unit = if coarse { 1.0 } else { 4.0 };
        let left = |extent: f32, taken: i32| {
            ((extent * scale * unit).round() / unit - taken as f32) / scale
        };
        let (x, y) = if coarse {
            let at = transform.apply(Offset::new(rect.left, rect.top));
            (
                rect.left + (at.dx.round() - at.dx) / scale,
                rect.top + (at.dy.round() - at.dy) / transform.d,
            )
        } else {
            (rect.left, rect.top)
        };
        let small = Rect::new(
            x,
            y,
            x + left(rect.width(), kx),
            y + left(rect.height(), ky),
        );
        let placement = self
            .seam
            .shadow_placement(small, radius, shadow, transform, local_surface);
        let key = |part: u8| MaskKey::of(&("shadow-slice", placement.key, kx, ky, part));
        // Top, bottom, left, right.
        let keys = [0, 1, 2, 3].map(key);
        let mut slots = keys.map(|key| self.masks.get(key));
        if slots.iter().any(Option::is_none) {
            let held = self
                .corners
                .iter()
                .position(|(key, _)| *key == placement.key);
            let at = match held {
                Some(at) => at,
                None => {
                    let blurring = std::time::Instant::now();
                    let c = self.seam.shadow_coverage(&placement, radius, shadow);
                    self.shadow_time += blurring.elapsed();
                    let Some(c) = c else {
                        return Some(Some(Vec::new()));
                    };
                    if self.corners.len() >= CORNERS {
                        self.corners.remove(0);
                    }
                    self.corners.push((placement.key, c));
                    self.corners.len() - 1
                }
            };
            let c = &self.corners[at].1;
            let (w, h) = (c.width as usize, c.height as usize);
            let (cx, cy) = (w / 2, h / 2);
            if cx < 2 || cy < 2 || w - cx < 3 || h - cy < 3 {
                return None;
            }
            let at = |x: usize, y: usize| c.alpha[y * w + x];
            let flat = (0..h).all(|y| at(cx - 1, y) == at(cx, y) && at(cx, y) == at(cx + 1, y))
                && (0..w).all(|x| at(x, cy - 1) == at(x, cy) && at(x, cy) == at(x, cy + 1))
                && at(cx, cy) == 255;
            if !flat {
                return None;
            }
            let (kw, kh) = (kx as usize, ky as usize);
            let from = |i: usize, middle: usize, k: usize| {
                if i < middle {
                    i
                } else {
                    i.saturating_sub(k).max(middle)
                }
            };
            let part = |x0: usize, y0: usize, width: usize, height: usize| {
                let mut bytes = Vec::with_capacity(width * height);
                for y in y0..y0 + height {
                    let sy = from(y, cy, kh);
                    bytes.extend((x0..x0 + width).map(|x| at(from(x, cx, kw), sy)));
                }
                Some((
                    c.x + x0 as i32,
                    c.y + y0 as i32,
                    width as u32,
                    height as u32,
                    bytes,
                ))
            };
            let areas = [
                (0, 0, w + kw, cy),
                (0, cy + kh, w + kw, h - cy),
                (0, cy, cx, kh),
                (cx + kw, cy, w - cx, kh),
            ];
            for ((slot, key), (x, y, width, height)) in slots.iter_mut().zip(keys).zip(areas) {
                *slot = self.masks.get_or_insert(key, || part(x, y, width, height));
                if slot.is_none() {
                    return Some(None);
                }
            }
        }
        let mut pieces: Vec<ShadowPiece> = keys
            .into_iter()
            .zip(slots.into_iter().flatten())
            .map(|(key, slot)| ShadowPiece::of(key, slot, placement.shift))
            .collect();
        let (left, right) = (pieces[2].area, pieces[3].area);
        pieces.push(ShadowPiece {
            area: PixelRect {
                x0: left.x1,
                y0: left.y0,
                x1: right.x0,
                y1: left.y1,
            },
            coverage: None,
        });
        Some(Some(pieces))
    }

    /// One piece of a shadow, under one cell of its clip.
    fn plan_shadow(
        &mut self,
        piece: ShadowPiece,
        shadow: &vieww_foundation::Shadow,
        clip: &Clip,
        cell: Option<ClipCell>,
        local_surface: Rect,
    ) -> ShadowPlan {
        let patch = piece.area;
        // Read again for every piece: an insert since may have grown the
        // atlas, which moves nothing, and a fold below inserts.
        let slot = match piece.coverage {
            None => None,
            Some(key) => match self.masks.get(key) {
                Some(slot) => Some(slot),
                None => return ShadowPlan::Gap,
            },
        };
        // A plain rectangular clip carries no mask, so it is applied here, as
        // the scissor — `NativeRenderer`'s rule, rounded as it rounds it.
        // Until 2026-12 this path left it out, as the CPU renderer once had:
        // a card scrolled out of its list viewport kept painting its shadow
        // over the header above and the margin below.
        // The coverage is the shadow's whole extent, which can reach past
        // the surface by the blur's reach (the CPU renderer cuts it where it
        // draws it, as this does).
        let masked = cell.is_some_and(|cell| cell.masked);
        let (scissor, coverage, patch) = if !masked {
            let within = PixelRect::round_out(
                clip.bounds()
                    .map_or(local_surface, |b| b.intersect(local_surface)),
            );
            let visible = patch.intersect(cell.map_or(within, |cell| cell.rect.intersect(within)));
            if visible.is_empty() {
                return ShadowPlan::Nothing;
            }
            #[expect(clippy::cast_precision_loss, reason = "texel coordinates < 2^24")]
            let plain = slot.map(|slot| MaskRef {
                offset: [
                    (patch.x0 - slot.atlas_x as i32) as f32,
                    (patch.y0 - slot.atlas_y as i32) as f32,
                ],
            });
            (visible, plain, patch)
        } else {
            let region = clip_region(clip, patch, local_surface)
                .map(|region| cell.map_or(region, |cell| cell.rect.intersect(region)));
            let Some(region) = region.filter(|region| !region.is_empty()) else {
                return ShadowPlan::Nothing;
            };
            // **The clip, folded into the coverage** — `shape_mask`'s
            // multiply, for a coverage the atlas already holds: the
            // coverage's bytes and the clip's are read out of the atlas
            // (the blur is never recomputed on a miss) and inserted as one
            // mask. One mask where the pass had two is what makes a
            // clipped shadow a quad: a vertex carries a single mask slot.
            // The multiply rounds to the nearest 1/255 where the oracle
            // multiplies exactly in f32 — up to 1/255 apart, inside the
            // parity contract's 2/255.
            let key = {
                let mut h = std::hash::DefaultHasher::new();
                ("shadow-clipped", piece.coverage, patch.x0, patch.y0).hash(&mut h);
                ClipMaskKey(clip, region).hash(&mut h);
                MaskKey(h.finish())
            };
            let combined = match self.masks.get(key) {
                Some(slot) => slot,
                None => {
                    let Some(clip_ref) = self.clip_mask(clip, region) else {
                        return ShadowPlan::Gap;
                    };
                    // The clip's insert may have compacted or grown the
                    // atlas, which relocates the coverage; its slot is
                    // re-read so the multiply below addresses the texels
                    // the coverage occupies *now*. Device positions survive
                    // a move, atlas positions do not.
                    let coverage = match piece.coverage {
                        None => None,
                        Some(key) => match self.masks.get(key) {
                            Some(slot) => Some(slot),
                            None => return ShadowPlan::Gap,
                        },
                    };
                    let mut bytes = Vec::with_capacity((region.width() * region.height()) as usize);
                    {
                        let side = self.masks.side() as usize;
                        let texels = self.masks.texels();
                        let coverage_at = coverage.map(|coverage| {
                            [
                                (patch.x0 - coverage.atlas_x as i32) as f32,
                                (patch.y0 - coverage.atlas_y as i32) as f32,
                            ]
                        });
                        let read = |offset: [f32; 2], x: i32, y: i32| {
                            #[expect(clippy::cast_possible_truncation, reason = "integral offsets")]
                            let (ox, oy) = (offset[0] as i32, offset[1] as i32);
                            usize::try_from((y - oy) * side as i32 + (x - ox))
                                .ok()
                                .and_then(|i| texels.get(i).copied())
                                .unwrap_or(0)
                        };
                        for y in region.y0..region.y1 {
                            for x in region.x0..region.x1 {
                                let product = coverage_at
                                    .map_or(255, |at| u16::from(read(at, x, y)))
                                    * u16::from(read(clip_ref.offset, x, y));
                                #[expect(clippy::cast_possible_truncation, reason = "<= 255")]
                                let byte = ((product + 127) / 255) as u8;
                                bytes.push(byte);
                            }
                        }
                    }
                    match self.masks.get_or_insert(key, || {
                        Some((region.x0, region.y0, region.width(), region.height(), bytes))
                    }) {
                        Some(slot) => slot,
                        None => return ShadowPlan::Gap,
                    }
                }
            };
            #[expect(clippy::cast_possible_wrap, reason = "mask extents fit a frame")]
            let rect = PixelRect {
                x0: combined.device_x,
                y0: combined.device_y,
                x1: combined.device_x + combined.width as i32,
                y1: combined.device_y + combined.height as i32,
            };
            (rect, Some(MaskRef::from(combined)), rect)
        };
        let tint = shadow.color;
        let a = f32::from(tint.a) / 255.0;
        let color = [
            f32::from(tint.r) / 255.0 * a,
            f32::from(tint.g) / 255.0 * a,
            f32::from(tint.b) / 255.0 * a,
            a,
        ];
        ShadowPlan::Draw {
            patch,
            scissor,
            coverage,
            color,
        }
    }
}

/// `VIEWW_GPU_SHADOW_PASS=1`: every shadow stays its own post pass rather than
/// joining the geometry run (the A/B switch for the batching above).
fn shadow_as_pass() -> bool {
    static PASS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PASS.get_or_init(|| std::env::var("VIEWW_GPU_SHADOW_PASS").is_ok_and(|v| v.trim() == "1"))
}

/// Emit one fill, stroke, glyph run or image.
fn plan_primitive(
    out: &mut Builder,
    mut planner: Option<&mut Planner>,
    command: &Command,
    target: PixelRect,
    mask: [f32; 4],
) {
    let scissor = target.to_rect();
    match command {
        Command::FillRect {
            rect,
            paint,
            transform,
            ..
        } => {
            if paint.is_invisible() {
                return;
            }
            // A rect under an axis-aligned uniform transform is the one
            // shape whose edges can be covered analytically, and it is also
            // the most-drawn shape in the framework — every panel, card and
            // button background. Under any other transform the tessellated
            // path below is unchanged.
            if !rect.is_empty() && is_axis_aligned_uniform(*transform) {
                let device = device_rect(*rect, *transform);
                if !device.is_empty() {
                    emit_shape_painted(
                        out, planner, device, 0.0, *paint, *rect, *transform, scissor, mask,
                    );
                    return;
                }
            }
            if let Some(p) = planner.as_deref_mut() {
                let shape = SeamShape::Rect(*rect);
                if emit_covered(
                    out,
                    p,
                    shape,
                    *paint,
                    *rect,
                    *transform,
                    command.clip(),
                    target,
                    mask,
                ) {
                    return;
                }
            }
            // The rect is baked into a path under the transform's sub-pixel
            // phase alone, the whole-pixel shift added to the mesh after the
            // lookup — the FillPath site's own convention, for the same
            // reason: a rect that only moved by whole pixels is the same key.
            let (sx, sy) = device_shift(*transform);
            let phase = Transform {
                tx: transform.tx - sx,
                ty: transform.ty - sy,
                ..*transform
            };
            let path = rect_path(*rect, phase);
            let mut mesh = match planner.as_deref_mut() {
                Some(p) => p.tessellation.fill(&path, TOLERANCE),
                None => tessellate_fill(&path, TOLERANCE),
            };
            for p in &mut mesh.positions {
                *p = [p[0] + sx, p[1] + sy];
            }
            emit_painted(
                out,
                planner,
                &mesh.positions,
                &mesh.indices,
                *paint,
                *rect,
                *transform,
                scissor,
                mask,
            );
        }
        Command::FillPath {
            path,
            paint,
            transform,
            ..
        } => {
            if paint.is_invisible() {
                return;
            }
            // A rounded-rect path under an axis-aligned uniform transform:
            // recognised by reconstruction (see `as_rounded_rect`), covered
            // by the SDF rather than by triangles. This is the rounded card
            // that motivated the whole analytic path — the shape a premium
            // interface is made of.
            if is_axis_aligned_uniform(*transform) {
                if let Some((rect, radius)) = as_rounded_rect(path) {
                    if !rect.is_empty() {
                        let device = device_rect(rect, *transform);
                        let scale = transform.a.abs();
                        let radius = (radius * scale).max(0.0);
                        emit_shape_painted(
                            out, planner, device, radius, *paint, rect, *transform, scissor, mask,
                        );
                        return;
                    }
                }
            }
            // **A circle is a rounded rect that is all corner.** Drawn as any
            // other path it is a mask made on the CPU, and a new one every
            // time it moves by part of a pixel or changes size: the eye, the
            // sparks and the aura of one animated mark were twenty masks a
            // frame.
            if let Some((device, radius)) = device_circle(path, *transform, paint.gradient) {
                emit_shape_painted(
                    out,
                    planner,
                    device,
                    radius,
                    *paint,
                    path.bounds(),
                    *transform,
                    scissor,
                    mask,
                );
                return;
            }
            // And a ring is a circle with less of it: the pulse that spreads
            // from a mark is a new size, so a new mask, every frame.
            if paint.gradient.is_none() {
                if let Some((device, radius, width)) = device_ring(path, *transform) {
                    emit_ring(out, device, radius, width, paint.color, scissor, mask);
                    return;
                }
            }
            if let Some(p) = planner.as_deref_mut() {
                let shape = SeamShape::Fill(path);
                let bounds = path.bounds();
                if emit_covered(
                    out,
                    p,
                    shape,
                    *paint,
                    bounds,
                    *transform,
                    command.clip(),
                    target,
                    mask,
                ) {
                    return;
                }
            }
            // The transform is baked into the path before tessellating, so the
            // cache key is the device-space geometry — and the stroke's key
            // stays transform-free because its site tessellates in local space
            // instead. One convention per site, each for the cache's benefit.
            //
            // **Baked without the translation's whole-pixel part, which is
            // added to the mesh after the lookup.** The key is then the linear
            // part and the sub-pixel phase, so a fill moved by whole pixels —
            // a scroll — is the same key at every step and lyon runs once for
            // the whole scroll: the mask key's own trick, for the mesh. A fill
            // that reaches this fallback at all is the rare case, and a rare
            // case that misses on every scroll step is a rare case that keeps
            // paying for itself.
            let (sx, sy) = device_shift(*transform);
            let phase = Transform {
                tx: transform.tx - sx,
                ty: transform.ty - sy,
                ..*transform
            };
            let device_path = transformed(path, phase);
            let mut mesh = match planner.as_deref_mut() {
                Some(p) => p.tessellation.fill(&device_path, TOLERANCE),
                None => tessellate_fill(&device_path, TOLERANCE),
            };
            for p in &mut mesh.positions {
                *p = [p[0] + sx, p[1] + sy];
            }
            emit_painted(
                out,
                planner,
                &mesh.positions,
                &mesh.indices,
                *paint,
                path.bounds(),
                *transform,
                scissor,
                mask,
            );
        }
        Command::StrokePath {
            path,
            stroke,
            paint,
            transform,
            ..
        } => {
            if paint.is_invisible() || stroke.is_invisible() {
                return;
            }
            // **In local space, then transformed — as the CPU stroker does.**
            // Tessellating the already-transformed path used the stroke width
            // in *device* units, so under any scale (a 2x display, a zoomed
            // canvas) the GPU stroke came out a different width from the
            // CPU's; and dashes were not applied at all. Both are silent
            // wrongness, not gaps. The dash split is the CPU renderer's own
            // (`GpuSeam`'s `dashed_path`), in the same space it measures in.
            // `NativeRenderer`'s gradient box for a stroke, so a gradient
            // stroke maps its ramp over the same unit square.
            let bounds = path
                .bounds()
                .inflate(stroke.reach().max(stroke.width * 0.5 + 1.0));
            if let Some(p) = planner.as_deref_mut() {
                let shape = SeamShape::Stroke(path, stroke);
                if emit_covered(
                    out,
                    p,
                    shape,
                    *paint,
                    bounds,
                    *transform,
                    command.clip(),
                    target,
                    mask,
                ) {
                    return;
                }
            }
            let dashed = vieww_paint::native::dashed_path(path, &stroke.style.dash);
            let local = dashed.as_ref().unwrap_or(path);
            let scale = (transform.a * transform.d - transform.b * transform.c)
                .abs()
                .sqrt()
                .max(1e-3);
            // **Local space is what makes this a cache hit under a scroll**: the
            // key is the path and the stroke in the space the stroker works in,
            // with no transform folded into either, so the same sparkline
            // moving eight pixels a frame is the same key every frame and lyon
            // runs once for the whole scroll.
            let mut mesh = match planner.as_deref_mut() {
                Some(p) => p.tessellation.stroke(local, stroke, TOLERANCE / scale),
                None => tessellate_stroke(local, stroke, TOLERANCE / scale),
            };
            for p in &mut mesh.positions {
                let d = transform.apply(Offset::new(p[0], p[1]));
                *p = [d.dx, d.dy];
            }
            emit_painted(
                out,
                planner,
                &mesh.positions,
                &mesh.indices,
                *paint,
                bounds,
                *transform,
                scissor,
                mask,
            );
        }
        Command::DrawGlyphs { run, transform, .. } => match planner {
            Some(planner) => planner.plan_glyphs(out, run, *transform, scissor, mask),
            None => out.plan.note(Unsupported::Glyphs),
        },
        Command::DrawImage {
            rect,
            image,
            transform,
            ..
        } => match planner {
            Some(planner) => planner.plan_image(out, image, *rect, *transform, scissor, mask),
            None => out.plan.note(Unsupported::Image),
        },
        Command::PushLayer { .. } | Command::PopLayer | Command::DrawShadow { .. } => {
            unreachable!("handled by plan_with");
        }
    }
}

/// A non-analytic shape drawn as quads over its inked pixels, with the
/// CPU renderer's own coverage — clip included — in the mask atlas. This is
/// what antialiases a rotated rect, an arbitrary path and every stroke the
/// way `NativeRenderer` does: the edge *is* the CPU's edge, not a triangle
/// rasteriser's. `false` when the mask could not be made (see
/// [`Planner::shape_mask`]); the caller tessellates instead.
#[allow(clippy::too_many_arguments)]
fn emit_covered(
    out: &mut Builder,
    planner: &mut Planner,
    shape: SeamShape<'_>,
    paint: Paint,
    local_bounds: Rect,
    transform: Transform,
    clip: &Clip,
    target: PixelRect,
    mask: [f32; 4],
) -> bool {
    let clip_mask = (mask[2] > 0.5).then_some([mask[0], mask[1]]);
    let Some(coverage) = planner.shape_mask(shape, transform, target, clip, clip_mask) else {
        return false;
    };
    #[expect(clippy::cast_precision_loss, reason = "device pixels")]
    let corners = |r: &PixelRect| {
        let (x0, y0, x1, y1) = (r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32);
        [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    };
    const QUAD: [u32; 6] = [0, 1, 2, 0, 2, 3];
    let scissor = target.to_rect();
    if !coverage.solid.is_empty() {
        let positions: Vec<[f32; 2]> = coverage.solid.iter().flat_map(corners).collect();
        let indices: Vec<u32> = (0u32..)
            .step_by(4)
            .zip(&coverage.solid)
            .flat_map(|(base, _)| QUAD.map(|i| base + i))
            .collect();
        emit_painted(
            out,
            Some(&mut *planner),
            &positions,
            &indices,
            paint,
            local_bounds,
            transform,
            scissor,
            mask,
        );
    }
    for (at, inked) in &coverage.masked {
        emit_painted(
            out,
            Some(&mut *planner),
            &corners(inked),
            &QUAD,
            paint,
            local_bounds,
            transform,
            scissor,
            at.slot(),
        );
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn emit_painted(
    out: &mut Builder,
    planner: Option<&mut Planner>,
    positions: &[[f32; 2]],
    indices: &[u32],
    paint: Paint,
    local_bounds: Rect,
    transform: Transform,
    scissor: Rect,
    mask: [f32; 4],
) {
    if positions.is_empty() || indices.is_empty() {
        return;
    }
    let Some(gradient) = paint.gradient else {
        out.push_mesh(
            DrawConstants::solid(decoded_rgba(paint.color), mask),
            positions.iter().map(|p| (*p, [0.0; 2])),
            indices,
            scissor,
        );
        return;
    };
    let Some(planner) = planner else {
        out.plan.note(Unsupported::Gradient);
        return;
    };
    let Some(inverse) = transform.invert() else {
        // A degenerate transform covers no pixels.
        return;
    };
    let Some(row) = planner.ramps.row(&gradient) else {
        out.plan.note(Unsupported::Gradient);
        return;
    };
    let (params, kind) = gradient_params(gradient.geometry);
    let inv_w = 1.0 / local_bounds.width().max(1e-6);
    let inv_h = 1.0 / local_bounds.height().max(1e-6);
    #[expect(clippy::cast_precision_loss, reason = "ramp rows < 2^24")]
    let extra = [
        row as f32,
        f32::from(u8::from(gradient.dither())),
        kind,
        0.0,
    ];
    let constants = DrawConstants {
        color: [1.0; 4],
        uv_kind: [0.0, 0.0, material::GRADIENT, 0.0],
        params,
        extra,
        shape: [0.0; 4],
        mask,
    };
    out.push_mesh(
        constants,
        positions.iter().map(|p| {
            let local = inverse.apply(Offset::new(p[0], p[1]));
            (
                *p,
                [
                    (local.dx - local_bounds.left) * inv_w,
                    (local.dy - local_bounds.top) * inv_h,
                ],
            )
        }),
        indices,
        scissor,
    );
}

/// A gradient's geometry for the shader, and its kind (0 linear, 1 radial,
/// 2 sweep). Units are the paint's unit square, as `NativeRenderer` uses.
fn gradient_params(geometry: GradientGeometry) -> ([f32; 4], f32) {
    match geometry {
        GradientGeometry::Linear { start, end } => ([start.dx, start.dy, end.dx, end.dy], 0.0),
        GradientGeometry::Radial { center, radius } => ([center.dx, center.dy, radius, 0.0], 1.0),
        GradientGeometry::Sweep {
            center,
            start_angle,
            end_angle,
        } => ([center.dx, center.dy, start_angle, end_angle], 2.0),
    }
}

// ------------------------------------------------------ analytic shape fills
//
// The coverage contract above says every definition comes from the CPU
// renderer through `GpuSeam` — except this one, which is new arithmetic the
// CPU does not have: a signed-distance coverage for rects and rounded rects,
// so geometry edges stop being the one place the GPU is visibly worse than
// the CPU. It replaced nothing: tessellated edges rasterised hard, on every
// shape, everywhere, and `TRACKER.md`'s 2026-10-09 entry records the closure.

/// A transform this module can turn into an analytic shape: axis-aligned, so
/// a rect stays a rect in device space, and uniformly scaled, so a circle's
/// corner stays circular (an anisotropic scale would make it an ellipse, and
/// a rotation makes every edge oblique — both fall back to tessellation,
/// which is what they always had).
fn is_axis_aligned_uniform(transform: Transform) -> bool {
    const EPS: f32 = 1e-9;
    transform.b.abs() < EPS
        && transform.c.abs() < EPS
        && (transform.a.abs() - transform.d.abs()).abs() < EPS
        && transform.a.abs() > EPS
}

/// The device-space rect a `rect` becomes under an axis-aligned `transform`,
/// normalised so `left <= right` and `top <= bottom` (a flip is still a
/// rect).
fn device_rect(rect: Rect, transform: Transform) -> Rect {
    let a = transform.apply(Offset::new(rect.left, rect.top));
    let b = transform.apply(Offset::new(rect.right, rect.bottom));
    Rect::new(
        a.dx.min(b.dx),
        a.dy.min(b.dy),
        a.dx.max(b.dx),
        a.dy.max(b.dy),
    )
}

/// Recognise a path built by [`Path::rounded_rect`](vieww_foundation::Path::rounded_rect)
/// — including its radius-zero case, [`Path::rect`](vieww_foundation::Path::rect)
/// — and recover the `(rect, radius)` it was built from.
///
/// Reconstruction, not pattern-matching: the candidate `Path::rounded_rect`
/// for the recovered parameters is compared verb-for-verb and
/// point-for-point, so a path that merely looks similar (a different arc
/// constant, one extra segment, a rounded rect rotated in its own verbs)
/// fails rather than approximating. The reward for the strictness is that
/// the analytic emission can be exact rather than close.
fn as_rounded_rect(path: &Path) -> Option<(Rect, f32)> {
    let bounds = path.bounds();
    if bounds.is_empty() {
        return None;
    }
    // The first verb is the pen at `(left + radius, top)` — the one place
    // the radius is recorded in the geometry.
    let PathVerb::MoveTo(start) = *path.verbs().first()? else {
        return None;
    };
    let radius = (start.dx - bounds.left).max(0.0);
    same_geometry(path, &Path::rounded_rect(bounds, radius)).then_some((bounds, radius))
}

/// The device-space square and radius of a circle — a path built by
/// [`Path::arc`](vieww_foundation::Path::arc) as a whole turn — under a
/// transform that leaves it one. By reconstruction, as [`as_rounded_rect`] is.
///
/// Turned as well as moved and scaled when its paint is one colour; a
/// gradient's square turns with the transform and the quad's would not.
fn device_circle(
    path: &Path,
    transform: Transform,
    gradient: Option<vieww_foundation::Gradient>,
) -> Option<(Rect, f32)> {
    // A pen, four quarter arcs and a close: said first, because every path
    // that is not one asks too.
    let [PathVerb::MoveTo(start), PathVerb::CubicTo(..), PathVerb::CubicTo(..), PathVerb::CubicTo(..), PathVerb::CubicTo(..), PathVerb::Close] =
        path.verbs()
    else {
        return None;
    };
    let scale = similarity(transform)?;
    if gradient.is_some() && !is_axis_aligned_uniform(transform) {
        return None;
    }
    let bounds = path.bounds();
    let center = Offset::new(
        (bounds.left + bounds.right) * 0.5,
        (bounds.top + bounds.bottom) * 0.5,
    );
    let radius = start.dx - center.dx;
    if radius <= 0.0 || !same_geometry(path, &Path::arc(center, radius, 0.0, std::f32::consts::TAU))
    {
        return None;
    }
    let (at, r) = (transform.apply(center), radius * scale);
    Some((Rect::new(at.dx - r, at.dy - r, at.dx + r, at.dy + r), r))
}

/// How much `transform` scales by, when all it does is scale evenly, turn,
/// mirror and move: a circle stays one.
fn similarity(transform: Transform) -> Option<f32> {
    let scale = (transform.a * transform.a + transform.b * transform.b).sqrt();
    let near = |a: f32, b: f32| (a - b).abs() <= scale * 1e-4;
    let similar = (near(transform.a, transform.d) && near(transform.b, -transform.c))
        || (near(transform.a, -transform.d) && near(transform.b, transform.c));
    (similar && scale > 1e-9).then_some(scale)
}

/// The device-space square, radius and width of a whole ring — a path built
/// by [`Path::arc_ring`](vieww_foundation::Path::arc_ring) as a full turn —
/// as [`device_circle`] is of a circle.
fn device_ring(path: &Path, transform: Transform) -> Option<(Rect, f32, f32)> {
    let verbs = path.verbs();
    // Two closed circles of a pen and four quarters.
    if verbs.len() != 12 {
        return None;
    }
    let (PathVerb::MoveTo(outer), PathVerb::MoveTo(inner)) = (verbs[0], verbs[6]) else {
        return None;
    };
    let scale = similarity(transform)?;
    let bounds = path.bounds();
    let center = Offset::new(
        (bounds.left + bounds.right) * 0.5,
        (bounds.top + bounds.bottom) * 0.5,
    );
    let (radius, width) = (outer.dx - center.dx, outer.dx - inner.dx);
    if radius <= 0.0
        || width <= 0.0
        || width >= radius
        || !same_geometry(
            path,
            &Path::arc_ring(center, radius, width, 0.0, std::f32::consts::TAU),
        )
    {
        return None;
    }
    let (at, r) = (transform.apply(center), radius * scale);
    Some((
        Rect::new(at.dx - r, at.dy - r, at.dx + r, at.dy + r),
        r,
        width * scale,
    ))
}

/// One analytic ring, drawn as the four sides around what its hole surely
/// holds: the middle of a wide one is most of it and is nothing.
fn emit_ring(
    out: &mut Builder,
    rect: Rect,
    radius: f32,
    width: f32,
    color: Color,
    scissor: Rect,
    mask: [f32; 4],
) {
    let constants = DrawConstants {
        color: decoded_rgba(color),
        uv_kind: [radius, width, material::SHAPE_SOLID, 0.0],
        params: [0.0; 4],
        extra: [0.0; 4],
        shape: [rect.left, rect.top, rect.right, rect.bottom],
        mask,
    };
    let quad = rect.inflate(1.0);
    let half = (radius - width) * std::f32::consts::FRAC_1_SQRT_2 - 2.0;
    let sides = if half > 8.0 {
        let (cx, cy) = (
            (rect.left + rect.right) * 0.5,
            (rect.top + rect.bottom) * 0.5,
        );
        let hole = Rect::new(
            (cx - half).ceil(),
            (cy - half).ceil(),
            (cx + half).floor(),
            (cy + half).floor(),
        );
        vec![
            Rect::new(quad.left, quad.top, quad.right, hole.top),
            Rect::new(quad.left, hole.bottom, quad.right, quad.bottom),
            Rect::new(quad.left, hole.top, hole.left, hole.bottom),
            Rect::new(hole.right, hole.top, quad.right, hole.bottom),
        ]
    } else {
        vec![quad]
    };
    for r in sides {
        out.quad(
            constants,
            [
                ([r.left, r.top], [0.0; 2]),
                ([r.right, r.top], [0.0; 2]),
                ([r.right, r.bottom], [0.0; 2]),
                ([r.left, r.bottom], [0.0; 2]),
            ],
            scissor,
        );
    }
}

/// Recognise a path built by
/// [`Path::rounded_ring`](vieww_foundation::Path::rounded_ring) — every card's
/// border — and recover the `(rect, radius, width)` it was built from. By
/// reconstruction, as [`as_rounded_rect`] is.
fn as_rounded_ring(path: &Path) -> Option<(Rect, f32, f32)> {
    let PathVerb::MoveTo(outer) = *path.verbs().first()? else {
        return None;
    };
    let hole = 1 + path
        .verbs()
        .iter()
        .skip(1)
        .position(|verb| matches!(verb, PathVerb::MoveTo(_)))?;
    // The hole's top edge: the highest point of its outline.
    let inner_top = path.verbs()[hole..]
        .iter()
        .filter_map(|verb| match verb {
            PathVerb::MoveTo(at) | PathVerb::LineTo(at) | PathVerb::CubicTo(_, _, at) => {
                Some(at.dy)
            }
            PathVerb::Close => None,
        })
        .fold(f32::MAX, f32::min);
    let bounds = path.bounds();
    if bounds.is_empty() {
        return None;
    }
    let radius = (outer.dx - bounds.left).max(0.0);
    let width = inner_top - bounds.top;
    (width > 0.0 && same_geometry(path, &Path::rounded_ring(bounds, radius, width)))
        .then_some((bounds, radius, width))
}

/// Whether two paths are the same verbs at the same points, to a thousandth.
fn same_geometry(path: &Path, candidate: &Path) -> bool {
    let verbs = path.verbs();
    let expected = candidate.verbs();
    if verbs.len() != expected.len() {
        return false;
    }
    const EPS: f32 = 1e-3;
    let near = |a: Offset, b: Offset| (a.dx - b.dx).abs() < EPS && (a.dy - b.dy).abs() < EPS;
    for (verb, want) in verbs.iter().zip(expected) {
        match (verb, want) {
            (PathVerb::MoveTo(a), PathVerb::MoveTo(b))
            | (PathVerb::LineTo(a), PathVerb::LineTo(b)) => {
                if !near(*a, *b) {
                    return false;
                }
            }
            (PathVerb::CubicTo(a1, a2, a3), PathVerb::CubicTo(b1, b2, b3)) => {
                if !near(*a1, *b1) || !near(*a2, *b2) || !near(*a3, *b3) {
                    return false;
                }
            }
            (PathVerb::Close, PathVerb::Close) => {}
            _ => return false,
        }
    }
    true
}

/// The signed distance from `p` to a rounded rectangle, in the same units as
/// `p` — negative inside. The WGSL `shape_coverage` is this function, and
/// this is the one that can be tested: the scene tests below assert its
/// properties, and `vieww-hal`'s Vulkan parity suite asserts the *shader's*
/// pixels against it, so the two cannot drift apart silently.
#[must_use]
pub fn shape_distance(p: Offset, rect: Rect, radius: f32) -> f32 {
    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    let hx = ((rect.right - rect.left) * 0.5 - radius).max(0.0);
    let hy = ((rect.bottom - rect.top) * 0.5 - radius).max(0.0);
    let qx = (p.dx - cx).abs() - hx;
    let qy = (p.dy - cy).abs() - hy;
    let dx = qx.max(0.0);
    let dy = qy.max(0.0);
    // The corner distance plus the radius; for the straight-edge regions the
    // `max` zeroes one axis and this is the plain perpendicular distance.
    (dx * dx + dy * dy).sqrt() + qx.max(qy).min(0.0) - radius
}

/// Emit one analytic shape fill — a rounded rectangle whose coverage the
/// shader computes from [`shape_distance`] instead of from triangles.
///
/// The quad is the rect inflated by one device pixel, which is the whole of
/// the SDF's ramp: coverage is `clamp(0.5 - distance, 0, 1)`, so it is zero
/// one pixel outside the shape, one inside it, and linear between — the same
/// one-pixel band the CPU rasterizer's scanline coverage produces, which is
/// what makes the census's edge comparison meaningful rather than
/// best-effort.
///
/// Solid and gradient paints take the same path here as in
/// [`emit_painted`]: the gradient's per-fragment parameters and ramp row are
/// unchanged — only the coverage multiplier is new, and the shape's rect
/// rides in [`Vertex::shape`] where the tessellated gradient never looks.
#[allow(clippy::too_many_arguments)]
fn emit_shape_painted(
    out: &mut Builder,
    planner: Option<&mut Planner>,
    rect: Rect,
    radius: f32,
    paint: Paint,
    local_bounds: Rect,
    transform: Transform,
    scissor: Rect,
    mask: [f32; 4],
) {
    // One device pixel of ramp either side: the quad the SDF needs to have
    // a fragment in at all.
    let quad = rect.inflate(1.0);
    let shape = [rect.left, rect.top, rect.right, rect.bottom];

    let Some(gradient) = paint.gradient else {
        let constants = DrawConstants {
            color: decoded_rgba(paint.color),
            uv_kind: [radius, 0.0, material::SHAPE_SOLID, 0.0],
            params: [0.0; 4],
            extra: [0.0; 4],
            shape,
            mask,
        };
        // **An opaque shape is a flat interior and a thin rim.** Only the rim
        // has a partial pixel to compute or anything to blend with; the rest
        // is one colour, and is most of what a screen is made of.
        if paint.color.a == 255 && mask[2] < 0.5 {
            if let Some(core) = Core::of(rect, radius) {
                out.push_flat(constants.color, &core.rects(), scissor);
                for r in core.around(PixelRect::round_out(rect)) {
                    let r = r.to_rect();
                    out.quad(
                        constants,
                        [
                            ([r.left, r.top], [0.0; 2]),
                            ([r.right, r.top], [0.0; 2]),
                            ([r.right, r.bottom], [0.0; 2]),
                            ([r.left, r.bottom], [0.0; 2]),
                        ],
                        scissor,
                    );
                }
                return;
            }
        }
        out.quad(
            constants,
            [
                ([quad.left, quad.top], [0.0; 2]),
                ([quad.right, quad.top], [0.0; 2]),
                ([quad.right, quad.bottom], [0.0; 2]),
                ([quad.left, quad.bottom], [0.0; 2]),
            ],
            scissor,
        );
        return;
    };

    let Some(planner) = planner else {
        out.plan.note(Unsupported::Gradient);
        return;
    };
    let Some(inverse) = transform.invert() else {
        // A degenerate transform covers no pixels.
        return;
    };
    let Some(row) = planner.ramps.row(&gradient) else {
        out.plan.note(Unsupported::Gradient);
        return;
    };
    let (params, kind) = gradient_params(gradient.geometry);
    let inv_w = 1.0 / local_bounds.width().max(1e-6);
    let inv_h = 1.0 / local_bounds.height().max(1e-6);
    #[expect(clippy::cast_precision_loss, reason = "ramp rows < 2^24")]
    let extra = [
        row as f32,
        f32::from(u8::from(gradient.dither())),
        kind,
        0.0,
    ];
    let corner = |x: f32, y: f32| {
        let local = inverse.apply(Offset::new(x, y));
        (
            [x, y],
            [
                (local.dx - local_bounds.left) * inv_w,
                (local.dy - local_bounds.top) * inv_h,
            ],
        )
    };
    let constants = DrawConstants {
        color: [1.0; 4],
        uv_kind: [radius, 0.0, material::SHAPE_GRADIENT, 0.0],
        params,
        extra,
        shape,
        mask,
    };
    out.quad(
        constants,
        [
            corner(quad.left, quad.top),
            corner(quad.right, quad.top),
            corner(quad.right, quad.bottom),
            corner(quad.left, quad.bottom),
        ],
        scissor,
    );
}

impl Planner {
    /// One glyph run: colour glyphs first, then coverage glyphs.
    fn plan_glyphs(
        &mut self,
        out: &mut Builder,
        run: &vieww_foundation::GlyphRun,
        transform: Transform,
        scissor: Rect,
        mask: [f32; 4],
    ) {
        for glyph in run.glyphs.iter() {
            match self.seam.color_glyph(
                &run.font,
                glyph.id,
                run.origin,
                glyph.offset,
                run.size,
                transform,
            ) {
                Some(ColorGlyphParts::Layers(layers)) => {
                    for (layer_glyph, color) in layers {
                        self.plan_coverage_glyph(
                            out,
                            run,
                            layer_glyph,
                            glyph.offset,
                            color,
                            transform,
                            scissor,
                            mask,
                        );
                    }
                }
                Some(ColorGlyphParts::Bitmap { image, rect }) => {
                    self.plan_image(out, &image, rect, transform, scissor, mask);
                }
                None => {
                    self.plan_coverage_glyph(
                        out,
                        run,
                        glyph.id,
                        glyph.offset,
                        run.color,
                        transform,
                        scissor,
                        mask,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn plan_coverage_glyph(
        &mut self,
        out: &mut Builder,
        run: &vieww_foundation::GlyphRun,
        glyph_id: u16,
        offset: Offset,
        color: Color,
        transform: Transform,
        scissor: Rect,
        mask: [f32; 4],
    ) {
        let inked = match self
            .glyphs
            .glyph(&run.font, glyph_id, run.size, run.origin, offset, transform)
        {
            // No outline, or no pixels at this size: both are complete
            // renderings (a space draws nothing).
            GlyphAlpha::NoOutline | GlyphAlpha::Blank => return,
            GlyphAlpha::Inked(inked) => inked,
        };
        let key = AtlasKey {
            font: run.font.id(),
            glyph: glyph_id,
            size: run.size.to_bits(),
            transform: [transform.a, transform.b, transform.c, transform.d].map(f32::to_bits),
            // The rasteriser's own phase, not one worked out here. Upright
            // text on whole rows has one vertical phase wherever it is; worked
            // out from the position it had a new one on every frame of a
            // scroll or an entrance, so the atlas took every glyph on screen
            // again each time, filled up, and sent the frame to the CPU.
            phase: inked.phase(),
        };
        let slot = match self.atlas.get(&key) {
            Some(slot) => Some(slot),
            None => {
                let bytes = inked.alpha();
                self.atlas
                    .insert(key, inked.width(), inked.height(), &bytes)
            }
        };
        let Some(slot) = slot else {
            // A word with a letter missing looks like a font bug; report it.
            out.plan.note(Unsupported::Glyphs);
            return;
        };
        #[expect(clippy::cast_precision_loss, reason = "device pixels")]
        let (x0, y0) = (inked.x() as f32, inked.y() as f32);
        #[expect(clippy::cast_precision_loss, reason = "device pixels")]
        let (x1, y1) = (x0 + slot.width as f32, y0 + slot.height as f32);
        #[expect(clippy::cast_precision_loss, reason = "texel coordinates")]
        let fetch = [
            inked.x() as f32 - slot.x as f32,
            inked.y() as f32 - slot.y as f32,
        ];
        let constants = DrawConstants {
            color: decoded_rgba(color),
            uv_kind: [fetch[0], fetch[1], material::GLYPH, 0.0],
            params: [0.0; 4],
            extra: [0.0; 4],
            shape: [0.0; 4],
            mask,
        };
        out.quad(
            constants,
            [
                ([x0, y0], [0.0; 2]),
                ([x1, y0], [0.0; 2]),
                ([x1, y1], [0.0; 2]),
                ([x0, y1], [0.0; 2]),
            ],
            scissor,
        );
    }

    /// An image quad under its transform, sampled per fragment exactly as
    /// `NativeRenderer::paint_image` samples: bilinear on premultiplied texels,
    /// clamped to the image, blended between two mip levels when minified.
    fn plan_image(
        &mut self,
        out: &mut Builder,
        image: &vieww_foundation::Image,
        rect: Rect,
        transform: Transform,
        scissor: Rect,
        mask: [f32; 4],
    ) {
        if rect.width() <= 0.0 || rect.height() <= 0.0 || image.width() == 0 || image.height() == 0
        {
            return;
        }
        let Some(ratio) = vieww_paint::native::minification_ratio(image, rect, transform) else {
            return;
        };
        let patch = |slot: ImageSlot| {
            #[expect(clippy::cast_precision_loss, reason = "texel coordinates")]
            let p = [
                slot.x as f32,
                slot.y as f32,
                slot.width as f32,
                slot.height as f32,
            ];
            p
        };
        let placing = std::time::Instant::now();
        let (lower, upper, frac) = if ratio >= 2.0 {
            let chain = self.seam.image_mips(image);
            if chain.is_empty() {
                (image.clone(), image.clone(), 0.0)
            } else {
                #[expect(clippy::cast_precision_loss, reason = "short chains")]
                let max_level = chain.len() as f32;
                let level = ratio.log2().clamp(0.0, max_level).min(max_level);
                let lower = level.floor();
                let frac = level - lower;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "0..=len"
                )]
                let li = lower as usize;
                let lower_image = if li == 0 {
                    image.clone()
                } else {
                    chain[li - 1].clone()
                };
                let upper_image = chain[li.min(chain.len() - 1)].clone();
                (lower_image, upper_image, frac)
            }
        } else {
            (image.clone(), image.clone(), 0.0)
        };
        let Some(lower_slot) = self.images.insert(&lower) else {
            out.plan.note(Unsupported::Image);
            return;
        };
        let upper_slot = if frac > 0.0 {
            match self.images.insert(&upper) {
                Some(slot) => slot,
                None => {
                    out.plan.note(Unsupported::Image);
                    return;
                }
            }
        } else {
            lower_slot
        };
        self.image_time += placing.elapsed();
        // `insert` may have grown the atlas; slots keep their texel positions,
        // so re-reading is unnecessary — `x`/`y` are stable.
        let params = patch(lower_slot);
        let extra = patch(upper_slot);
        let mask = [mask[0], mask[1], mask[2], frac];
        let corner = |local: [f32; 2]| {
            let p = transform.apply(Offset::new(
                rect.left + local[0] * rect.width(),
                rect.top + local[1] * rect.height(),
            ));
            ([p.dx, p.dy], local)
        };
        let constants = DrawConstants {
            color: [1.0; 4],
            uv_kind: [0.0, 0.0, material::IMAGE, 0.0],
            params,
            extra,
            shape: [0.0; 4],
            mask,
        };
        out.quad(
            constants,
            [
                corner([0.0, 0.0]),
                corner([1.0, 0.0]),
                corner([1.0, 1.0]),
                corner([0.0, 1.0]),
            ],
            scissor,
        );
    }
}

/// Curve flattening tolerance, in device pixels. See `tessellate`.
const TOLERANCE: f32 = 0.25;

/// Straight-alpha RGBA in 0..1, as the f32s the shader's arithmetic wants:
/// `k/255` per channel, decoded here exactly as every backend's UNORM8
/// vertex attribute used to decode it — the constants table carries the
/// numbers directly now, and they are the numbers that were computed then.
fn decoded_rgba(color: Color) -> [f32; 4] {
    [
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    ]
}

/// A rectangle as a closed path, with the command's transform applied.
fn rect_path(rect: Rect, transform: Transform) -> Path {
    let mut path = Path::new();
    path.move_to(transform.apply(Offset::new(rect.left, rect.top)));
    path.line_to(transform.apply(Offset::new(rect.right, rect.top)));
    path.line_to(transform.apply(Offset::new(rect.right, rect.bottom)));
    path.line_to(transform.apply(Offset::new(rect.left, rect.bottom)));
    path.close();
    path
}

/// A transform's translation, as its whole-pixel part: the part a mesh
/// tessellated without it is the same mesh at, moved. `(0.0, 0.0)` when the
/// translation is not a small finite number, where no shift is worth keying
/// around.
///
/// The fill sites bake `transform - shift` into the path before the
/// tessellation cache, and add `shift` to the mesh's positions after it, so
/// the key holds the linear part and the sub-pixel phase alone — a fill
/// scrolled by whole pixels is the same key at every step. The mask key
/// ([`Planner::shape_mask`]) splits the translation the same way, for the
/// same reason.
fn device_shift(transform: Transform) -> (f32, f32) {
    let (tx, ty) = (transform.tx.floor(), transform.ty.floor());
    if tx.abs() < 1.0e6 && ty.abs() < 1.0e6 {
        (tx, ty)
    } else {
        (0.0, 0.0)
    }
}

/// `path` with `transform` applied to every point.
fn transformed(path: &Path, transform: Transform) -> Path {
    if transform.is_identity() {
        return path.clone();
    }
    let mut out = Path::new();
    for verb in path.verbs() {
        match *verb {
            PathVerb::MoveTo(p) => {
                out.move_to(transform.apply(p));
            }
            PathVerb::LineTo(p) => {
                out.line_to(transform.apply(p));
            }
            PathVerb::CubicTo(a, b, c) => {
                out.cubic_to(transform.apply(a), transform.apply(b), transform.apply(c));
            }
            PathVerb::Close => {
                out.close();
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use vieww_foundation::{Gradient, Image, ImageFilter, Shadow};
    use vieww_paint::Stroke;

    /// The 45-degree rotation the tests below use — clippy's `approx_constant`
    /// is right that spelling the constant out is a worse `0.707…` than the
    /// name is, so it lives here once with the name it deserves.
    const INV_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;

    fn solid(scene: &mut Scene, rect: Rect, color: Color, clip: Clip) {
        scene.push_command(Command::FillRect {
            rect,
            paint: Paint::solid(color),
            transform: Transform::IDENTITY,
            clip,
        });
    }

    fn opaque() -> Color {
        Color::rgba(10, 20, 30, 255)
    }

    fn layer(scene: &mut Scene, alpha: f32, blend: BlendMode, filter: ImageFilter, clip: Clip) {
        scene.push_command(Command::PushLayer {
            bounds: Rect::new(0.0, 0.0, 50.0, 50.0),
            alpha,
            blend,
            clip,
            filter,
        });
    }

    fn rounded_clip() -> Clip {
        let mut clip = Clip::NONE;
        clip.add_rect(Rect::new(0.0, 0.0, 10.0, 10.0));
        let mut shape = Path::new();
        shape.move_to(Offset::new(0.0, 0.0));
        shape.cubic_to(
            Offset::new(10.0, 0.0),
            Offset::new(10.0, 10.0),
            Offset::new(0.0, 10.0),
        );
        shape.close();
        clip.add_path(shape);
        clip
    }

    #[test]
    fn an_empty_scene_plans_to_nothing_and_is_complete() {
        let plan = plan(&Scene::default(), 100.0, 100.0);
        assert!(plan.is_complete());
        assert_eq!(plan.draw_call_count(), 0);
        assert!(plan.steps.is_empty());
    }

    #[test]
    fn a_rectangle_becomes_two_triangles_in_one_draw_step() {
        let mut scene = Scene::default();
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            opaque(),
            Clip::NONE,
        );
        let plan = plan(&scene, 100.0, 100.0);
        assert_eq!(plan.triangle_count(), 2);
        assert_eq!(plan.draw_call_count(), 1);
        assert_eq!(
            plan.steps,
            vec![Step::Draw {
                first_run: 0,
                run_count: 1
            }]
        );
    }

    // ------------------------------------------------ analytic shape emission

    /// The one fill a whole interface is mostly made of: a rect, planned as
    /// the analytic shape rather than as tessellated triangles.
    #[test]
    fn a_rect_fill_is_an_analytic_shape_not_a_tessellation() {
        let mut scene = Scene::default();
        solid(
            &mut scene,
            Rect::new(10.0, 20.0, 30.0, 40.0),
            opaque(),
            Clip::NONE,
        );
        let plan = plan(&scene, 100.0, 100.0);

        assert_eq!(plan.triangle_count(), 2, "one quad, no tessellation");
        assert!(plan
            .vertices
            .iter()
            .all(|v| plan.draw_constants(v).uv_kind[2] == material::SHAPE_SOLID));
        // The shape the shader measures against is the rect itself…
        assert!(plan
            .vertices
            .iter()
            .all(|v| plan.draw_constants(v).shape == [10.0, 20.0, 30.0, 40.0]));
        // …and the quad carrying it is that rect inflated by the one-pixel
        // ramp, because outside that the SDF's coverage is identically zero
        // and a fragment there would be wasted.
        let xs: [f32; 4] = std::array::from_fn(|i| plan.vertices[i].position[0]);
        let ys: [f32; 4] = std::array::from_fn(|i| plan.vertices[i].position[1]);
        assert_eq!(xs.iter().cloned().fold(f32::MAX, f32::min), 9.0);
        assert_eq!(xs.iter().cloned().fold(f32::MIN, f32::max), 31.0);
        assert_eq!(ys.iter().cloned().fold(f32::MAX, f32::min), 19.0);
        assert_eq!(ys.iter().cloned().fold(f32::MIN, f32::max), 41.0);
        // A rect has no corners to round.
        assert!(plan
            .vertices
            .iter()
            .all(|v| plan.draw_constants(v).uv_kind[0] == 0.0));
    }

    /// A scale is still a shape — the rect and its (zero) radius are in
    /// device units, and a 2× display doubles both.
    #[test]
    fn a_scaled_rect_scales_the_shape_not_just_the_quad() {
        let mut scene = Scene::default();
        scene.push_command(Command::FillRect {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            paint: Paint::solid(opaque()),
            transform: Transform {
                a: 2.0,
                b: 0.0,
                c: 0.0,
                d: 2.0,
                tx: 5.0,
                ty: 5.0,
            },
            clip: Clip::NONE,
        });
        let plan = plan(&scene, 100.0, 100.0);
        assert!(plan
            .vertices
            .iter()
            .all(|v| plan.draw_constants(v).shape == [5.0, 5.0, 25.0, 25.0]));
    }

    /// The rounded card: the path `Path::rounded_rect` builds is recognised,
    /// and its radius reaches the shader in device units.
    #[test]
    fn a_rounded_rect_fill_is_recognised_and_planned_as_a_shape() {
        let mut scene = Scene::default();
        let rect = Rect::new(10.0, 10.0, 50.0, 40.0);
        scene.push_command(Command::FillPath {
            path: Path::rounded_rect(rect, 6.0),
            paint: Paint::solid(opaque()),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        let plan = plan(&scene, 100.0, 100.0);

        assert_eq!(plan.triangle_count(), 2);
        assert!(plan
            .vertices
            .iter()
            .all(|v| plan.draw_constants(v).uv_kind[2] == material::SHAPE_SOLID));
        assert!(plan
            .vertices
            .iter()
            .all(|v| plan.draw_constants(v).shape == [10.0, 10.0, 50.0, 40.0]));
        assert!(plan
            .vertices
            .iter()
            .all(|v| (plan.draw_constants(v).uv_kind[0] - 6.0).abs() < 1e-6));
    }

    /// `path` rebuilt verb-for-verb through the public builders, with the
    /// first cubic's middle control point nudged by half a pixel — the shape
    /// of a rounded rect with the geometry of one, and not one.
    fn nudged_impostor(path: &Path) -> Path {
        let mut out = Path::new();
        let mut nudged = false;
        for verb in path.verbs() {
            match *verb {
                PathVerb::MoveTo(p) => {
                    out.move_to(p);
                }
                PathVerb::LineTo(p) => {
                    out.line_to(p);
                }
                PathVerb::CubicTo(a, mut b, c) => {
                    if !nudged {
                        b.dx += 0.5;
                        b.dy += 0.5;
                        nudged = true;
                    }
                    out.cubic_to(a, b, c);
                }
                PathVerb::Close => {
                    out.close();
                }
            }
        }
        out
    }

    /// Recognition is reconstruction, not vibes: a path that is *almost* a
    /// rounded rect — one control point nudged — is not one, and takes the
    /// tessellated path every arbitrary path always took.
    #[test]
    fn a_path_that_is_almost_but_not_a_rounded_rect_tessellates() {
        let rect = Rect::new(10.0, 10.0, 50.0, 40.0);
        let impostor = nudged_impostor(&Path::rounded_rect(rect, 6.0));
        let mut scene = Scene::default();
        scene.push_command(Command::FillPath {
            path: impostor,
            paint: Paint::solid(opaque()),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        let plan = plan(&scene, 100.0, 100.0);
        assert!(plan
            .vertices
            .iter()
            .all(|v| plan.draw_constants(v).uv_kind[2] == material::SOLID));
    }

    /// A rotation is not axis-aligned, so the shape falls back — the
    /// tessellated material is still there and still correct for everything
    /// the analytic path cannot express.
    #[test]
    fn a_rotated_rect_falls_back_to_the_tessellated_material() {
        let mut scene = Scene::default();
        scene.push_command(Command::FillRect {
            rect: Rect::new(10.0, 10.0, 30.0, 20.0),
            paint: Paint::solid(opaque()),
            transform: Transform {
                a: INV_SQRT_2,
                b: INV_SQRT_2,
                c: -INV_SQRT_2,
                d: INV_SQRT_2,
                tx: 0.0,
                ty: 0.0,
            },
            clip: Clip::NONE,
        });
        let plan = plan(&scene, 100.0, 100.0);
        assert!(plan
            .vertices
            .iter()
            .all(|v| plan.draw_constants(v).uv_kind[2] == material::SOLID));
    }

    // ------------------------------------------------------------- the SDF

    /// The SDF's shape contract: negative inside, positive outside, zero on
    /// the boundary — and exactly perpendicular distance on the straight
    /// edges, which is what makes the one-pixel coverage ramp agree with the
    /// CPU rasterizer's analytic edge coverage there.
    #[test]
    fn the_signed_distance_is_signed_and_exactly_perpendicular_on_edges() {
        let rect = Rect::new(10.0, 20.0, 50.0, 60.0);
        let radius = 8.0;

        // Deep inside: negative.
        assert!(shape_distance(Offset::new(30.0, 40.0), rect, radius) < -1.0);
        // Deep outside: positive.
        assert!(shape_distance(Offset::new(0.0, 0.0), rect, radius) > 1.0);
        // On a straight edge: exactly zero, and exactly the perpendicular
        // distance just inside and out.
        assert!((shape_distance(Offset::new(30.0, 20.0), rect, radius)).abs() < 1e-6);
        assert!((shape_distance(Offset::new(30.0, 18.0), rect, radius) - 2.0).abs() < 1e-6);
        assert!((shape_distance(Offset::new(30.0, 22.0), rect, radius) + 2.0).abs() < 1e-6);
        // On the straight part of the left edge too.
        assert!((shape_distance(Offset::new(10.0, 40.0), rect, radius)).abs() < 1e-6);
    }

    /// The corner arc is a true quarter circle: a point on the arc's centre
    /// path is at distance `-radius`-ish inside, and the arc centre itself
    /// (the point the radius pivots around) is exactly `radius` inside.
    #[test]
    fn the_corner_distance_is_measured_from_the_arc_centre() {
        let rect = Rect::new(0.0, 0.0, 40.0, 30.0);
        let radius = 5.0;
        // The top-right arc's centre.
        let centre = Offset::new(35.0, 5.0);
        assert!((shape_distance(centre, rect, radius) + radius).abs() < 1e-6);
        // A point on the arc itself: zero.
        let on_arc = Offset::new(35.0 + radius * INV_SQRT_2, 5.0 - radius * INV_SQRT_2);
        assert!(shape_distance(on_arc, rect, radius).abs() < 1e-5);
    }

    /// A radius larger than half the shorter side is clamped by the
    /// constructor; the SDF never sees it. But the SDF's own degenerate
    /// regime — a rect narrower than `2 * radius` — must still behave: the
    /// straight-edge segments vanish and the shape becomes a capsule.
    #[test]
    fn a_radius_larger_than_the_shape_stays_finite_and_monotone() {
        let rect = Rect::new(0.0, 0.0, 10.0, 40.0);
        let radius = 20.0;
        for x in [-5.0, 0.0, 5.0, 10.0, 15.0] {
            for y in [-5.0, 0.0, 20.0, 40.0, 45.0] {
                let d = shape_distance(Offset::new(x, y), rect, radius);
                assert!(d.is_finite(), "({x}, {y})");
            }
        }
        // The mid-line is the deepest inside, either side of it is shallower.
        let mid = shape_distance(Offset::new(5.0, 20.0), rect, radius);
        let off = shape_distance(Offset::new(5.0, 10.0), rect, radius);
        assert!(mid < off);
    }

    // ------------------------------------------- a clip's mask while it moves

    /// A round avatar in a scrolling list: its clip's mask is made once per
    /// sub-pixel phase and then moved, and where it lands is where it was made
    /// for.
    #[test]
    fn a_round_clip_that_scrolls_keeps_its_mask() {
        let avatar = |y: f32| {
            let rect = Rect::new(33.0, y, 143.0, y + 110.0);
            let mut clip = Clip::NONE;
            clip.add_path(Path::rounded_rect(rect, 55.0));
            let mut scene = Scene::default();
            scene.push_command(Command::FillRect {
                rect,
                paint: Paint::solid(Color::rgb(200, 40, 40)),
                transform: Transform::IDENTITY,
                clip,
            });
            scene
        };
        // What each pixel of the plan's masked quads reads, by its row from
        // the avatar's top.
        let read = |planner: &Planner, plan: &ScenePlan, top: i32| {
            let side = planner.mask_atlas().side() as usize;
            let mut out = std::collections::BTreeMap::new();
            for (run, quad) in plan.runs.iter().flat_map(|r| {
                let ix = &plan.indices[r.first_index as usize..][..r.index_count as usize];
                ix.chunks(6).map(move |q| (r, q))
            }) {
                let corner = |i: usize| plan.vertices[quad[i] as usize];
                let mask = plan.constants[corner(0).draw as usize].mask;
                let area = PixelRect::round_out(Rect::new(
                    corner(0).position[0],
                    corner(0).position[1],
                    corner(2).position[0],
                    corner(2).position[1],
                ))
                .intersect(PixelRect::round_out(run.scissor.expect("a clip")));
                for y in area.y0..area.y1 {
                    for x in area.x0..area.x1 {
                        let texel = if mask[2] > 0.5 {
                            let (u, v) = (x - mask[0] as i32, y - mask[1] as i32);
                            planner.mask_atlas().texels()[v as usize * side + u as usize]
                        } else {
                            255
                        };
                        out.insert((x, y - top), texel);
                    }
                }
            }
            out
        };
        let mut planner = Planner::new();
        let plan = planner.plan(&avatar(40.75), 400.0, 900.0);
        let made = planner.mask_atlas().len();
        let first = read(&planner, &plan, 40);
        assert!(made > 0 && first.values().any(|&a| a > 0 && a < 255));
        for step in 1..30 {
            let y = 40.75 + 22.0 * step as f32;
            let plan = planner.plan(&avatar(y), 400.0, 900.0);
            assert_eq!(planner.mask_atlas().len(), made, "step {step} made another");
            assert!(read(&planner, &plan, y as i32) == first, "step {step}");
        }
        // Another phase is another mask.
        let _ = planner.plan(&avatar(41.0), 400.0, 900.0);
        assert!(planner.mask_atlas().len() > made);
    }

    /// A photo tile leaving a scrolling grid: the list's edge cuts its
    /// corners a little more each frame, and they stay the masks they were
    /// whole. And what is drawn of them is what the CPU draws.
    #[test]
    fn a_round_clip_the_lists_edge_cuts_keeps_its_masks() {
        let window = Rect::new(0.0, 100.0, 400.0, 900.0);
        let tile = |y: f32| {
            let rect = Rect::new(20.5, y, 200.5, y + 180.0);
            let mut clip = Clip::NONE;
            clip.add_rect(window);
            clip.add_path(Path::rounded_rect(rect, 10.0));
            let mut scene = Scene::default();
            scene.push_command(Command::FillRect {
                rect,
                paint: Paint::solid(Color::rgb(200, 40, 40)),
                transform: Transform::IDENTITY,
                clip,
            });
            scene
        };
        let mut planner = Planner::new();
        let _ = planner.plan(&tile(300.0), 400.0, 900.0);
        let made = planner.mask_atlas().len();
        assert!(made > 0);
        // Out through the top, and in through the bottom, a pixel at a time
        // across the corners.
        for step in 0..40 {
            let _ = planner.plan(&tile(98.0 - step as f32), 400.0, 900.0);
            let _ = planner.plan(&tile(722.0 + step as f32), 400.0, 900.0);
            assert_eq!(planner.mask_atlas().len(), made, "step {step} made another");
        }
        // The same picture as with a mask of just what shows.
        let cut = planner.plan(&tile(92.0), 400.0, 900.0);
        let mut fresh = Planner::new();
        let whole = WHOLE_MASKS.with(|w| {
            w.set(true);
            let plan = fresh.plan(&tile(92.0), 400.0, 900.0);
            w.set(false);
            plan
        });
        assert!(cut.is_complete() && whole.is_complete());
        assert!(
            replay(&planner, &cut, 400, 900, Color::WHITE)
                == replay(&fresh, &whole, 400, 900, Color::WHITE)
        );
    }

    // ------------------------------------------------ the opaque interior

    /// The three facts the flat pipeline rests on, over a spread of sizes,
    /// phases and radii: the core and what is around it tile the shape's pixels
    /// exactly once, every core pixel is wholly inside, and no pixel the shape
    /// touches is left out of the two.
    #[test]
    #[expect(clippy::cast_precision_loss, reason = "small test coordinates")]
    fn a_shapes_core_is_wholly_inside_and_tiles_with_its_rim() {
        let mut some = 0;
        for (l, t) in [(0.0, 0.0), (3.25, 7.5), (10.9, 2.01), (-20.4, -9.0)] {
            for (w, h) in [(300.0, 64.0), (90.5, 91.25), (200.0, 30.0), (66.6, 130.0)] {
                for radius in [0.0, 0.5, 11.0, 14.0, 32.0, 45.0, 500.0] {
                    let rect = Rect::new(l, t, l + w, t + h);
                    let radius: f32 = f32::min(radius, w.min(h) / 2.0);
                    let Some(core) = Core::of(rect, radius) else {
                        continue;
                    };
                    some += 1;
                    let outer = PixelRect::round_out(rect);
                    let rim: Vec<_> = core.around(outer).collect();
                    for y in outer.y0 - 2..outer.y1 + 2 {
                        for x in outer.x0 - 2..outer.x1 + 2 {
                            let has =
                                |r: &PixelRect| x >= r.x0 && x < r.x1 && y >= r.y0 && y < r.y1;
                            let inside = core.rects().iter().filter(|r| has(r)).count();
                            let around = rim.iter().filter(|r| has(r)).count();
                            assert_eq!(
                                inside + around,
                                usize::from(has(&outer)),
                                "{rect:?} r{radius}: ({x}, {y})"
                            );
                            let d = shape_distance(
                                Offset::new(x as f32 + 0.5, y as f32 + 0.5),
                                rect,
                                radius,
                            );
                            if inside == 1 {
                                assert!(d <= -0.5 + 1e-4, "{rect:?} r{radius}: ({x}, {y}) {d}");
                            } else if around == 0 {
                                assert!(d >= 0.5 - 1e-4, "{rect:?} r{radius}: ({x}, {y}) {d}");
                            }
                        }
                    }
                }
            }
        }
        assert!(some > 50, "only {some} shapes had a core");
    }

    #[test]
    fn a_shape_with_no_sane_core_has_none() {
        for (rect, radius) in [
            (Rect::new(0.0, 0.0, 20.0, 20.0), 0.0),
            (Rect::new(0.0, 0.0, 100.0, 100.0), 50.0),
            (Rect::new(0.0, 0.0, f32::INFINITY, 100.0), 0.0),
            (Rect::new(f32::NAN, 0.0, 100.0, 100.0), 0.0),
            (Rect::new(0.0, 0.0, 100.0, 100.0), f32::NAN),
        ] {
            assert_eq!(Core::of(rect, radius), None, "{rect:?} {radius}");
        }
    }

    /// Only an opaque, unmasked, single-colour fill has a flat run.
    #[test]
    fn only_opaque_unmasked_fills_are_flat() {
        let flat = |color: Color, clip: Clip| {
            let mut scene = Scene::default();
            scene.push_command(Command::FillRect {
                rect: Rect::new(10.0, 10.0, 190.0, 190.0),
                paint: Paint::solid(color),
                transform: Transform::IDENTITY,
                clip,
            });
            let plan = Planner::new().plan(&scene, 200.0, 200.0);
            plan.runs.iter().any(|r| r.flat)
        };
        let mut shaped = Clip::NONE;
        shaped.add_path(vieww_foundation::Path::rounded_rect(
            Rect::new(40.0, 40.0, 160.0, 160.0),
            60.0,
        ));
        assert!(flat(Color::rgb(9, 9, 9), Clip::NONE));
        assert!(!flat(Color::rgba(9, 9, 9, 254), Clip::NONE));
        assert!(!flat(Color::rgb(9, 9, 9), shaped));
    }

    // ------------------------------------------------- the rounded-rect probe

    #[test]
    fn rounded_rect_paths_are_recognised_and_impostors_are_not() {
        let rect = Rect::new(0.0, 0.0, 40.0, 30.0);
        assert_eq!(
            as_rounded_rect(&Path::rounded_rect(rect, 6.0)),
            Some((rect, 6.0))
        );
        // Radius zero is Path::rect, and it is recognised too.
        assert_eq!(
            as_rounded_rect(&Path::rect(rect)),
            Some((Rect::new(0.0, 0.0, 40.0, 30.0), 0.0))
        );
        // A circle is a rounded rect taken to its limit: recognised, with
        // the radius the constructor clamped it to.
        assert_eq!(
            as_rounded_rect(&Path::rounded_rect(Rect::new(0.0, 0.0, 40.0, 40.0), 100.0)),
            Some((Rect::new(0.0, 0.0, 40.0, 40.0), 20.0))
        );

        // Not rounded rects: an open path, a triangle, an impostor.
        let open = {
            let source = Path::rounded_rect(rect, 6.0);
            let mut out = Path::new();
            for verb in source.verbs() {
                match *verb {
                    PathVerb::MoveTo(p) => {
                        out.move_to(p);
                    }
                    PathVerb::LineTo(p) => {
                        out.line_to(p);
                    }
                    PathVerb::CubicTo(a, b, c) => {
                        out.cubic_to(a, b, c);
                    }
                    PathVerb::Close => {}
                }
            }
            out
        };
        assert_eq!(as_rounded_rect(&open), None);

        let mut triangle = Path::new();
        triangle.move_to(Offset::new(0.0, 0.0));
        triangle.line_to(Offset::new(10.0, 0.0));
        triangle.line_to(Offset::new(5.0, 10.0));
        triangle.close();
        assert_eq!(as_rounded_rect(&triangle), None);

        let nudged = nudged_impostor(&Path::rounded_rect(rect, 6.0));
        assert_eq!(as_rounded_rect(&nudged), None);
    }

    #[test]
    fn shapes_sharing_a_scissor_collapse_into_one_run() {
        let mut scene = Scene::default();
        for i in 0..20i32 {
            let x = i as f32 * 4.0;
            solid(
                &mut scene,
                Rect::new(x, 0.0, x + 3.0, 3.0),
                opaque(),
                Clip::NONE,
            );
        }
        let plan = plan(&scene, 200.0, 100.0);
        assert_eq!(plan.draw_call_count(), 1, "20 unclipped fills, one draw");
        assert_eq!(plan.triangle_count(), 40);
    }

    #[test]
    fn a_change_of_clip_starts_a_new_run() {
        let mut clipped = Clip::NONE;
        clipped.add_rect(Rect::new(0.0, 0.0, 5.0, 5.0));
        let mut scene = Scene::default();
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        solid(&mut scene, r, opaque(), Clip::NONE);
        solid(&mut scene, r, opaque(), clipped.clone());
        solid(&mut scene, r, opaque(), clipped);
        solid(&mut scene, r, opaque(), Clip::NONE);
        let plan = plan(&scene, 100.0, 100.0);
        assert_eq!(plan.draw_call_count(), 3);
    }

    #[test]
    fn every_run_addresses_indices_that_exist_and_steps_cover_every_run_once() {
        let mut clipped = Clip::NONE;
        clipped.add_rect(Rect::new(2.0, 2.0, 8.0, 8.0));
        let mut scene = Scene::default();
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            opaque(),
            Clip::NONE,
        );
        layer(
            &mut scene,
            0.5,
            BlendMode::Normal,
            ImageFilter::NONE,
            Clip::NONE,
        );
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            opaque(),
            clipped,
        );
        scene.push_command(Command::PopLayer);
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            opaque(),
            Clip::NONE,
        );

        let plan = plan(&scene, 100.0, 100.0);
        let mut covered = 0;
        for run in &plan.runs {
            assert_eq!(run.index_count % 3, 0);
            assert!(run.first_index as usize + run.index_count as usize <= plan.indices.len());
            covered += run.index_count as usize;
        }
        assert_eq!(covered, plan.indices.len());
        let mut next = 0;
        for step in &plan.steps {
            if let Step::Draw {
                first_run,
                run_count,
            } = step
            {
                assert_eq!(*first_run, next, "draw steps address runs in order");
                next += run_count;
            }
        }
        assert_eq!(next, plan.runs.len());
    }

    /// [`Planner::fade_without_layers`]: a layer that only fades opens no
    /// target; what is in it carries the fade, and is no longer opaque.
    #[test]
    fn a_group_asked_to_fade_without_a_layer_fades_its_contents() {
        let mut scene = Scene::default();
        layer(
            &mut scene,
            0.5,
            BlendMode::Normal,
            ImageFilter::NONE,
            Clip::NONE,
        );
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            opaque(),
            Clip::NONE,
        );
        // A layer inside it that needs its target keeps it, and is laid over
        // at its own alpha times the fade it is inside.
        layer(
            &mut scene,
            0.5,
            BlendMode::Multiply,
            ImageFilter::NONE,
            Clip::NONE,
        );
        solid(
            &mut scene,
            Rect::new(20.0, 20.0, 30.0, 30.0),
            opaque(),
            Clip::NONE,
        );
        scene.push_command(Command::PopLayer);
        scene.push_command(Command::PopLayer);
        // After the group, a draw is whole again.
        solid(
            &mut scene,
            Rect::new(40.0, 40.0, 50.0, 50.0),
            opaque(),
            Clip::NONE,
        );

        let mut planner = Planner::new();
        planner.fade_without_layers(true);
        let plan = planner.plan(&scene, 100.0, 100.0);
        assert!(plan.is_complete());
        let alphas: Vec<f32> = plan.constants.iter().map(|c| c.color[3]).collect();
        assert_eq!(alphas, [0.5, 1.0, 1.0], "{:?}", plan.steps);
        assert!(!plan.runs[0].flat, "a faded draw is not opaque");
        let layers: Vec<f32> = plan
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::PopLayer { alpha, .. } => Some(*alpha),
                _ => None,
            })
            .collect();
        assert_eq!(layers, [0.25], "one target, for the layer that blends");

        // Unasked, the group is drawn exactly, as it always was.
        let exact = Planner::new().plan(&scene, 100.0, 100.0);
        assert_eq!(exact.offscreen_step_count(), 2);
    }

    /// A layer with no room, or no strength, is not given a target.
    #[test]
    fn a_layer_nothing_of_which_can_show_is_not_drawn() {
        let mut scene = Scene::default();
        layer(
            &mut scene,
            0.001,
            BlendMode::Normal,
            ImageFilter::NONE,
            Clip::NONE,
        );
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            opaque(),
            Clip::NONE,
        );
        scene.push_command(Command::PopLayer);
        solid(
            &mut scene,
            Rect::new(40.0, 40.0, 50.0, 50.0),
            opaque(),
            Clip::NONE,
        );
        let plan = plan(&scene, 100.0, 100.0);
        assert!(plan.is_complete());
        assert_eq!(plan.offscreen_step_count(), 0);
        assert_eq!(plan.constants.len(), 1, "only what is outside it is drawn");
    }

    #[test]
    fn a_group_opacity_layer_is_an_offscreen_pass_not_folded_alpha() {
        // Folding the group alpha into each child is wrong wherever children
        // overlap: two opaque squares at 50% group opacity are uniformly 50%,
        // not 75% where they cross. The CPU renderer composites the group.
        let mut scene = Scene::default();
        layer(
            &mut scene,
            0.5,
            BlendMode::Normal,
            ImageFilter::NONE,
            Clip::NONE,
        );
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            opaque(),
            Clip::NONE,
        );
        solid(
            &mut scene,
            Rect::new(5.0, 5.0, 15.0, 15.0),
            opaque(),
            Clip::NONE,
        );
        scene.push_command(Command::PopLayer);

        let plan = plan(&scene, 100.0, 100.0);
        assert!(plan.is_complete());
        assert_eq!(plan.target_depth, 1);
        assert!(plan
            .vertices
            .iter()
            .all(|v| plan.draw_constants(v).color[3] == 1.0));
        match plan.steps.as_slice() {
            [Step::PushLayer {
                rect,
                backdrop: None,
            }, Step::Draw { .. }, Step::PopLayer {
                alpha,
                composite,
                blend,
                ..
            }] => {
                assert_eq!(
                    *rect,
                    PixelRect {
                        x0: 0,
                        y0: 0,
                        x1: 50,
                        y1: 50
                    }
                );
                assert!((alpha - 0.5).abs() < 1e-6);
                assert_eq!(*blend, BlendMode::Normal);
                assert_eq!(
                    *composite,
                    Some(PixelRect {
                        x0: 0,
                        y0: 0,
                        x1: 15,
                        y1: 15
                    })
                );
            }
            other => panic!("unexpected steps: {other:?}"),
        }
    }

    #[test]
    fn an_opaque_normal_layer_needs_no_target_but_still_confines_its_children() {
        let mut scene = Scene::default();
        layer(
            &mut scene,
            1.0,
            BlendMode::Normal,
            ImageFilter::NONE,
            Clip::NONE,
        );
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 80.0, 80.0),
            opaque(),
            Clip::NONE,
        );
        scene.push_command(Command::PopLayer);
        let plan = plan(&scene, 100.0, 100.0);
        assert_eq!(plan.target_depth, 0);
        assert_eq!(plan.offscreen_step_count(), 0);
        assert_eq!(plan.runs[0].scissor, Some(Rect::new(0.0, 0.0, 50.0, 50.0)));
    }

    #[test]
    fn every_blend_mode_and_filter_is_planned_not_reported() {
        for blend in [
            BlendMode::Multiply,
            BlendMode::Screen,
            BlendMode::Xor,
            BlendMode::Luminosity,
        ] {
            for filter in [
                ImageFilter::NONE,
                ImageFilter::blur(4.0),
                ImageFilter::backdrop_blur(3.0),
            ] {
                let mut scene = Scene::default();
                layer(&mut scene, 0.8, blend, filter, Clip::NONE);
                solid(
                    &mut scene,
                    Rect::new(10.0, 10.0, 20.0, 20.0),
                    opaque(),
                    Clip::NONE,
                );
                scene.push_command(Command::PopLayer);
                let plan = plan(&scene, 100.0, 100.0);
                assert!(
                    plan.is_complete(),
                    "{blend:?} {filter:?}: {:?}",
                    plan.unsupported
                );
                let pop = plan
                    .steps
                    .iter()
                    .find(|s| matches!(s, Step::PopLayer { .. }))
                    .unwrap();
                let Step::PopLayer {
                    blend: b,
                    filter: f,
                    composite,
                    ..
                } = pop
                else {
                    unreachable!()
                };
                assert_eq!(*b, blend);
                if filter.backdrop {
                    assert!(
                        f.is_none(),
                        "a backdrop filter runs at push, never again at pop"
                    );
                    assert_eq!(
                        *composite,
                        Some(PixelRect {
                            x0: 0,
                            y0: 0,
                            x1: 50,
                            y1: 50
                        })
                    );
                } else if filter.blur_sigma > 0.0 {
                    let r = f.unwrap().box_radius.unwrap() as i32;
                    assert_eq!(
                        *composite,
                        Some(
                            PixelRect {
                                x0: 10 - 3 * r,
                                y0: 10 - 3 * r,
                                x1: 20 + 3 * r,
                                y1: 20 + 3 * r
                            }
                            .intersect(PixelRect {
                                x0: 0,
                                y0: 0,
                                x1: 50,
                                y1: 50
                            })
                        ),
                        "the blur grows the composited region by its reach"
                    );
                }
            }
        }
    }

    #[test]
    fn layers_deeper_than_the_target_limit_are_reported_once_each() {
        let mut scene = Scene::default();
        for _ in 0..(MAX_TARGET_DEPTH + 3) {
            layer(
                &mut scene,
                0.9,
                BlendMode::Normal,
                ImageFilter::NONE,
                Clip::NONE,
            );
        }
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            opaque(),
            Clip::NONE,
        );
        for _ in 0..(MAX_TARGET_DEPTH + 3) {
            scene.push_command(Command::PopLayer);
        }
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            opaque(),
            Clip::NONE,
        );
        let plan = plan(&scene, 100.0, 100.0);
        assert_eq!(plan.unsupported.get(&Unsupported::Layer), Some(&1));
        assert!(plan.target_depth < MAX_TARGET_DEPTH);
        assert_eq!(
            plan.runs.len(),
            1,
            "planning resumes after the skipped stack"
        );
    }

    #[test]
    fn a_clipped_rotated_shape_is_one_quad_whose_mask_already_holds_the_clip() {
        let mut scene = Scene::default();
        scene.push_command(Command::FillRect {
            rect: Rect::new(0.0, 0.0, 12.0, 12.0),
            paint: Paint::solid(Color::RED),
            transform: Transform::rotate(0.4),
            clip: rounded_clip(),
        });
        let mut planner = Planner::new();
        let plan = planner.plan(&scene, 100.0, 100.0);
        assert!(plan.is_complete(), "{:?}", plan.unsupported);
        assert_eq!(plan.vertices.len(), 4);
        // The clip's own mask and the shape's (clip multiplied in).
        assert_eq!(planner.mask_atlas().len(), 2);
        // A second frame of the same scene builds nothing new.
        let version = planner.mask_atlas().version();
        let again = planner.plan(&scene, 100.0, 100.0);
        assert_eq!(again.vertices, plan.vertices);
        assert_eq!(planner.mask_atlas().version(), version);
    }

    #[test]
    fn a_shape_too_big_for_a_mask_is_tessellated_rather_than_dropped() {
        let mut scene = Scene::default();
        scene.push_command(Command::FillPath {
            path: comb(),
            paint: Paint::solid(Color::RED),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        let mut planner = Planner::new();
        let plan = planner.plan(&scene, 3000.0, 3000.0);
        assert!(plan.is_complete());
        assert!(!plan.vertices.is_empty());
        assert!(
            plan.vertices
                .iter()
                .all(|v| plan.draw_constants(v).mask[2] == 0.0),
            "tessellated, no mask"
        );
        assert_eq!(planner.mask_atlas().len(), 0);
    }

    /// A fill that is edge all over: teeth ten pixels apart across 2400x1400,
    /// more mask than [`MAX_SHAPE_MASK_PIXELS`] however it is cut.
    fn comb() -> Path {
        let mut comb = Path::new();
        comb.move_to(Offset::new(0.0, 1380.0));
        for tooth in 0..240_u8 {
            let x = f32::from(tooth) * 10.0;
            comb.line_to(Offset::new(x + 4.0, 20.0));
            comb.line_to(Offset::new(x + 9.0, 1380.0));
        }
        comb.close();
        comb
    }

    /// The shapes a map, a chart and a sheet of glass are made of, at a
    /// phone's size: each is the CPU renderer's picture, edge included, from
    /// masks that follow the edge.
    #[test]
    fn a_large_shape_is_the_same_picture_from_masks_along_its_edge() {
        let (w, h) = (700_u32, 900_u32);
        let mut coast = Path::new();
        coast.move_to(Offset::new(60.3, 120.7));
        for i in 1..40_u8 {
            let a = f32::from(i) / 40.0 * std::f32::consts::TAU;
            let r = 1.0 + 0.12 * (a * 7.0).sin();
            coast.line_to(Offset::new(
                350.0 - 290.0 * r * a.cos(),
                450.0 - 380.0 * r * (a + 0.4).sin(),
            ));
        }
        coast.close();
        let mut arc = Path::new();
        arc.move_to(Offset::new(40.0, 820.0)).cubic_to(
            Offset::new(90.0, 60.0),
            Offset::new(640.0, 40.0),
            Offset::new(660.0, 700.0),
        );
        let dashes =
            vieww_paint::StrokeStyle::rounded().dash(vieww_foundation::Dash::new([14.0, 12.0]));
        let mut rounded = Clip::NONE;
        rounded.add_path(Path::rounded_rect(
            Rect::new(20.0, 30.0, 680.0, 870.0),
            48.0,
        ));
        let fill = |path: &Path, clip: &Clip, transform| Command::FillPath {
            path: path.clone(),
            paint: Paint::solid(Color::rgba(180, 60, 30, 200)),
            transform,
            clip: clip.clone(),
        };
        let stroke = |style, clip: &Clip| Command::StrokePath {
            path: arc.clone(),
            stroke: Stroke::new(5.0).styled(style),
            paint: Paint::solid(Color::rgba(10, 90, 110, 160)),
            transform: Transform::IDENTITY,
            clip: clip.clone(),
        };
        let here = Transform::translate(Offset::new(0.37, 0.61));
        let cases = [
            ("a coast", fill(&coast, &Clip::NONE, here)),
            ("a coast in a rounded frame", fill(&coast, &rounded, here)),
            (
                "a route",
                stroke(vieww_paint::StrokeStyle::rounded(), &Clip::NONE),
            ),
            ("a dashed route", stroke(dashes.clone(), &Clip::NONE)),
            ("a dashed route in a frame", stroke(dashes, &rounded)),
            (
                "a leaning panel",
                Command::FillRect {
                    rect: Rect::new(150.0, 100.0, 600.0, 640.0),
                    paint: Paint::solid(Color::rgba(30, 40, 160, 220)),
                    transform: Transform::rotate(0.2),
                    clip: Clip::NONE,
                },
            ),
        ];
        for (what, command) in cases {
            let mut scene = Scene::default();
            scene.push_command(command);
            let (worst, planner) = against_the_oracle(&scene, w, h);
            assert!(worst <= 2, "{what}: off by {worst}/255");
            let texels = planner.mask_atlas().used_texels();
            assert!(
                texels * 3 < u64::from(w * h),
                "{what}: {texels} texels of mask"
            );
        }
    }

    /// Where cutting along the edge meets sliding one mask: a shape that
    /// drifts slides whole while it fits in one mask, and is cut into cells
    /// once it does not. Both are the CPU's picture, and neither is made again
    /// every frame.
    #[test]
    fn a_large_shape_that_drifts_is_kept_whole_or_in_cells() {
        let blob = |size: f32| {
            let mut blob = Path::new();
            blob.move_to(Offset::new(0.0, size * 0.1));
            blob.line_to(Offset::new(size, 0.0));
            blob.line_to(Offset::new(size * 0.6, size));
            blob.close();
            blob
        };
        for (what, size, cells) in [("one mask", 300.0, false), ("cells", 1500.0, true)] {
            let mut planner = Planner::new();
            let mut versions = std::collections::BTreeSet::new();
            for frame in 0..40_u8 {
                let mut scene = Scene::default();
                scene.push_command(Command::FillPath {
                    path: blob(size),
                    paint: Paint::solid(opaque()),
                    transform: Transform::translate(Offset::new(
                        40.0,
                        40.0 + f32::from(frame) * 0.37,
                    )),
                    clip: Clip::NONE,
                });
                let plan = planner.plan(&scene, 1700.0, 1700.0);
                assert!(plan.is_complete(), "{what}");
                if frame > 0 {
                    versions.insert(planner.mask_atlas().version());
                    let drawn_in_cells = plan.vertices.len() > 4;
                    assert_eq!(drawn_in_cells, cells, "{what}, frame {frame}");
                }
            }
            // The first frame's, and at most one for each quarter of a pixel.
            assert!(versions.len() <= 5, "{what}: {} uploads", versions.len());
        }
    }

    /// An outline larger than any one mask keeps its antialiased edge.
    #[test]
    fn an_outline_too_big_for_one_mask_is_drawn_from_cells() {
        let mut ring = Path::new();
        ring.move_to(Offset::new(30.0, 60.0));
        ring.line_to(Offset::new(1280.0, 40.0));
        ring.line_to(Offset::new(1250.0, 1390.0));
        ring.line_to(Offset::new(60.0, 1360.0));
        ring.close();
        let mut scene = Scene::default();
        scene.push_command(Command::StrokePath {
            path: ring,
            stroke: Stroke::new(6.0),
            paint: Paint::solid(opaque()),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        let (worst, planner) = against_the_oracle(&scene, 1320, 1420);
        assert!(worst <= 2, "off by {worst}/255");
        assert!(planner.mask_atlas().used_texels() > 0);
    }

    #[test]
    fn a_large_shape_moved_by_whole_pixels_reuses_its_cells() {
        let at = |dy: f32| {
            let mut blob = Path::new();
            blob.move_to(Offset::new(100.0, 100.0));
            blob.line_to(Offset::new(700.0, 200.0));
            blob.line_to(Offset::new(300.0, 600.0));
            blob.close();
            let mut scene = Scene::default();
            scene.push_command(Command::FillPath {
                path: blob,
                paint: Paint::solid(opaque()),
                transform: Transform::translate(Offset::new(0.0, dy)),
                clip: Clip::NONE,
            });
            scene
        };
        let mut planner = Planner::new();
        let first = planner.plan(&at(0.25), 900.0, 900.0);
        let version = planner.mask_atlas().version();
        let moved = planner.plan(&at(40.25), 900.0, 900.0);
        assert_eq!(planner.mask_atlas().version(), version, "nothing uploaded");
        assert_eq!(first.vertices.len(), moved.vertices.len());
        for (a, b) in first.vertices.iter().zip(&moved.vertices) {
            assert!((b.position[1] - a.position[1] - 40.0).abs() < 1e-3);
        }
    }

    /// An icon: small, not a rounded rectangle, so it is a mask.
    fn icon(at: Offset) -> Path {
        let mut icon = Path::new();
        icon.move_to(Offset::new(at.dx, at.dy + 40.0));
        icon.line_to(Offset::new(at.dx + 22.5, at.dy));
        icon.line_to(Offset::new(at.dx + 47.0, at.dy + 31.0));
        icon.line_to(Offset::new(at.dx + 30.0, at.dy + 52.0));
        icon.close();
        icon
    }

    /// A page rising into place on whole pixels is at 145.625, 144.625...,
    /// and no two of those sums have the same last bit.
    #[test]
    fn a_page_moving_by_whole_pixels_makes_its_icons_once() {
        let at = |y: f32| {
            let mut scene = Scene::default();
            for column in 0..6_u8 {
                scene.push_command(Command::FillPath {
                    path: icon(Offset::new(20.0 + f32::from(column) * 60.0, 10.0)),
                    paint: Paint::solid(opaque()),
                    transform: Transform::translate(Offset::new(0.0, y)),
                    clip: Clip::NONE,
                });
            }
            scene
        };
        let mut planner = Planner::new();
        let _ = planner.plan(&at(145.625), 400.0, 900.0);
        let version = planner.mask_atlas().version();
        // As a spring leaves them: a few millionths either side.
        for y in [144.625_01_f32, 142.624_99, 139.625, 131.625_02, 90.624_98] {
            let plan = planner.plan(&at(y), 400.0, 900.0);
            assert!(plan.is_complete());
            assert_eq!(planner.mask_atlas().version(), version, "at {y}");
        }
        // Another phase is another picture.
        let _ = planner.plan(&at(90.375), 400.0, 900.0);
        assert_ne!(planner.mask_atlas().version(), version);
    }

    /// A card sliding in with its page carries its rounded clip along: what
    /// the clip cuts of an icon is the same wherever the two are.
    #[test]
    fn a_shape_under_a_round_clip_moves_with_it_on_one_mask() {
        // The card at `dx`, and the icon `within` it from where it starts.
        let placed = |dx: f32, within: f32| {
            let card = Rect::new(40.0 + dx, 60.0, 240.0 + dx, 260.0);
            let mut clip = Clip::NONE;
            clip.add_path(Path::rounded_rect(card, 40.0));
            let mut scene = Scene::default();
            // Over the card's corner, so the clip's edge runs through it.
            scene.push_command(Command::FillPath {
                path: icon(Offset::new(36.0, 56.0)),
                paint: Paint::solid(opaque()),
                transform: Transform::translate(Offset::new(dx + within, 0.0)),
                clip,
            });
            scene
        };
        let at = |dx: f32| placed(dx, 0.0);
        let (worst, _) = against_the_oracle(&at(0.0), 700, 300);
        assert!(worst <= 2, "off by {worst}/255");
        let mut planner = Planner::new();
        let first = planner.plan(&at(0.0), 700.0, 300.0);
        let version = planner.mask_atlas().version();
        assert!(
            planner.mask_atlas().len() >= 2,
            "the clip's corner and the icon in it"
        );
        for dx in [37.0, 112.0, 301.0] {
            let moved = planner.plan(&at(dx), 700.0, 300.0);
            assert_eq!(planner.mask_atlas().version(), version, "at {dx}");
            assert_eq!(first.vertices.len(), moved.vertices.len());
            for (a, b) in first.vertices.iter().zip(&moved.vertices) {
                assert!((b.position[0] - a.position[0] - dx).abs() < 1e-3);
            }
        }
        // The icon somewhere else in the same clip is another mask.
        let slid = placed(0.0, 3.0);
        let _ = planner.plan(&slid, 700.0, 300.0);
        assert_ne!(planner.mask_atlas().version(), version);
    }

    /// A page coming in from the side is cut by the screen's edge at a new
    /// place every frame. What is mostly in sight is one mask all the way.
    #[test]
    fn a_shape_the_screens_edge_cuts_slides_in_on_one_mask() {
        let at = |x: f32| {
            let mut scene = Scene::default();
            scene.push_command(Command::FillPath {
                path: icon(Offset::new(0.0, 100.0)),
                paint: Paint::solid(opaque()),
                transform: Transform::translate(Offset::new(x, 0.0)),
                clip: Clip::NONE,
            });
            scene
        };
        // A third of it over the right-hand edge: the CPU's picture.
        let (worst, _) = against_the_oracle(&at(368.0), 400, 300);
        assert!(worst <= 2, "off by {worst}/255");
        let mut planner = Planner::new();
        let _ = planner.plan(&at(368.0), 400.0, 300.0);
        let version = planner.mask_atlas().version();
        for x in [361.0, 349.0, 320.0, 200.0, 12.0, -9.0] {
            let plan = planner.plan(&at(x), 400.0, 300.0);
            assert!(plan.is_complete());
            assert_eq!(planner.mask_atlas().version(), version, "at {x}");
        }
        // Barely in sight, it is cut to what shows: not all of a shape that
        // is nearly all somewhere else.
        let mut edge = Planner::new();
        let _ = edge.plan(&at(396.0), 400.0, 300.0);
        let sliver = edge.mask_atlas().used_texels();
        assert!(
            sliver > 0 && sliver < 20 * 60,
            "{sliver} texels for a sliver"
        );
    }

    #[test]
    fn a_shaped_clip_becomes_a_mask_with_a_planner_and_a_gap_without_one() {
        let mut scene = Scene::default();
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            opaque(),
            rounded_clip(),
        );

        let bare = plan(&scene, 100.0, 100.0);
        assert_eq!(bare.unsupported.get(&Unsupported::ShapedClip), Some(&1));
        assert_eq!(
            bare.triangle_count(),
            0,
            "never widened to its bounding box"
        );
        // One command is one gap, however many cells its clip cuts it into.
        let card = Rect::new(0.0, 0.0, 50.0, 50.0);
        let mut clip = Clip::NONE;
        clip.add_path(Path::rounded_rect(card, 10.0));
        let mut corners = Scene::default();
        solid(&mut corners, card, opaque(), clip);
        let bare = plan(&corners, 100.0, 100.0);
        assert_eq!(bare.unsupported.get(&Unsupported::ShapedClip), Some(&1));

        let mut planner = Planner::new();
        let full = planner.plan(&scene, 100.0, 100.0);
        assert!(full.is_complete(), "{:?}", full.unsupported);
        assert!(full
            .vertices
            .iter()
            .all(|v| full.draw_constants(v).mask[2] == 1.0));
        assert_eq!(planner.mask_atlas().len(), 1);
        // A steady second frame reuses the mask and changes no texels.
        let version = planner.mask_atlas().version();
        let _ = planner.plan(&scene, 100.0, 100.0);
        assert_eq!(planner.mask_atlas().version(), version);
    }

    #[test]
    fn every_shadow_variant_is_a_complete_shadow_step() {
        let variants = [
            (
                Shadow::new(Color::BLACK, Offset::new(0.0, 4.0), 12.0),
                Transform::IDENTITY,
            ),
            (
                Shadow::inset(Color::BLACK, Offset::new(0.0, 4.0), 12.0),
                Transform::IDENTITY,
            ),
            (
                Shadow::new(Color::BLACK, Offset::new(2.0, 2.0), 8.0).spread(1.0),
                Transform::rotate(0.4),
            ),
            (
                Shadow::new(Color::BLACK, Offset::ZERO, 6.0),
                Transform::scale(1.5, 0.5),
            ),
        ];
        for (shadow, transform) in variants {
            let mut scene = Scene::default();
            scene.push_command(Command::DrawShadow {
                rect: Rect::new(30.0, 30.0, 60.0, 60.0),
                radius: 6.0,
                shadow,
                transform,
                clip: Clip::NONE,
                covered: false,
            });
            let mut planner = Planner::new();
            let plan = planner.plan(&scene, 100.0, 100.0);
            assert!(plan.is_complete(), "{shadow:?}: {:?}", plan.unsupported);
            // An unclipped shadow joins the geometry run as a masked quad;
            // with `VIEWW_GPU_SHADOW_PASS=1` (or a clip) it is its own step.
            match plan.steps.first() {
                Some(Step::Shadow { patch, scissor, .. }) => {
                    assert!(!patch.is_empty() && !scissor.is_empty(), "{shadow:?}");
                }
                Some(Step::Draw { .. }) => assert!(!plan.vertices.is_empty(), "{shadow:?}"),
                other => panic!("{shadow:?}: {other:?}"),
            }
            assert_eq!(
                plan.target_depth, 0,
                "a shadow draws into the current target, with no work target"
            );
        }
    }

    /// The point of keying shadows by shape: a list of identical cards is
    /// one blurred coverage in the atlas, and scrolling it by whole pixels
    /// adds nothing and uploads nothing.
    #[test]
    fn identical_shadows_share_one_coverage_and_scrolling_keeps_it() {
        let cards = |scroll: f32| {
            let mut scene = Scene::default();
            for row in 0..4 {
                #[expect(clippy::cast_precision_loss, reason = "four rows")]
                // Clear of the surface edge at every scroll below: a shadow
                // the surface crops keeps an absolute key, by design.
                let top = 60.0 + row as f32 * 60.0 - scroll;
                scene.push_command(Command::DrawShadow {
                    rect: Rect::new(20.0, top, 180.0, top + 40.0),
                    radius: 8.0,
                    shadow: Shadow::new(Color::BLACK, Offset::new(0.0, 4.0), 10.0),
                    transform: Transform::IDENTITY,
                    clip: Clip::NONE,
                    covered: false,
                });
            }
            scene
        };
        let mut planner = Planner::new();
        let first = planner.plan(&cards(0.0), 200.0, 400.0);
        assert!(first.is_complete(), "{:?}", first.unsupported);
        // Four unclipped shadows are four quads in one geometry run - not
        // four sealed runs and four shadow passes.
        assert_eq!(
            first
                .steps
                .iter()
                .filter(|s| matches!(s, Step::Shadow { .. }))
                .count(),
            0
        );
        assert_eq!(
            first
                .steps
                .iter()
                .filter(|s| matches!(s, Step::Draw { .. }))
                .count(),
            1,
            "{:?}",
            first.steps
        );
        assert_eq!(planner.mask_atlas().len(), 1, "four cards, one coverage");
        let version = planner.mask_atlas().version();
        for scroll in [6.0, 12.0, 18.0] {
            let plan = planner.plan(&cards(scroll), 200.0, 400.0);
            assert!(plan.is_complete());
            assert_eq!(planner.mask_atlas().len(), 1, "scrolled {scroll}");
        }
        assert_eq!(
            planner.mask_atlas().version(),
            version,
            "nothing re-uploaded"
        );
    }

    /// The clip, folded into the coverage: a card list under a rounded
    /// viewport clip is still one geometry run — every shadow a masked
    /// quad, none a sealed run and a post pass — and the atlas holds the
    /// combined masks (one per distinct clip-to-shadow alignment) where the
    /// pass fetched coverage and clip separately.
    #[test]
    fn clipped_shadows_join_the_geometry_run_with_the_clip_folded_in() {
        let mut clip = Clip::NONE;
        clip.add_path(Path::rounded_rect(
            Rect::new(16.0, 16.0, 184.0, 384.0),
            24.0,
        ));
        let mut cards = Scene::default();
        for row in 0..4u16 {
            let top = 60.0 + f32::from(row) * 60.0;
            cards.push_command(Command::DrawShadow {
                rect: Rect::new(20.0, top, 180.0, top + 40.0),
                radius: 8.0,
                shadow: Shadow::new(Color::BLACK, Offset::new(0.0, 4.0), 10.0),
                transform: Transform::IDENTITY,
                clip: clip.clone(),
                covered: false,
            });
        }
        let mut planner = Planner::new();
        let plan = planner.plan(&cards, 200.0, 400.0);
        assert!(plan.is_complete(), "{:?}", plan.unsupported);
        assert_eq!(
            plan.steps
                .iter()
                .filter(|s| matches!(s, Step::Shadow { .. }))
                .count(),
            0,
            "a clipped shadow is a quad, not a pass: {:?}",
            plan.steps
        );
        assert_eq!(
            plan.steps
                .iter()
                .filter(|s| matches!(s, Step::Draw { .. }))
                .count(),
            1,
            "the whole list is one geometry run"
        );
        assert!(
            plan.vertices.len() >= 16,
            "four shadow quads' worth of vertices"
        );
        // The combined masks are their own atlas entries, distinct from the
        // clip's own and from the plain coverages (which the folded path
        // never needs).
        // None at all where the clip's corners are nowhere near: the four cards
        // are one coverage at four places.
        assert_eq!(
            planner.mask_atlas().len(),
            1,
            "the cards share their shadow"
        );
    }

    /// The plan drawn with no GPU: every quad of every run, in order, its
    /// solid colour times its analytic shape and its mask, source-over, within
    /// its run's scissor — the scene shader's arithmetic for the materials a
    /// panel is made of. A plan with any other material is refused.
    fn replay(planner: &Planner, plan: &ScenePlan, w: u32, h: u32, base: Color) -> Vec<[f32; 4]> {
        let side = planner.mask_atlas().side() as i32;
        let texels = planner.mask_atlas().texels();
        let b = |v: u8| f32::from(v) / 255.0;
        let mut frame = vec![[b(base.r), b(base.g), b(base.b), 1.0]; (w * h) as usize];
        for run in &plan.runs {
            let s = run
                .scissor
                .unwrap_or(Rect::new(0.0, 0.0, w as f32, h as f32));
            let first = run.first_index as usize;
            for quad in plan.indices[first..first + run.index_count as usize].chunks(6) {
                let at = |i: usize| plan.vertices[quad[i] as usize];
                let (from, to) = (at(0).position, at(2).position);
                assert_eq!(at(0).draw, at(2).draw, "every mesh here is a quad");
                let c = plan.constants[at(0).draw as usize];
                let shaped = c.uv_kind[2] == material::SHAPE_SOLID;
                assert!(shaped || c.uv_kind[2] == material::SOLID, "{c:?}");
                for y in 0..h as i32 {
                    for x in 0..w as i32 {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let within =
                            |l: f32, t: f32, r: f32, b: f32| px >= l && px < r && py >= t && py < b;
                        if !within(from[0], from[1], to[0], to[1])
                            || !within(s.left, s.top, s.right, s.bottom)
                        {
                            continue;
                        }
                        let mut a = c.color[3];
                        if shaped {
                            let rect = Rect::new(c.shape[0], c.shape[1], c.shape[2], c.shape[3]);
                            let d = shape_distance(Offset::new(px, py), rect, c.uv_kind[0]);
                            let hole = c.uv_kind[1];
                            let hole = if hole > 0.0 {
                                (0.5 - (d + hole)).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            a *= (0.5 - d).clamp(0.0, 1.0) - hole;
                        }
                        if c.mask[2] > 0.5 {
                            let sliding = c.mask[2] > 1.5;
                            let at = [x as f32 - c.mask[0], y as f32 - c.mask[1]];
                            let (tx, ty) = (at[0].floor() as i32, at[1].floor() as i32);
                            let (fx, fy) = (at[0] - tx as f32, at[1] - ty as f32);
                            let texel = |x: i32, y: i32| {
                                let inside = x >= 0 && y >= 0 && x < side && y < side;
                                assert!(inside || sliding, "a pixel read off the atlas");
                                if inside {
                                    b(texels[(y * side + x) as usize])
                                } else {
                                    0.0
                                }
                            };
                            a *= if sliding {
                                let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
                                mix(
                                    mix(texel(tx, ty), texel(tx + 1, ty), fx),
                                    mix(texel(tx, ty + 1), texel(tx + 1, ty + 1), fx),
                                    fy,
                                )
                            } else {
                                texel(tx, ty)
                            };
                        }
                        let d = &mut frame[(y * w as i32 + x) as usize];
                        for (d, color) in d.iter_mut().zip(c.color).take(3) {
                            *d = color * a + *d * (1.0 - a);
                        }
                    }
                }
            }
        }
        frame
    }

    /// The largest difference, in 255ths, between the plan replayed and the
    /// CPU renderer's own picture of the scene; and the planner, to look at.
    fn against_the_oracle(scene: &Scene, w: u32, h: u32) -> (i32, Planner) {
        let base = Color::rgba(236, 238, 242, 255);
        let want = vieww_paint::native::NativeRenderer::new()
            .render_to_pixels(scene, w, h, base)
            .expect("the oracle renders")
            .0;
        let mut planner = Planner::new();
        let plan = planner.plan(scene, w as f32, h as f32);
        assert!(plan.is_complete(), "{:?}", plan.unsupported);
        assert!(
            plan.steps.iter().all(|s| matches!(s, Step::Draw { .. })),
            "all of it is geometry: {:?}",
            plan.steps
        );
        let got = replay(&planner, &plan, w, h, base);
        let mut worst = 0;
        for (i, pixel) in got.iter().enumerate() {
            for (c, value) in pixel.iter().enumerate().take(3) {
                let value = (value * 255.0).round() as i32;
                worst = worst.max((value - i32::from(want.data()[i * 4 + c])).abs());
            }
        }
        (worst, planner)
    }

    /// The fold, against the oracle with no GPU: a clipped shadow — straight
    /// colour × the combined mask, source-over — is within the parity
    /// contract's 2/255 of `NativeRenderer`'s own frame, pixel for pixel. The
    /// mask bytes, the fetch offsets, the cells and the scissors all have to
    /// be right at once; the hardware suites only re-witness it.
    #[test]
    fn a_clipped_shadow_quad_replays_within_the_parity_contract() {
        let mut clip = Clip::NONE;
        clip.add_path(Path::rounded_rect(
            Rect::new(16.0, 16.0, 184.0, 144.0),
            20.0,
        ));
        let mut scene = Scene::default();
        scene.push_command(Command::DrawShadow {
            rect: Rect::new(40.0, 30.0, 150.0, 110.0),
            radius: 10.0,
            shadow: Shadow::new(Color::rgba(10, 20, 40, 140), Offset::new(0.0, 6.0), 16.0),
            transform: Transform::IDENTITY,
            clip,
            covered: false,
        });
        let (worst, _) = against_the_oracle(&scene, 200, 160);
        assert!(worst <= 2, "off by {worst}/255");
    }

    /// A large card as a pane sliding draws it — at a fractional place, its
    /// shadow in strips, its border in bands, its content under its own
    /// rounded clip and the pane's — is the CPU's picture, and its masks are
    /// its edges rather than its area.
    #[test]
    fn a_large_sliding_card_is_the_same_picture_from_a_fraction_of_the_masks() {
        for (shift, shadow) in [
            (
                0.0,
                Shadow::new(Color::rgba(0, 0, 0, 90), Offset::new(0.0, 3.0), 8.4),
            ),
            (
                0.36,
                Shadow::new(Color::rgba(0, 0, 0, 90), Offset::new(0.0, 3.0), 8.4),
            ),
            (
                0.71,
                Shadow::new(Color::rgba(9, 9, 60, 120), Offset::new(-5.0, 9.0), 30.0).spread(4.0),
            ),
        ] {
            let card = Rect::new(40.0 + shift, 30.0, 560.0 + shift, 420.0);
            let path = Path::rounded_rect(card, 9.0);
            let mut pane = Clip::NONE;
            pane.add_path(Path::rounded_rect(Rect::new(4.0, 4.0, 540.5, 446.0), 14.0));
            let mut inside = pane.clone();
            inside.add_path(path.clone());
            let mut scene = Scene::default();
            scene.push_command(Command::DrawShadow {
                rect: card,
                radius: 9.0,
                shadow,
                transform: Transform::IDENTITY,
                clip: pane.clone(),
                covered: false,
            });
            let fill = |rect: Rect, color: Color, clip: &Clip| Command::FillRect {
                rect,
                paint: Paint::from(color),
                transform: Transform::IDENTITY,
                clip: clip.clone(),
            };
            // The body, a header flush with the rounded corners, and a row
            // nowhere near them.
            scene.push_command(fill(card, Color::rgba(250, 250, 252, 255), &inside));
            let header = Rect::new(card.left, card.top, card.right, card.top + 36.0);
            scene.push_command(fill(header, Color::rgba(60, 90, 160, 255), &inside));
            let row = Rect::new(90.0, 200.0, 400.0, 230.0);
            scene.push_command(fill(row, Color::rgba(20, 20, 20, 255), &inside));
            scene.push_command(Command::FillPath {
                path: Path::rounded_ring(card, 9.0, 1.0),
                paint: Paint::from(Color::rgba(90, 90, 90, 255)),
                transform: Transform::IDENTITY,
                clip: pane.clone(),
            });
            let picture = |whole: bool| {
                WHOLE_MASKS.with(|flag| flag.set(whole));
                let mut planner = Planner::new();
                let plan = planner.plan(&scene, 600.0, 450.0);
                WHOLE_MASKS.with(|flag| flag.set(false));
                assert!(plan.is_complete(), "{:?}", plan.unsupported);
                (replay(&planner, &plan, 600, 450, Color::WHITE), planner)
            };
            let (was, before) = picture(true);
            let (is, planner) = picture(false);
            let worst = was
                .iter()
                .flatten()
                .zip(is.iter().flatten())
                .map(|(a, b)| (a - b).abs() * 255.0)
                .fold(0.0, f32::max);
            assert!(
                worst <= 1.0,
                "shifted {shift}: cutting moved a pixel by {worst}/255"
            );
            let (whole, cut) = (
                before.mask_atlas().used_texels(),
                planner.mask_atlas().used_texels(),
            );
            assert!(
                cut * 4 < whole,
                "shifted {shift}: {cut} texels of mask, {whole} before"
            );
        }
    }

    #[test]
    fn gradients_are_per_fragment_materials_with_a_ramp_row() {
        for gradient in [
            Gradient::horizontal(),
            Gradient::radial(Offset::new(0.5, 0.5), 0.5),
            Gradient::sweep(Offset::new(0.5, 0.5), 0.0, std::f32::consts::TAU),
        ] {
            let gradient = gradient.with_stops(&[(0.0, Color::RED), (1.0, Color::BLUE)]);
            let mut scene = Scene::default();
            scene.push_command(Command::FillRect {
                rect: Rect::new(10.0, 10.0, 30.0, 20.0),
                paint: Paint::gradient(gradient),
                transform: Transform::IDENTITY,
                clip: Clip::NONE,
            });
            assert_eq!(
                plan(&scene, 100.0, 100.0)
                    .unsupported
                    .get(&Unsupported::Gradient),
                Some(&1)
            );
            let mut planner = Planner::new();
            let plan = planner.plan(&scene, 100.0, 100.0);
            assert!(plan.is_complete());
            // A rect fill is the analytic shape, so its gradient is the shape
            // material: the same per-fragment ramp maths, multiplied by the
            // SDF coverage.
            assert!(plan
                .vertices
                .iter()
                .all(|v| plan.draw_constants(v).uv_kind[2] == material::SHAPE_GRADIENT));
            // The quad is the rect inflated by one device pixel, so its
            // corners' paint coordinates sit just outside the unit square —
            // clamped in the shader, and covered to zero by the SDF.
            let corners: Vec<[f32; 2]> = plan.vertices.iter().map(|v| v.local).collect();
            assert!(
                corners
                    .iter()
                    .all(|c| c[0] < 0.0 || c[0] > 1.0 || (0.0..=1.0).contains(&c[0])),
                "{corners:?}"
            );
            assert!(
                corners.iter().any(|c| c[0] < 0.0) && corners.iter().any(|c| c[0] > 1.0),
                "the inflation reaches outside the paint bounds: {corners:?}"
            );
            assert_eq!(planner.ramp_atlas().len(), 1);

            // The same gradient on a rotated rect cannot be an analytic
            // shape. It is one quad over its inked bounding box, coverage
            // from the CPU rasterizer in the mask atlas, painted with the
            // per-fragment GRADIENT material and one ramp row. The quad's
            // corners lie outside the rotated rect, so their paint
            // coordinates leave the unit square — coverage is zero there.
            let mut scene = Scene::default();
            scene.push_command(Command::FillRect {
                rect: Rect::new(10.0, 10.0, 30.0, 20.0),
                paint: Paint::gradient(gradient),
                transform: Transform {
                    a: INV_SQRT_2,
                    b: INV_SQRT_2,
                    c: -INV_SQRT_2,
                    d: INV_SQRT_2,
                    tx: 50.0,
                    ty: 0.0,
                },
                clip: Clip::NONE,
            });
            let mut planner = Planner::new();
            let plan = planner.plan(&scene, 100.0, 100.0);
            assert!(plan.is_complete());
            assert_eq!(plan.vertices.len(), 4, "one quad");
            assert!(plan.vertices.iter().all(|v| {
                let c = plan.draw_constants(v);
                c.uv_kind[2] == material::GRADIENT && c.mask[2] > 0.5
            }));
            assert_eq!(planner.mask_atlas().len(), 1);
            let locals: Vec<[f32; 2]> = plan.vertices.iter().map(|v| v.local).collect();
            assert!(
                locals
                    .iter()
                    .any(|c| !(0.0..=1.0).contains(&c[0]) || !(0.0..=1.0).contains(&c[1])),
                "{locals:?}"
            );
        }
    }

    #[test]
    fn a_rotated_image_is_a_rotated_quad_not_its_bounding_box() {
        let image = Image::from_rgba8(vec![255; 16], 2, 2);
        let mut scene = Scene::default();
        scene.push_command(Command::DrawImage {
            rect: Rect::new(0.0, 0.0, 20.0, 20.0),
            image,
            transform: Transform::rotate(std::f32::consts::FRAC_PI_4),
            clip: Clip::NONE,
        });
        let mut planner = Planner::new();
        let plan = planner.plan(&scene, 100.0, 100.0);
        assert!(plan.is_complete());
        assert_eq!(plan.vertices.len(), 4);
        let first = plan.vertices[1].position;
        let expected = Transform::rotate(std::f32::consts::FRAC_PI_4).apply(Offset::new(20.0, 0.0));
        assert!((first[0] - expected.dx).abs() < 1e-4 && (first[1] - expected.dy).abs() < 1e-4);
    }

    #[test]
    fn a_minified_image_blends_two_mip_levels() {
        let image = Image::from_rgba8(vec![200; 64 * 64 * 4], 64, 64);
        let mut scene = Scene::default();
        scene.push_command(Command::DrawImage {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            image,
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        let mut planner = Planner::new();
        let plan = planner.plan(&scene, 100.0, 100.0);
        assert!(plan.is_complete());
        let v = plan.vertices[0];
        let c = plan.draw_constants(&v);
        assert!(
            c.params[2] < 64.0,
            "the lower level is a mip, not the base: {:?}",
            c.params
        );
        assert!(
            c.mask[3] > 0.0 && c.mask[3] < 1.0,
            "a fractional level blends: {}",
            c.mask[3]
        );
    }

    #[test]
    fn a_clip_that_lets_nothing_through_draws_nothing_and_is_not_a_gap() {
        let mut clip = Clip::NONE;
        clip.add_rect(Rect::new(5.0, 5.0, 5.0, 5.0));
        let mut scene = Scene::default();
        solid(&mut scene, Rect::new(0.0, 0.0, 10.0, 10.0), opaque(), clip);
        let plan = plan(&scene, 100.0, 100.0);
        assert!(plan.is_complete());
        assert_eq!(plan.triangle_count(), 0);
    }

    #[test]
    fn a_transform_moves_the_geometry_it_is_recorded_with() {
        let mut scene = Scene::default();
        scene.push_command(Command::FillRect {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            paint: Paint::solid(opaque()),
            transform: Transform::translate(Offset::new(30.0, 40.0)),
            clip: Clip::NONE,
        });
        let plan = plan(&scene, 100.0, 100.0);
        // The analytic quad is the rect inflated by the one-pixel AA ramp,
        // so the geometry reaches 29..41 and 39..51 under a (30, 40) move.
        assert!(plan
            .vertices
            .iter()
            .all(|v| (29.0..=41.0).contains(&v.position[0])));
        assert!(plan
            .vertices
            .iter()
            .all(|v| (39.0..=51.0).contains(&v.position[1])));
    }

    /// A shape moved by whole pixels reuses its coverage mask: the scroll
    /// case. The atlas keeps one mask, not one per position, and the quad
    /// lands at the new place.
    #[test]
    fn a_shape_moved_by_whole_pixels_reuses_its_mask() {
        let mut planner = Planner::new();
        let at = |dy: f32| {
            let mut line = Path::new();
            line.move_to(Offset::new(10.3, 10.0));
            line.line_to(Offset::new(40.0, 25.0));
            line.line_to(Offset::new(80.0, 12.0));
            let mut scene = Scene::default();
            scene.push_command(Command::StrokePath {
                path: line,
                stroke: Stroke::new(2.5),
                paint: Paint::solid(opaque()),
                transform: Transform::translate(Offset::new(0.0, dy)),
                clip: Clip::NONE,
            });
            scene
        };
        let first = planner.plan(&at(0.25), 200.0, 200.0);
        let masks = planner.mask_atlas().len();
        assert!(masks > 0, "the stroke must go through a coverage mask");
        let moved = planner.plan(&at(40.25), 200.0, 200.0);
        assert_eq!(
            planner.mask_atlas().len(),
            masks,
            "moved by whole pixels: no new mask"
        );
        let top = |p: &ScenePlan| {
            p.vertices
                .iter()
                .map(|v| v.position[1])
                .fold(f32::INFINITY, f32::min)
        };
        assert!((top(&moved) - top(&first) - 40.0).abs() < 1e-3);
    }

    /// A stroke that floats by parts of a pixel is a handful of masks however
    /// long it floats, at most an eighth of a pixel from where it is; one
    /// that stops is drawn exactly where it stopped.
    #[test]
    fn a_shape_that_drifts_settles_into_a_few_masks_and_is_exact_at_rest() {
        let at = |dy: f32| {
            let mut line = Path::new();
            line.move_to(Offset::new(10.3, 10.0));
            line.line_to(Offset::new(40.0, 25.0));
            line.line_to(Offset::new(80.0, 12.0));
            let mut scene = Scene::default();
            // Two of them, each still or moving on its own.
            for (dx, dy) in [(0.0, dy), (100.3, 0.37)] {
                scene.push_command(Command::StrokePath {
                    path: line.clone(),
                    stroke: Stroke::new(2.5),
                    paint: Paint::solid(opaque()),
                    transform: Transform::translate(Offset::new(dx, dy)),
                    clip: Clip::NONE,
                });
            }
            scene
        };
        let mut planner = Planner::new();
        for i in 0..200 {
            planner.plan(&at(20.0 + 5.0 * (i as f32 * 0.07).sin()), 200.0, 200.0);
        }
        // The one that slides, the first frame's exact one, and the one that
        // stands.
        let masks = planner.mask_atlas().len();
        assert_eq!(masks, 3);
        let rest = at(21.13);
        for _ in 0..Motion::REST {
            planner.plan(&rest, 200.0, 200.0);
        }
        let settled = planner.plan(&rest, 200.0, 200.0);
        let mut fresh = Planner::new();
        let exact = fresh.plan(&rest, 200.0, 200.0);
        let base = Color::rgb(0, 0, 0);
        assert_eq!(
            replay(&planner, &settled, 200, 200, base),
            replay(&fresh, &exact, 200, 200, base)
        );
    }

    /// A circle is computed by the shader, wherever and however large, and
    /// agrees with the CPU renderer; an ellipse and a part turn are not one.
    #[test]
    fn circles_need_no_mask_and_match_the_cpu() {
        use std::f32::consts::TAU;
        let scene_of = |path: Path, transform: Transform| {
            let mut scene = Scene::default();
            scene.push_command(Command::FillPath {
                path,
                paint: Paint::solid(opaque()),
                transform,
                clip: Clip::NONE,
            });
            scene
        };
        let circle = || Path::arc(Offset::new(31.4, 28.7), 17.3, 0.0, TAU);
        let card = Path::rounded_rect(Rect::new(14.1, 11.4, 48.7, 46.0), 17.3);
        let (corner, _) = against_the_oracle(&scene_of(card, Transform::IDENTITY), 96, 96);
        let turned = Transform::rotate_around(Offset::new(40.0, 40.0), 0.7);
        for transform in [
            Transform::IDENTITY,
            Transform::scale_around(Offset::new(30.0, 30.0), 1.4, 1.4),
            turned,
        ] {
            let scene = scene_of(circle(), transform);
            let (worst, planner) = against_the_oracle(&scene, 96, 96);
            assert!(planner.mask_atlas().is_empty(), "no mask: {transform:?}");
            // The contract a rounded corner of the same radius already has.
            assert!(
                worst <= corner + 16,
                "{worst} of 255 off, a corner is {corner}: {transform:?}"
            );
        }
        let squashed = Transform::scale_around(Offset::new(30.0, 30.0), 1.0, 0.5);
        for (path, transform) in [
            (circle(), squashed),
            (
                Path::arc(Offset::new(30.0, 30.0), 15.0, 0.0, 4.0),
                Transform::IDENTITY,
            ),
        ] {
            let mut planner = Planner::new();
            planner.plan(&scene_of(path, transform), 96.0, 96.0);
            assert_eq!(planner.mask_atlas().len(), 1);
        }
    }

    /// A ring is a circle with less of it: no mask, at any size, and as close
    /// to the CPU's as the circle is.
    #[test]
    fn rings_need_no_mask_and_match_the_cpu() {
        use std::f32::consts::TAU;
        for (radius, width) in [(40.3, 3.0), (31.0, 12.5), (9.4, 1.5)] {
            let mut scene = Scene::default();
            scene.push_command(Command::FillPath {
                path: Path::arc_ring(Offset::new(47.6, 48.2), radius, width, 0.0, TAU),
                paint: Paint::solid(opaque()),
                transform: Transform::rotate_around(Offset::new(48.0, 48.0), 0.4),
                clip: Clip::NONE,
            });
            let (worst, planner) = against_the_oracle(&scene, 96, 96);
            assert!(planner.mask_atlas().is_empty());
            // Without the coverage curve the shader applies, which this replay
            // leaves out; `vieww-hal`'s parity suite has the pixels.
            assert!(worst <= 96, "{radius} by {width}: {worst} of 255 off");
        }
        // Part of one is not one.
        let mut scene = Scene::default();
        scene.push_command(Command::FillPath {
            path: Path::arc_ring(Offset::new(47.6, 48.2), 30.0, 4.0, 0.0, 4.0),
            paint: Paint::solid(opaque()),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        let mut planner = Planner::new();
        planner.plan(&scene, 96.0, 96.0);
        assert_eq!(planner.mask_atlas().len(), 1);
    }

    /// The mask of a thin outline is kept where it has ink and nowhere else,
    /// and is the same picture to the level.
    #[test]
    fn a_thin_outline_keeps_only_its_ink_and_is_the_same_picture() {
        let mut scene = Scene::default();
        scene.push_command(Command::StrokePath {
            path: Path::arc(Offset::new(160.4, 150.2), 130.0, 0.0, std::f32::consts::TAU),
            stroke: Stroke::new(2.0),
            paint: Paint::solid(opaque()),
            transform: Transform::rotate_around(Offset::new(160.0, 150.0), 0.3),
            clip: Clip::NONE,
        });
        let (worst, mut planner) = against_the_oracle(&scene, 320, 300);
        assert!(worst <= 2, "off by {worst}/255");
        let kept = planner.mask_atlas().used_texels();
        assert!(kept < 262 * 262 / 2, "{kept} texels");
        // And drawn again it is found, not made.
        let (masks, version) = (planner.mask_atlas().len(), planner.mask_atlas().version());
        planner.plan(&scene, 320.0, 300.0);
        assert_eq!(planner.mask_atlas().len(), masks);
        assert_eq!(planner.mask_atlas().version(), version);
    }

    /// A fill moved by whole pixels reuses its mesh: the tessellation key
    /// holds the linear part and the sub-pixel phase, not the position — the
    /// mask key's own trick, for lyon's mesh. A fill that reaches the
    /// tessellation fallback is too big for a coverage mask, so this one is.
    #[test]
    fn a_fill_moved_by_whole_pixels_reuses_its_mesh() {
        let mut planner = Planner::new();
        let at = |dy: f32| {
            let mut scene = Scene::default();
            scene.push_command(Command::FillPath {
                path: comb(),
                paint: Paint::solid(opaque()),
                transform: Transform::translate(Offset::new(0.0, dy)),
                clip: Clip::NONE,
            });
            scene
        };
        let first = planner.plan(&at(0.25), 2400.0, 1400.0);
        let (_, misses, _, _, _) = planner.tessellation_stats();
        assert!(misses > 0, "the oversized fill must have tessellated");
        assert!(first.triangle_count() >= 1);
        let moved = planner.plan(&at(40.25), 2400.0, 1400.0);
        let (_, misses_moved, _, _, _) = planner.tessellation_stats();
        assert_eq!(
            misses_moved, misses,
            "moved by whole pixels: no new tessellation"
        );
        let top = |p: &ScenePlan| {
            p.vertices
                .iter()
                .map(|v| v.position[1])
                .fold(f32::INFINITY, f32::min)
        };
        assert!((top(&moved) - top(&first) - 40.0).abs() < 1e-3);
    }

    #[test]
    fn a_stroke_produces_geometry_around_a_line_with_no_area() {
        let mut line = Path::new();
        line.move_to(Offset::new(10.0, 10.0));
        line.line_to(Offset::new(90.0, 10.0));
        let mut scene = Scene::default();
        scene.push_command(Command::StrokePath {
            path: line,
            stroke: Stroke::new(4.0),
            paint: Paint::solid(opaque()),
            transform: Transform::IDENTITY,
            clip: Clip::NONE,
        });
        let plan = plan(&scene, 100.0, 100.0);
        assert!(plan.is_complete());
        assert!(plan.triangle_count() >= 2);
    }

    #[test]
    fn the_colour_reaching_the_draws_is_the_straight_paint_colour() {
        let mut scene = Scene::default();
        solid(
            &mut scene,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::rgba(255, 128, 0, 64),
            Clip::NONE,
        );
        let plan = plan(&scene, 100.0, 100.0);
        for vertex in &plan.vertices {
            // The table's entry is the colour decoded to `k/255` per channel —
            // exactly the f32s the packed UNORM8 vertex colour used to decode
            // to on every backend, which this test used to assert byte-wise.
            assert_eq!(
                plan.draw_constants(vertex).color,
                [255.0 / 255.0, 128.0 / 255.0, 0.0, 64.0 / 255.0]
            );
        }
    }

    #[test]
    fn the_vertex_layout_is_twenty_bytes() {
        // Two positions and a draw index: 20 bytes where there were 27 floats
        // (108), then 23 floats plus a packed colour (96) — the flat payload
        // lives in the constants table now, one entry per draw item instead
        // of one copy per vertex. The tripwire for a layout the four
        // backends' attribute tables describe by offset.
        assert_eq!(std::mem::size_of::<Vertex>(), 5 * 4);
        assert_eq!(std::mem::align_of::<Vertex>(), 4);
        // And the index sits where the tables say: sixteen bytes in, after
        // the position and the paint-space coordinate.
        assert_eq!(
            std::mem::offset_of!(Vertex, draw),
            2 * std::mem::size_of::<[f32; 2]>()
        );
        // The table entry is six aligned vec4s, mirrored field for field by
        // the WGSL struct — any padding here would desynchronise the shader's
        // stride from the upload's.
        assert_eq!(std::mem::size_of::<DrawConstants>(), 6 * 16);
        assert_eq!(std::mem::align_of::<DrawConstants>(), 4);
        assert_eq!(std::mem::offset_of!(DrawConstants, uv_kind), 16);
        assert_eq!(std::mem::offset_of!(DrawConstants, params), 32);
        assert_eq!(std::mem::offset_of!(DrawConstants, extra), 48);
        assert_eq!(std::mem::offset_of!(DrawConstants, shape), 64);
        assert_eq!(std::mem::offset_of!(DrawConstants, mask), 80);
    }
}
