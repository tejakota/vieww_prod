//! The home screen: the body, the floating search, and the answer card
//! that rides with it.
//!
//! # The layout, and why it is a stack and not a column
//!
//! The 3D body owns the *whole* screen; the search floats over it as one
//! glass card — input on top, results or the open answer below — rather
//! than sitting in a band of its own with its own background. That fusion
//! is the point: the card is part of the scene's chrome, so it *moves* in
//! the scene's terms. The pose's `pill` spring carries the rule: when the
//! answer lives low in the body (kidneys, knees) the card rides high and
//! the camera frames the organ low; when it lives high (brain, eyes) the
//! card drops low and the organ is framed high. The answer and the question
//! never fight for the same pixels.
//!
//! # The answer is text; the picture is the body
//!
//! The answer card carries no images. Each organ's illustration has been
//! grown into the organ's 3D element inside the body (`anatomy.rs`), and the
//! camera flies to that element — so the picture the answer is about is the
//! one the person can turn, zoom and pan, not a flat figure in the card.
//!
//! # Touch
//!
//! On the body: tap picks a region; drag orbits; pinch zooms; a pinch's
//! moving midpoint pans; the mouse wheel zooms. The round buttons top-right
//! do the same in steps, and the target button brings the framing back.
//!
//! # Type
//!
//! Nothing is set below 11 px, and every tappable thing has a 44 px target
//! (DESIGN_SPEC.md).

use std::cell::Cell;
use std::rc::Rc;

use vieww::element::Runtime;
use vieww::foundation::{
    Color, EdgeInsets, FontWeight, Offset, Shadow, Size, TextEditingValue, TextStyle,
};
use vieww::prelude::*;
use vieww::widget::{icons, DrawOnce};

use crate::{
    anatomy, clear, db, go_back, pick_body, run_search, safety, search, search_for, select_topic,
    AppState,
};

// ---------------------------------------------------------------------------
// Keyboard-reachable controls (A11Y-02)

/// A `Pressable` with the call shape of the `GestureDetector` it replaces
/// (`on_tap(|_| ..).child(..)`), so every control here is a tab stop that
/// Space and Enter activate, shows the theme's focus ring after Tab, and
/// dims while pressed. The viewport's drag/pinch surface stays a bare
/// detector: it is not a control.
struct PressTap {
    handler: Option<Rc<dyn Fn(vieww::foundation::TapDetails)>>,
}

impl PressTap {
    fn new() -> Self {
        Self { handler: None }
    }

    fn on_tap(mut self, handler: impl Fn(vieww::foundation::TapDetails) + 'static) -> Self {
        self.handler = Some(Rc::new(handler));
        self
    }

    fn child(self, child: impl Into<WidgetNode>) -> Pressable {
        let child: WidgetNode = child.into();
        let pressable = Pressable::new(move |press| {
            Opacity::new(1.0 - 0.3 * press).child(child.clone()).into()
        });
        match self.handler {
            Some(handler) => pressable.on_tap(move || {
                handler(vieww::foundation::TapDetails::at(Offset::ZERO));
            }),
            None => pressable,
        }
    }
}

// ---------------------------------------------------------------------------
// Tokens (DESIGN_SPEC.md §1)
// ---------------------------------------------------------------------------

/// Eyebrows and tags.
const MICRO: f32 = 11.0;
/// Meta lines and citations.
const CAPTION: f32 = 12.0;
/// Article text.
const BODY: f32 = 14.0;
/// A result's title, the input.
const ROW: f32 = 15.0;
/// The open answer's title.
const TITLE: f32 = 20.0;
/// The smallest a tappable thing may be.
const HIT: f32 = 44.0;

fn style(size: f32, weight: FontWeight, color: Color, spacing: f32) -> TextStyle {
    TextStyle::new(size)
        .weight(weight)
        .color(color)
        .letter_spacing(spacing)
}

/// A no-content widget, for branches that have nothing to show.
#[derive(Debug)]
struct Nothing;

impl Widget for Nothing {
    fn debug_name(&self) -> &'static str {
        "Nothing"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        SizedBox::height(0.0).into()
    }
}

fn nothing() -> WidgetNode {
    Nothing.into()
}

vieww::widget_node_from!(Nothing);

// ---------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------

/// The home screen, stateful: the app's real root.
#[must_use]
pub fn root(state: &Rc<AppState>) -> WidgetNode {
    BodyScreen {
        state: state.clone(),
    }
    .into()
}

/// The screen contract the studio's render looks for: a fresh state, the
/// resting body.
#[must_use]
pub fn screen() -> impl Widget {
    let runtime = Runtime::new();
    let state = crate::build_state(&runtime);
    BodyScreen { state }
}

struct BodyScreen {
    state: Rc<AppState>,
}

impl std::fmt::Debug for BodyScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BodyScreen").finish_non_exhaustive()
    }
}

vieww::widget_node_from!(BodyScreen);

impl Widget for BodyScreen {
    fn debug_name(&self) -> &'static str {
        "BodyScreen"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let state = self.state.clone();
        // The body runs edge to edge; what floats over it keeps clear of the
        // status bar and the gesture bar, and rises above the keyboard — the
        // field being typed into is in the card at the bottom.
        let metrics = ctx.inherit_or(vieww::ViewMetrics::default());
        let over = metrics.safe_area.top;
        let under = metrics.view_insets.bottom.max(metrics.safe_area.bottom);
        BODY_SCREEN_BUILDS.with(|n| n.set(n.get() + 1));
        // Only the card's own two springs — not the camera. A drag rebuilds
        // the viewport (`BodyView`), not this (SO-01).
        let (panel, pill) = state.dock.get();

        LayoutBuilder::new(move |constraints| {
            let big = constraints.biggest();
            let (vw, vh) = (big.width, big.height);
            if vw > 1.0 && vh > 1.0 && state.viewport.get() != (vw, vh) {
                state.viewport.set((vw, vh));
            }

            Stack::new()
                .children(children![
                    // The 3D body owns the full screen — the card floats
                    // over it, it is never handed a band of its own.
                    BodyView {
                        state: state.clone(),
                        vw,
                        vh,
                    },
                    top_bar(&state, vw, over),
                    camera_controls(&state, pill, vw, (vh - under).max(160.0), over),
                    floating_card(&state, (panel, pill), vw, (vh - under).max(160.0), over, metrics.device_pixel_ratio),
                ])
                .into()
        })
        .into()
    }
}

thread_local! {
    /// How many times `BodyScreen` / `BodyView` have built on this thread — the
    /// build-count test's evidence that a camera drag rebuilds the viewport
    /// alone.
    static BODY_SCREEN_BUILDS: Cell<u32> = const { Cell::new(0) };
    static BODY_VIEW_BUILDS: Cell<u32> = const { Cell::new(0) };
}

/// The viewport subtree: the only part of the screen that reads the camera.
struct BodyView {
    state: Rc<AppState>,
    vw: f32,
    vh: f32,
}

impl std::fmt::Debug for BodyView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BodyView").finish_non_exhaustive()
    }
}

vieww::widget_node_from!(BodyView);

impl Widget for BodyView {
    fn debug_name(&self) -> &'static str {
        "BodyView"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        BODY_VIEW_BUILDS.with(|n| n.set(n.get() + 1));
        let pose = self.state.pose.get();
        // A picture drawn in the background rebuilds this when it lands.
        let _ = self.state.settle.landed.get();
        let profile = ctx.inherit_or(vieww::foundation::QualityProfile::HIGH);
        // The callout keeps clear of what floats at the top, and that sits
        // below the status bar.
        let over = ctx.inherit_or(vieww::ViewMetrics::default()).safe_area.top;
        viewport(&self.state, &pose, *profile, (self.vw, self.vh), over)
    }
}

// ---------------------------------------------------------------------------
// The viewport
// ---------------------------------------------------------------------------

fn viewport(
    state: &Rc<AppState>,
    pose: &anatomy::Pose,
    profile: vieww::foundation::QualityProfile,
    (vw, vh): (f32, f32),
    over: f32,
) -> WidgetNode {
    let frame = body_frame(state, pose, profile, vw, vh);
    let figure = {
        let mut cache = state.figure_cache.borrow_mut();
        match &*cache {
            Some((of, figure)) if *of == frame => figure.clone(),
            _ => {
                let figure = figure_of(&frame);
                *cache = Some((frame.clone(), figure.clone()));
                figure
            }
        }
    };

    // A pinch reports its spread relative to its start; the rig wants the
    // change since the last update.
    let last_scale = Rc::new(Cell::new(1.0_f32));

    GestureDetector::new()
        .on_tap({
            let state = state.clone();
            move |tap| pick_body(&state, tap.local.dx, tap.local.dy)
        })
        .on_drag_update({
            let state = state.clone();
            move |d| {
                let mut rig = state.rig.borrow_mut();
                rig.orbit(d.delta.dx, d.delta.dy);
                rig.publish();
            }
        })
        .on_scale_start({
            let last = last_scale.clone();
            move |_s| last.set(1.0)
        })
        .on_scale_update({
            let state = state.clone();
            let last = last_scale.clone();
            move |s| {
                let step = s.scale / last.get().max(0.01);
                last.set(s.scale);
                let mut rig = state.rig.borrow_mut();
                rig.zoom_by(step);
                rig.pan(s.focal_delta.dx, s.focal_delta.dy);
                rig.publish();
            }
        })
        .on_scroll({
            let state = state.clone();
            move |e| {
                // A wheel notch (~50 px of content) is a 10% step.
                let mut rig = state.rig.borrow_mut();
                rig.zoom_by((1.0 + e.delta.dy * 0.002).clamp(0.5, 2.0));
                rig.publish();
            }
        })
        .child(Stack::new().children(children![
                // The ground the figure stands on, which never changes, and
                // over it the part of the frame the figure is in (`figure_of`).
                Container::new().color(figure.ground).width(vw).height(vh),
                Positioned::new()
                    .left(figure.left * vw)
                    .top(figure.top * vh)
                    .child(
                        Image::new(figure.image.clone())
                            .width((figure.right - figure.left) * vw)
                            .height((figure.bottom - figure.top) * vh)
                            .fit(vieww::foundation::BoxFit::Fill)
                            .label("The body. Tap a region to open it; drag to turn, pinch to zoom."),
                    ),
                // A symmetric cool wash — the card can ride high or low, so
                // both ends of the scene need somewhere to sit. Two bands,
                // not one sheet over the whole picture: between them the wash
                // is fully clear, and a clear gradient still costs a blend for
                // every pixel under it — three fifths of the screen, on every
                // frame the body moves.
                Positioned::new()
                    .left(0.0)
                    .top(0.0)
                    .child(
                        Container::new()
                            .decoration(BoxDecoration::new().gradient(
                                vieww::foundation::Gradient::vertical()
                                    .with_stops(&[(0.0, Color::rgba(13, 20, 34, 150)), (1.0, Color::rgba(10, 14, 22, 0))]),
                            ))
                            .width(vw)
                            .height(vh * 0.18),
                    ),
                Positioned::new()
                    .left(0.0)
                    .bottom(0.0)
                    .child(
                        Container::new()
                            .decoration(BoxDecoration::new().gradient(
                                vieww::foundation::Gradient::vertical()
                                    .with_stops(&[(0.0, Color::rgba(8, 11, 18, 0)), (1.0, Color::rgba(8, 11, 18, 170))]),
                            ))
                            .width(vw)
                            .height(vh * 0.20),
                    ),
                organ_callout(state, pose, (vw, vh), over),
            ]))
        .into()
}

/// The share of a frame the 3D pass may take; the rest is the card, the
/// composite and the present (SO-01: it was a fixed 8 ms, which is the whole
/// frame at 120 Hz).
const BUDGET_SHARE: f32 = 0.5;
/// The quality governor's floor (fraction of logical size). It was tried at
/// 0.3 for a less blocky turning body, and that cost too much where the floor
/// is reached at all: a Galaxy A04s drew the sheet's animation at 6 frames a
/// second on its CPU and 12 on its GPU path, 90 to 170 ms a frame (Firebase
/// Test Lab, 2026-12-27). Motion is kept moving; the body is drawn whole as
/// soon as it is at rest (`is_at_rest`).
const MIN_SCALE: f32 = 0.22;
/// The widest buffer a *settled* frame may use; a moving one stays at
/// [`anatomy::MAX_INTERNAL_WIDTH`].
const SETTLED_MAX_WIDTH: u32 = 1600;

/// The scale the settled body renders at: the tier's ceiling, never above 1.0,
/// a little less with the x-ray on (more geometry).
pub(crate) fn settled_scale(profile: vieww::foundation::QualityProfile, xray: f32) -> f32 {
    profile.max_internal_scale.min(1.0) * (1.0 - 0.2 * xray)
}

/// The 3D budget in ms for a display whose frames arrive every `period_ms`.
pub(crate) fn budget_ms(period_ms: f32) -> f32 {
    period_ms * BUDGET_SHARE
}

/// The frame period the governor budgets against: the display's own when
/// the platform knows it, else the one learned from the frames themselves.
///
/// The learned one is a trap on a fast display. It is the gap between this
/// app's renders, so a body that takes 8 ms to draw on a 120 Hz phone misses
/// every other frame, measures 16.7 ms gaps, takes the display for a 60 Hz
/// one, allows itself half of *that*, and stays at half the phone's rate for
/// good: 59 to 79 frames a second on a Galaxy S23 Ultra (Firebase Test Lab,
/// 2026-12-30). The display's own period does not move when the app is late.
pub(crate) fn governed_period(display_ms: Option<f32>, learned_ms: f32) -> f32 {
    display_ms
        .filter(|ms| ms.is_finite() && *ms > 0.0)
        .unwrap_or(learned_ms)
}

/// Fold one observed gap between moving renders into the running frame
/// period. Gaps outside a plausible display rate are ignored (a pause is not
/// a refresh rate).
pub(crate) fn observe_period(period_ms: f32, gap_ms: f32) -> f32 {
    if (3.0..=40.0).contains(&gap_ms) {
        (period_ms * 0.8 + gap_ms * 0.2).clamp(4.0, 33.4)
    } else {
        period_ms
    }
}

/// The least a swaying figure may be reduced to, per side, and still be
/// worth swaying: under this it reads as blocks, not as a body.
pub const SWAY_MIN_SCALE: f32 = 0.4;
/// How many coarse sway frames in a row end the sway: about a quarter of a
/// second at the rate such a phone manages.
const COARSE_SWAY_FRAMES: u8 = 8;

/// How many frames in a row the pose must be unchanged, while something
/// else animates, before the body counts as at rest and is drawn whole.
const REST_FRAMES: u8 = 6;

/// Whether a pose unchanged for `held` frames is a body at rest.
pub(crate) fn is_at_rest(held: u8) -> bool {
    held >= REST_FRAMES
}

/// Whether a sway drawn at `scale` of the screen, per side, is worth drawing.
pub(crate) fn sway_is_worth_drawing(scale: f32) -> bool {
    scale >= SWAY_MIN_SCALE
}

/// The part of a rendered frame the figure is in.
#[derive(Debug, Clone)]
pub struct Figure {
    /// The frame cut down to the figure, with a little ground around it.
    pub image: vieww::foundation::Image,
    /// Where that sits in the whole frame, as fractions of its width and
    /// height.
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// The flat colour everywhere else.
    pub ground: Color,
}

/// Texels of ground kept around the figure: the picture is enlarged with a
/// filter that reads its neighbours, and the cut edge must be ground on both
/// sides for the seam not to show.
const FIGURE_MARGIN: usize = 2;

/// Cut a rendered frame down to the figure in it.
///
/// The renderer fills the frame with one flat ground and draws a standing
/// body on it: a tall, narrow shape in a screen-shaped picture. Put on screen
/// whole, every frame the body moved redrew the whole screen — the ground
/// included, which had not changed — and on a phone that draws on its CPU
/// that was most of the frame: 32 ms of drawing on a Galaxy A06 for a figure
/// that sways (Firebase Test Lab, 2026-12-26). The ground is a colour, so it
/// is drawn as one, once; what changes is the box the figure is in, and that
/// is all that is enlarged, composited and presented.
///
/// A frame that is not flat ground at its corners, or whose figure nearly
/// fills it (zoomed in), is returned whole.
pub fn figure_of(frame: &vieww::foundation::Image) -> Figure {
    let (w, h) = (frame.width() as usize, frame.height() as usize);
    let px = frame.pixels();
    let texel = |x: usize, y: usize| &px[(y * w + x) * 4..(y * w + x) * 4 + 4];
    let whole = |ground: Color| Figure {
        image: frame.clone(),
        left: 0.0,
        top: 0.0,
        right: 1.0,
        bottom: 1.0,
        ground,
    };
    if w < 8 || h < 8 || px.len() < w * h * 4 {
        return whole(Color::BLACK);
    }
    let corner = texel(0, 0);
    let ground = Color::rgba(corner[0], corner[1], corner[2], corner[3]);
    if [(w - 1, 0), (0, h - 1), (w - 1, h - 1)].iter().any(|&(x, y)| texel(x, y) != corner) {
        return whole(ground);
    }
    let row_is_ground = |y: usize| px[y * w * 4..(y + 1) * w * 4].chunks_exact(4).all(|t| t == corner);
    let Some(first) = (0..h).find(|&y| !row_is_ground(y)) else {
        return whole(ground);
    };
    let last = (first..h).rev().find(|&y| !row_is_ground(y)).unwrap_or(first);
    let column_is_ground = |x: usize| (first..=last).all(|y| texel(x, y) == corner);
    let leftmost = (0..w).find(|&x| !column_is_ground(x)).unwrap_or(0);
    let rightmost = (leftmost..w).rev().find(|&x| !column_is_ground(x)).unwrap_or(w - 1);

    let (x0, y0) = (leftmost.saturating_sub(FIGURE_MARGIN), first.saturating_sub(FIGURE_MARGIN));
    let (x1, y1) = ((rightmost + 1 + FIGURE_MARGIN).min(w), (last + 1 + FIGURE_MARGIN).min(h));
    // Nothing worth a copy: the figure has the frame nearly to itself.
    if (x1 - x0) * (y1 - y0) * 5 > w * h * 4 {
        return whole(ground);
    }
    let mut cut = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        cut.extend_from_slice(&px[(y * w + x0) * 4..(y * w + x1) * 4]);
    }
    Figure {
        image: vieww::foundation::Image::from_rgba8(cut, (x1 - x0) as u32, (y1 - y0) as u32),
        left: x0 as f32 / w as f32,
        top: y0 as f32 / h as f32,
        right: x1 as f32 / w as f32,
        bottom: y1 as f32 / h as f32,
        ground,
    }
}

/// The body's image for this frame — reused when nothing it depends on
/// changed, rendered at the device's own pace when something did.
///
/// **The governor.** Each render while moving is timed against half the
/// display's own frame period. Over budget, the next renders drop a step in
/// resolution; well under, they climb back. **Settling.** When the camera
/// stops, one render at the tier's settled scale replaces the motion frame,
/// and the cache holds it.
fn body_frame(
    state: &Rc<AppState>,
    pose: &anatomy::Pose,
    profile: vieww::foundation::QualityProfile,
    vw: f32,
    vh: f32,
) -> vieww::foundation::Image {
    use vieww::animation::Ticker;
    // **Moving means the picture is moving.** The rig also animates things
    // that are not the body — the card sliding up, the pill — and while only
    // those run the camera is where it was. Counting that as motion redrew a
    // body that had not changed at the governor's reduced size: on a Galaxy
    // A06 the figure turned to squares whenever the sheet opened or closed
    // (the phone's own frame, Firebase Test Lab, 2026-12-27). A pose equal to
    // the one last drawn is a body at rest, whatever else is in flight, and
    // gets the settled frame.
    let posed = |cached: &(anatomy::Pose, Option<usize>, u32, u32, bool, vieww::foundation::Image)| {
        cached.0 == *pose && cached.1 == state.selected.get()
    };
    // …once it has *stayed* there. A spring's tail moves the camera on some
    // frames and not on others; taking the first unchanged frame as rest drew
    // the full settled picture between two reduced ones, over and over, for
    // as long as the tail lasted — 90 ms of rendering a frame through the
    // sheet's whole animation on a Galaxy A04s (Firebase Test Lab,
    // 2026-12-27). Until the pose has held for [`REST_FRAMES`] frames the
    // reduced frame already drawn for it stays up, which costs nothing.
    let unchanged = state.frame_cache.borrow().as_ref().is_some_and(posed);
    let held = if unchanged { state.still_frames.get().saturating_add(1) } else { 0 };
    state.still_frames.set(held);
    let animating = state.rig.borrow().is_animating();
    let moving = animating && !is_at_rest(held);
    let full = settled_scale(profile, pose.xray);
    let motion_cap = anatomy::RENDER_SCALE * (1.0 - 0.2 * pose.xray);
    let scale = if moving { state.quality.get().min(motion_cap) } else { full };
    let cap = if moving { anatomy::MAX_INTERNAL_WIDTH } else { SETTLED_MAX_WIDTH };
    let bw = ((vw * scale) as u32).clamp(2, cap);
    let bh = ((bw as f32) * vh / vw.max(1.0)) as u32;
    let selected = state.selected.get();

    // The pose is the one on screen and has not yet held long enough to be
    // called rest: what is on screen stays, whichever kind of frame it is.
    if unchanged && animating && !is_at_rest(held) {
        if let Some((.., img)) = state.frame_cache.borrow().as_ref() {
            return img.clone();
        }
    }
    if let Some((p, s, w, h, m, img)) = state.frame_cache.borrow().as_ref() {
        if p == pose && *s == selected && *w == bw && *h == bh && *m == moving {
            return img.clone();
        }
    }

    // ---- at rest: the sharp picture, off this thread when it is slow ------
    let key: crate::SettleKey = (*pose, selected, bw, bh);
    if !moving {
        if let Some((image, stats)) = state.settle.take(&key) {
            *state.stats.borrow_mut() = stats;
            *state.frame_cache.borrow_mut() = Some((*pose, selected, bw, bh, false, image.clone()));
            return image;
        }
        let period = governed_period(state.display_period_ms.get(), state.frame_period_ms.get());
        let shown = state.frame_cache.borrow().as_ref().map(|(.., img)| img.clone());
        if let (true, Some(shown)) = (state.settle.cost_ms.get() > period, shown) {
            if !state.settle.awaits(&key) {
                state.parts.set_moving(false);
                let mut scene = state.scene.borrow_mut();
                anatomy::apply_pose(&mut scene, &state.parts, &state.placements, pose, selected);
                state.settle.start(key, scene.clone());
            }
            // What is up stays up until the sharp one lands.
            return shown;
        }
    }

    let started = std::time::Instant::now();
    state.parts.set_moving(moving);
    let image = anatomy::render_frame(
        &mut state.scene.borrow_mut(),
        &state.parts,
        &state.placements,
        pose,
        selected,
        bw,
        bh,
        Some(&state.stats),
    );
    if moving {
        if let Some(last) = state.last_moving_render.replace(Some(started)) {
            let gap = started.duration_since(last).as_secs_f32() * 1000.0;
            state.frame_period_ms.set(observe_period(state.frame_period_ms.get(), gap));
        }
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        let budget = budget_ms(governed_period(
            state.display_period_ms.get(),
            state.frame_period_ms.get(),
        ));
        let q = state.quality.get();
        let next = if ms > budget {
            q * 0.85
        } else if ms < budget * 0.55 {
            q * 1.05
        } else {
            q
        };
        state.quality.set(next.clamp(MIN_SCALE, anatomy::RENDER_SCALE));
        // **A sway this phone can only draw in blocks is switched off.** The
        // governor keeps the frame rate by spending resolution, which is the
        // right trade while a finger is turning the body and the wrong one
        // for a decoration: on a Galaxy A06 the resting figure swayed for
        // eight seconds after every touch at the governor's floor, a body
        // made of squares (the phone's own frame, Firebase Test Lab,
        // 2026-12-26). When the sway alone has been that coarse for a
        // quarter of a second, it stops for the session; the camera settles
        // and the figure is drawn once, sharp, and held.
        if state.rig.borrow().only_sways() && !sway_is_worth_drawing(scale) {
            let coarse = state.coarse_sway_frames.get().saturating_add(1);
            state.coarse_sway_frames.set(coarse);
            if coarse >= COARSE_SWAY_FRAMES {
                state.rig.borrow_mut().set_sways(false);
            }
        } else {
            state.coarse_sway_frames.set(0);
        }
    } else {
        state.last_moving_render.set(None);
        state.settle.cost_ms.set(started.elapsed().as_secs_f32() * 1000.0);
    }
    *state.frame_cache.borrow_mut() = Some((*pose, selected, bw, bh, moving, image.clone()));
    image
}

/// The brand and the corpus line, floating at the top.
fn top_bar(state: &Rc<AppState>, vw: f32, over: f32) -> WidgetNode {
    let topics = state.db.topics.len();
    Positioned::new()
        .left(20.0)
        .top(over + 16.0)
        .width((vw - 40.0 - HIT - 8.0).max(60.0))
        .child(
            Flex::column()
                .spacing(2.0)
                .cross_axis_alignment(CrossAxisAlignment::Start)
                .children(children![
                    Text::new("SOMA").style(style(22.0, FontWeight::Bold, crate::INK, 5.0)),
                    Text::new(format!("{} health topics · offline", group(topics))).style(style(
                        CAPTION,
                        FontWeight::Medium,
                        crate::MUTED,
                        0.4
                    )),
                ]),
        )
        .into()
}

/// `11043` -> `11,043`.
fn group(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The camera's round buttons, top-right: zoom in and out, turn left and
/// right a quarter, and — once the person has moved the camera — recenter.
fn camera_controls(
    state: &Rc<AppState>,
    pill: f32,
    vw: f32,
    vh: f32,
    over: f32,
) -> WidgetNode {
    let moved = state.rig.borrow().camera_is_user();
    let button =
        |child: WidgetNode, label: &'static str, act: Rc<dyn Fn(&AppState)>| -> WidgetNode {
            let state = state.clone();
            Semantics::button(label)
                .child(
                    PressTap::new()
                        .on_tap(move |_| {
                            act(&state);
                            let mut rig = state.rig.borrow_mut();
                            rig.poke();
                            rig.publish();
                        })
                        .child(
                            SizedBox::square(HIT).child(
                                Center::new().child(
                                    Container::new()
                                        .decoration(
                                            BoxDecoration::new()
                                                .color(crate::CARD_GLASS)
                                                .radius(18.0)
                                                .border(vieww::foundation::Border::new(
                                                    crate::EDGE,
                                                    1.0,
                                                )),
                                        )
                                        .width(36.0)
                                        .height(36.0)
                                        .child(Center::new().child(child)),
                                ),
                            ),
                        ),
                )
                .into()
        };
    let icon = |data| -> WidgetNode { Icon::new(data).size(18.0).color(crate::INK).into() };

    let mut column: Vec<WidgetNode> = vec![
        button(
            icon(icons::add()),
            "Zoom in",
            Rc::new(|s: &AppState| s.rig.borrow_mut().step_zoom(1.35)),
        ),
        button(
            icon(icons::remove()),
            "Zoom out",
            Rc::new(|s: &AppState| s.rig.borrow_mut().step_zoom(1.0 / 1.35)),
        ),
        button(
            icon(icons::chevron_left()),
            "Turn left",
            Rc::new(|s: &AppState| s.rig.borrow_mut().turn_by(-std::f32::consts::FRAC_PI_2)),
        ),
        button(
            icon(icons::chevron_right()),
            "Turn right",
            Rc::new(|s: &AppState| s.rig.borrow_mut().turn_by(std::f32::consts::FRAC_PI_2)),
        ),
    ];
    if moved {
        column.push(button(
            recenter_glyph(),
            "Recenter",
            Rc::new(|s: &AppState| s.rig.borrow_mut().recenter()),
        ));
    }

    // Top-right while the card rests low; bottom-right once it rides high,
    // so the card never covers them.
    let column_h = column.len() as f32 * (HIT + 2.0);
    let high = pill > 0.5;
    // Clear of the status bar, and of the system's buttons below.
    let top = if high { vh - column_h - 12.0 } else { over + 12.0 };
    // Bottom-left once the card rides high: the organ's callout sits
    // below the organ, near the middle, and must not land on them.
    let left = if high { 10.0 } else { vw - HIT - 10.0 };
    Positioned::new()
        .left(left)
        .top(top)
        .child(Flex::column().spacing(2.0).children(column))
        .into()
}

/// A target: ring and centre dot.
fn recenter_glyph() -> WidgetNode {
    CustomPaint::sized(
        Size::new(18.0, 18.0),
        DrawOnce::new(|_size| {
            use vieww::widget::DrawInstruction::*;
            vec![
                FillCircle {
                    center: Offset::new(9.0, 9.0),
                    radius: 7.5,
                    color: crate::INK,
                },
                FillCircle {
                    center: Offset::new(9.0, 9.0),
                    radius: 5.8,
                    color: crate::CARD_GLASS,
                },
                FillCircle {
                    center: Offset::new(9.0, 9.0),
                    radius: 2.6,
                    color: crate::ACCENT,
                },
            ]
        }),
    )
    .into()
}

/// A label pinned to the targeted organ's projected screen position. It
/// names the organ, the answer it is pinned for and the words that matched
/// — the citation of *this* query, not a generic source line.
fn organ_callout(
    state: &Rc<AppState>,
    pose: &anatomy::Pose,
    (vw, vh): (f32, f32),
    over: f32,
) -> WidgetNode {
    let Some(organ_index) = state.selected.get() else {
        return nothing();
    };
    let organ = &state.db.organs[organ_index];
    let opacity = ((pose.xray - 0.2) / 0.5).clamp(0.0, 1.0);
    if opacity < 0.08 {
        return nothing();
    }
    let at = state.placements[organ_index].anchor;
    let Some((fx, fy, depth)) = anatomy::project(&pose.camera, vw, vh, at) else {
        return nothing();
    };
    if depth <= 0.0 || fx < -20.0 || fx > vw + 20.0 || fy < -20.0 || fy > vh + 20.0 {
        return nothing();
    }

    // What the callout cites: the open answer, else the leading result.
    let topic_index = state
        .topic
        .get()
        .or_else(|| state.results.get().first().map(|h| h.topic));
    let topic = topic_index.and_then(|i| state.db.topics.get(i));
    let terms: Vec<String> = if state.topic.get().is_some() {
        state.answer_terms.get()
    } else {
        search::tokenize(&state.query.get().text)
    };
    let why = match topic {
        Some(t) if !terms.is_empty() => {
            format!("“{}” · matched {}", short(t.title, 28), terms.join(", "))
        }
        Some(t) => format!("“{}”", short(t.title, 34)),
        None => String::new(),
    };
    let source = topic.map(|t| host(t.url)).unwrap_or_default();

    // The fade is baked into the colours rather than wrapped in an
    // `Opacity`: a `Positioned` must be the Stack's direct child to be
    // positioned at all, and one widget of wrapping would hide it.
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
    let a = |v: u8| ((v as f32 * opacity) as u8).min(v);
    let mut lines: Vec<WidgetNode> = vec![Flex::row()
        .spacing(7.0)
        .children(children![
            Container::new()
                .decoration(
                    BoxDecoration::new()
                        .color(crate::ACCENT.with_alpha(a(255)))
                        .radius(4.0)
                )
                .width(8.0)
                .height(8.0),
            Text::new(organ.name.to_owned()).style(style(
                13.0,
                FontWeight::Bold,
                crate::INK.with_alpha(a(255)),
                0.3
            )),
        ])
        .into()];
    if !why.is_empty() {
        lines.push(
            Text::new(why)
                .style(style(
                    MICRO,
                    FontWeight::Medium,
                    crate::INK.with_alpha(a(220)),
                    0.1,
                ))
                .max_lines(2)
                .overflow(vieww::text::TextOverflow::Ellipsis)
                .into(),
        );
    }
    if !source.is_empty() {
        lines.push(
            Text::new(source)
                .style(style(
                    MICRO,
                    FontWeight::Regular,
                    crate::MUTED.with_alpha(a(230)),
                    0.2,
                ))
                .max_lines(1)
                .overflow(vieww::text::TextOverflow::Ellipsis)
                .into(),
        );
    }
    let chip = Container::new()
        .decoration(
            BoxDecoration::new()
                .color(Color::rgba(10, 16, 26, a(225)))
                .radius(12.0)
                .border(vieww::foundation::Border::new(
                    crate::ACCENT.with_alpha(a(140)),
                    1.0,
                ))
                .shadow(Shadow::new(
                    Color::rgba(0, 0, 0, a(120)),
                    Offset::new(0.0, 4.0),
                    14.0,
                )),
        )
        .padding(EdgeInsets::symmetric(10.0, 8.0))
        .child(
            Flex::column()
                .spacing(2.0)
                .cross_axis_alignment(CrossAxisAlignment::Start)
                .children(lines),
        );

    // The callout sits on the organ's side away from the card: below it
    // when the card rides high, above it when the card rests low — and
    // never on the title or the camera's buttons. The leader line always
    // points at the organ.
    let leader: WidgetNode = Padding::new(EdgeInsets::only(23.0, 0.0, 0.0, 0.0))
        .child(
            Container::new()
                .decoration(BoxDecoration::new().color(crate::ACCENT.with_alpha(a(110))))
                .width(1.5)
                .height(24.0),
        )
        .into();
    let place = callout_place((fx, fy), (vw, vh), over, pose.pill > 0.5);
    let column = if place.below {
        children![leader, chip]
    } else {
        children![chip, leader]
    };
    Positioned::new()
        .left(place.left)
        .top(place.top)
        .width(place.width)
        .child(
            Flex::column()
                .cross_axis_alignment(CrossAxisAlignment::Start)
                .children(column),
        )
        .into()
}

/// How tall the callout is taken to be, leader included: a name, two lines
/// of why and a source, in their chip.
const CALLOUT_HEIGHT: f32 = 98.0;
/// Where the title and the corpus line end, below the status bar.
const TITLE_END: f32 = 70.0;
/// How far down the camera's buttons run from their top, all five of them.
const CONTROLS_RUN: f32 = 5.0 * (HIT + 2.0);

/// Where the organ's callout goes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CalloutPlace {
    left: f32,
    top: f32,
    width: f32,
    /// Under the organ, its leader pointing up; else over it.
    below: bool,
}

/// Place the callout for an organ seen at `(fx, fy)` on a `(vw, vh)` screen
/// whose status bar is `over` tall, with the card riding `high` or resting
/// low.
///
/// It goes on the organ's side away from the card — and it gives way to what
/// was there first. An organ near the top of the screen (the head, on every
/// phone) used to put its callout on the title, with the zoom buttons on top
/// of both and the callout's own words running out under them.
fn callout_place((fx, fy): (f32, f32), (vw, vh): (f32, f32), over: f32, high: bool) -> CalloutPlace {
    // The camera's buttons: a column on the right from the top while the
    // card rests low, on the left from the bottom once it rides high.
    let column = HIT + 18.0;
    // Over the organ when the card is low — unless that is where the title
    // is, and then under it.
    let over_organ = fy - CALLOUT_HEIGHT;
    let below = high || over_organ < over + TITLE_END;
    let top = if below {
        (fy + 6.0).min(vh - CALLOUT_HEIGHT).max(over + TITLE_END)
    } else {
        over_organ
    };
    let beside_controls = if high {
        top + CALLOUT_HEIGHT > vh - CONTROLS_RUN - 12.0
    } else {
        top < over + 12.0 + CONTROLS_RUN
    };
    let (min_left, max_right) = match (beside_controls, high) {
        (true, true) => (column, vw - 8.0),
        (true, false) => (8.0, vw - column),
        (false, _) => (8.0, vw - 8.0),
    };
    let width = (vw * 0.62).min(260.0).min(max_right - min_left);
    CalloutPlace {
        left: (fx - 24.0).clamp(min_left, (max_right - width).max(min_left)),
        top,
        width,
        below,
    }
}

/// The first `n` characters of `s`, with an ellipsis when cut.
fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(n.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

/// `https://my.example.org/a/b` -> `my.example.org`.
fn host(url: &str) -> String {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("")
        .to_owned()
}

// ---------------------------------------------------------------------------
// The floating card
// ---------------------------------------------------------------------------

/// The floating search card: the pill on top, then suggestions, results or
/// the open answer, in one glass sheet that rides the `pill` spring.
///
/// At rest (`panel = 0`) it is the pill and a row of suggestions, low over
/// the body's feet. Alive (`panel = 1`) it grows to hold the answer, and
/// `pill` decides which end of the scene it floats toward.
fn floating_card(
    state: &Rc<AppState>,
    (panel, pill): (f32, f32),
    vw: f32,
    vh: f32,
    over: f32,
    ratio: f32,
) -> WidgetNode {
    let query = state.query.get();
    let has_query = !query.text.trim().is_empty();
    let topic_open = state.topic.get().is_some();

    // Never shorter than the search pill and its padding: on a phone held
    // sideways 18% of the height is less than that.
    let collapsed = 112.0_f32.min(vh * 0.18).max(78.0);
    let expanded = if topic_open {
        (vh * 0.56).min(540.0)
    } else {
        (vh * 0.46).min(450.0)
    };
    // **The card rises and grows in whole device pixels.** The springs hand
    // over a fraction of a pixel that is new every frame, and at each one the
    // card's corners, its border, its shadow and every chip in it were at a
    // new place between pixels and were drawn for the first time: a Redmi
    // Note 7 spent 15 to 27 ms of each of those frames preparing them.
    let on_pixels = |v: f32| {
        if ratio.is_finite() && ratio > 0.0 {
            (v * ratio).round() / ratio
        } else {
            v
        }
    };
    let card_h = on_pixels(collapsed + (expanded - collapsed) * panel);

    // Where the card floats: `pill` 0 parks it at the bottom edge, 1 lifts
    // it under the brand line, and the spring glides between.
    // Under the top bar, but never so low that the card runs off the end:
    // a small phone with its keyboard up has little room between the two.
    let high_top = (over + 76.0).min((vh - card_h - 8.0).max(over + 8.0));
    let low_top = (vh - card_h - 16.0).max(high_top);
    let top = on_pixels(low_top + (high_top - low_top) * pill);

    let body: WidgetNode = if topic_open {
        answer_card(state)
    } else if has_query {
        results_card(state)
    } else {
        hint_row(state)
    };
    // No room for suggestions under the pill on a phone held sideways; the
    // pill is the point, and it gets the card to itself.
    let pill_only = !topic_open && !has_query && card_h < 104.0;

    Positioned::new()
        .left(12.0)
        .top(top)
        .width(vw - 24.0)
        .child(
            Container::new()
                .decoration(
                    BoxDecoration::new()
                        .color(crate::CARD_GLASS)
                        .radius(24.0)
                        .border(vieww::foundation::Border::new(crate::EDGE, 1.0))
                        // A shadow the card's own height can hold. Under a
                        // 34-point blur the collapsed card was all shadow
                        // edge and no middle, so no part of it could be
                        // kept as the card grew: it was blurred whole, at a
                        // new size, every frame of the rise (15 to 27 ms of
                        // each on a Redmi Note 7). At 8 points its corners
                        // are made once and its sides stretch.
                        .shadow(Shadow::new(
                            Color::rgba(0, 0, 0, 130),
                            Offset::new(0.0, 6.0),
                            8.0,
                        )),
                )
                .padding(EdgeInsets::symmetric(14.0, 10.0))
                .height(card_h)
                .child(
                    Flex::column()
                        .spacing(8.0)
                        .cross_axis_alignment(CrossAxisAlignment::Stretch)
                        .children(if pill_only {
                            children![search_pill(state)]
                        } else {
                            children![search_pill(state), Flexible::new(1).child(body)]
                        }),
                ),
        )
        .into()
}

/// The pill: the search field, the mode badge, and the clear button.
fn search_pill(state: &Rc<AppState>) -> WidgetNode {
    let value = state.query.get();
    let non_empty = !value.text.trim().is_empty() || state.topic.get().is_some();
    let regex_on = regex_active(state);

    SizedBox::height(48.0)
        .child(
            Flex::row()
                .spacing(10.0)
                .cross_axis_alignment(CrossAxisAlignment::Center)
                .children(children![
                    search_icon(),
                    Flexible::new(1).child(
                        TextField::new(value)
                            .size(ROW)
                            .color(crate::INK)
                            .placeholder("Ask about a symptom, organ or condition")
                            .placeholder_color(crate::MUTED)
                            .on_changed(Rc::new({
                                let state = state.clone();
                                move |next: TextEditingValue| {
                                    state.query.set(next);
                                    run_search(&state);
                                }
                            })),
                    ),
                    if non_empty && regex_on {
                        badge("REGEX", crate::ACCENT)
                    } else {
                        nothing()
                    },
                    if non_empty {
                        clear_button(state)
                    } else {
                        nothing()
                    },
                ]),
        )
        .into()
}

fn regex_active(state: &Rc<AppState>) -> bool {
    let q = state.query.get();
    let text = q.text.trim();
    !text.is_empty() && crate::search::looks_like_regex(text) && !state.regex_fallback.get()
}

fn search_icon() -> WidgetNode {
    // A magnifier: a ring (outer disc in icon grey, inner disc in the
    // card's own background) and a handle line.
    CustomPaint::sized(
        Size::new(18.0, 18.0),
        DrawOnce::new(|_size| {
            use vieww::widget::DrawInstruction::*;
            vec![
                FillCircle {
                    center: Offset::new(7.4, 7.4),
                    radius: 5.2,
                    color: crate::MUTED,
                },
                FillCircle {
                    center: Offset::new(7.4, 7.4),
                    radius: 3.6,
                    color: crate::CARD_GLASS,
                },
                DrawLine {
                    from: Offset::new(11.2, 11.2),
                    to: Offset::new(15.6, 15.6),
                    color: crate::MUTED,
                    width: 1.8,
                },
            ]
        }),
    )
    .into()
}

fn clear_button(state: &Rc<AppState>) -> WidgetNode {
    let state = state.clone();
    vieww_ui_kit::icon_button(
        &skin(),
        "Clear search",
        Icon::new(icons::close()).size(15.0).color(crate::INK).into(),
        Color::rgba(255, 255, 255, 26),
        move || clear(&state),
    )
}

fn badge(label: &str, color: Color) -> WidgetNode {
    vieww_ui_kit::badge(&skin(), label, color)
}

// ---------------------------------------------------------------------------
// Cards
// ---------------------------------------------------------------------------

/// The resting card's suggestions: where to start, one tap each.
fn hint_row(state: &Rc<AppState>) -> WidgetNode {
    let chips: Vec<WidgetNode> = [
        "chest pain",
        "tired all the time",
        "kidney stones",
        "migraine",
    ]
    .into_iter()
    .map(|q| {
        chip(
            state,
            q,
            crate::MUTED,
            Rc::new(move |s: &AppState| search_for(s, q)),
        )
    })
    .collect();
    Scrollable::horizontal(state.panel_scroll.offset())
        .child(Flex::row().spacing(6.0).children(chips))
        .into()
}

/// soma's skin for the shared kit (UX-01): only the numbers the kit's chip and
/// badge read; the rest are the same defaults any app starts from.
fn skin() -> vieww_ui_kit::Skin {
    vieww_ui_kit::Skin {
        ground: crate::GROUND,
        panel: Color::rgba(255, 255, 255, 10),
        edge: Color::rgba(255, 255, 255, 26),
        accent: crate::ACCENT,
        accent_tint: crate::ACCENT.with_alpha(26),
        ink: crate::INK,
        muted: crate::MUTED,
        danger: (crate::CORAL.with_alpha(26), crate::CORAL, crate::CORAL.with_alpha(76)),
        radius: 12.0,
        chip_radius: 10.0,
        badge_radius: 6.0,
        button_pad: (14.0, 12.0),
        button_text: 14.0,
        card_pad: (10.0, 9.0),
        chip_pad: (12.0, 8.0),
        chip_height: HIT,
        chip_text: (CAPTION, 0.2),
        badge_pad: (6.0, 3.0),
        badge_text: (MICRO, 0.8),
        press_dim: 0.3,
        toast_fill: crate::CARD_GLASS,
        toast_ink: crate::INK,
        toast_pad: (16.0, 10.0),
        toast_text: (13.0, FontWeight::Bold),
        toast_max_width: 310.0,
        toast_shadow: None,
        icon_button: (28.0, HIT),
        callout_pad: (12.0, 10.0),
        callout_text: (13.0, CAPTION),
    }
}

/// A rounded, tappable label with a 44 px target.
fn chip(state: &Rc<AppState>, label: &str, color: Color, act: Rc<dyn Fn(&AppState)>) -> WidgetNode {
    let state = state.clone();
    vieww_ui_kit::chip(&skin(), label, color, Rc::new(move || act(&state)))
}

/// The emergency card a red-flag query shows above everything else.
fn alert_card(alert: safety::Alert) -> WidgetNode {
    vieww_ui_kit::callout(&skin(), crate::CORAL, alert.title, alert.action)
}

/// The line every answer carries, and under it whose work the app shows and
/// what the figure is.
fn disclaimer() -> WidgetNode {
    Flex::column()
        .spacing(3.0)
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .children(children![
            Text::new(safety::DISCLAIMER.to_owned()).style(style(MICRO, FontWeight::Regular, crate::MUTED, 0.1)),
            Text::new(safety::CREDITS.to_owned()).style(style(
                MICRO,
                FontWeight::Regular,
                crate::MUTED.with_alpha(170),
                0.1
            )),
            Text::new(safety::FIGURE_NOTE.to_owned()).style(style(
                MICRO,
                FontWeight::Regular,
                crate::MUTED.with_alpha(170),
                0.1
            )),
        ])
        .into()
}

/// How a hit was found, as a small colored tag for its row.
fn found_tags(flags: u8) -> Vec<WidgetNode> {
    let mut out: Vec<WidgetNode> = Vec::new();
    if flags & crate::search::found::LITERAL != 0 {
        out.push(badge("TEXT", crate::MUTED));
    }
    if flags & crate::search::found::SEMANTIC != 0 {
        out.push(badge("MEANING", crate::ACCENT));
    }
    if flags & crate::search::found::GRAPH != 0 {
        out.push(badge("NEARBY", crate::CORAL));
    }
    if flags & crate::search::found::EXPANDED != 0 {
        out.push(badge("RELATED", Color::rgb(122, 162, 247)));
    }
    out
}

/// The results list, live as you type — every hit, scrollable.
fn results_card(state: &Rc<AppState>) -> WidgetNode {
    let results = state.results.get();
    let fell_back = state.regex_fallback.get();
    let alert = safety::red_flag(&state.query.get().text);

    let header = if fell_back {
        Text::new("Pattern not valid, searching the words instead".to_owned()).style(style(
            CAPTION,
            FontWeight::Medium,
            crate::CORAL,
            0.2,
        ))
    } else {
        Text::new(format!("{} answers, best first", results.len())).style(style(
            CAPTION,
            FontWeight::Medium,
            crate::MUTED,
            0.3,
        ))
    };

    let mut rows: Vec<WidgetNode> = Vec::new();
    if let Some(a) = alert {
        rows.push(alert_card(a));
    }
    rows.push(header.into());
    if results.is_empty() {
        rows.push(
            Text::new(
                "Nothing matches that yet. Try another spelling, a broader word, or tap the body.",
            )
            .style(style(BODY, FontWeight::Regular, crate::MUTED, 0.1))
            .into(),
        );
    } else {
        rows.extend(results.iter().map(|hit| result_row(state, hit)));
    }
    rows.push(disclaimer());

    Scrollable::vertical(state.panel_scroll.offset())
        .child(
            Flex::column()
                .spacing(4.0)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .children(rows),
        )
        .into()
}

fn result_row(state: &Rc<AppState>, hit: &crate::search::Hit) -> WidgetNode {
    let Some(topic) = state.db.topics.get(hit.topic) else {
        return nothing();
    };
    let organ = topic
        .organ
        .map(|i| state.db.organs[i].name)
        .unwrap_or("General");
    let index = hit.topic;
    // Kind and organ on one line, how it was found on the next: three tags
    // beside the meta line overflowed a phone's row.
    let tags = found_tags(hit.flags);

    Semantics::button(format!(
        "{}, {} in {}",
        topic.title,
        topic.kind_name(),
        organ
    ))
    .child(
        PressTap::new()
            .on_tap({
                let state = state.clone();
                move |_tap| select_topic(&state, index)
            })
            .child(
                Container::new()
                    .decoration(
                        BoxDecoration::new()
                            .color(Color::rgba(255, 255, 255, 10))
                            .radius(12.0),
                    )
                    .padding(EdgeInsets::symmetric(10.0, 9.0))
                    .child(
                        Flex::row().spacing(10.0).children(children![
                            kind_badge(topic.kind),
                            Flexible::new(1).child(
                                Flex::column()
                                    .spacing(3.0)
                                    .cross_axis_alignment(CrossAxisAlignment::Start)
                                    .children(children![
                                        Text::new(topic.title.to_owned()).style(style(
                                            ROW,
                                            FontWeight::Medium,
                                            crate::INK,
                                            0.0
                                        )),
                                        Text::new(format!("{} · {}", topic.kind_name(), organ))
                                            .style(style(
                                                CAPTION,
                                                FontWeight::Regular,
                                                crate::MUTED,
                                                0.2
                                            )),
                                        // Two to a line: three did not fit a folded phone.
                                        Flex::column()
                                            .spacing(4.0)
                                            .cross_axis_alignment(CrossAxisAlignment::Start)
                                            .children(
                                                tags.chunks(2)
                                                    .map(|two| Flex::row().spacing(5.0).children(two.to_vec()).into())
                                                    .collect::<Vec<WidgetNode>>()
                                            ),
                                    ]),
                            ),
                        ]),
                    ),
            ),
    )
    .into()
}

fn kind_color(kind: char) -> Color {
    match kind {
        'B' => crate::ACCENT,
        'S' | 'D' => crate::CORAL,
        'X' => Color::rgb(122, 162, 247),
        'T' | 'P' => Color::rgb(240, 196, 110),
        'M' => Color::rgb(184, 122, 169),
        _ => crate::MUTED,
    }
}

fn kind_badge(kind: char) -> WidgetNode {
    // One distinct letter per kind (procedures used to show as "T").
    let letter = match kind {
        'B' | 'S' | 'D' | 'X' | 'T' | 'P' | 'M' => kind.to_string(),
        _ => "G".to_owned(),
    };
    let color = kind_color(kind);
    Container::new()
        .decoration(BoxDecoration::new().color(color.with_alpha(40)).radius(8.0))
        .width(28.0)
        .height(28.0)
        .child(Center::new().child(Text::new(letter).style(style(
            13.0,
            FontWeight::Bold,
            color,
            0.3,
        ))))
        .into()
}

/// The open answer, as text: where it is in the body, the passage that
/// answers the words asked, the full article, what is nearby, and whose
/// words these are. No images — the organ itself is in the body above.
fn answer_card(state: &Rc<AppState>) -> WidgetNode {
    let Some(index) = state.topic.get() else {
        return nothing();
    };
    let Some(topic) = state.db.topics.get(index) else {
        return nothing();
    };
    let organ_line = topic
        .organ
        .map(|i| state.db.organs[i].name)
        .unwrap_or("General");
    let terms = state.answer_terms.get();
    let alert =
        safety::red_flag(&terms.join(" ")).or_else(|| safety::red_flag(&state.query.get().text));

    let body = state.db.body(index);
    let mut article = body.map_or_else(|| topic.description.to_owned(), str::to_owned);
    // An article's first heading usually restates the title ("Heart" ->
    // "What is the heart?"); showing both is a stutter, so drop it.
    {
        let title_lower = topic.title.to_lowercase();
        let restates = article
            .lines()
            .next()
            .and_then(|first| first.strip_prefix("## "))
            .is_some_and(|h| {
                let h = h.to_lowercase();
                h.contains(&title_lower) || title_lower.contains(h.trim_end_matches('?'))
            });
        if restates {
            article = article
                .split_once('\n')
                .map(|(_, rest)| rest.trim_start())
                .unwrap_or(&article)
                .to_owned();
        }
    }
    if article.trim().is_empty() {
        article = format!(
            "There is no article for this yet. Turn the body to explore the {}, or search for a condition that affects it.",
            organ_line.to_lowercase()
        );
    }
    // The matched line, unless it is the article's own opening line —
    // then the article already leads with it.
    let opening = article
        .lines()
        .map(str::trim)
        .find(|l| l.len() >= 30 && !l.starts_with('#'))
        .unwrap_or("");
    let passage = matched_passage(&article, &terms).filter(|p| {
        let plain: String = p.chars().filter(|c| *c != '*').collect();
        !opening.starts_with(plain.trim_end_matches('…').trim())
    });
    let article = flatten_headings(&article);

    let mut blocks: Vec<WidgetNode> = Vec::new();
    if let Some(a) = alert {
        blocks.push(alert_card(a));
    }
    // Header: back, kind, organ, then the title.
    blocks.push(
        Flex::row()
            .spacing(8.0)
            .cross_axis_alignment(CrossAxisAlignment::Center)
            .children(children![
                back_button(state),
                kind_badge(topic.kind),
                Flexible::new(1).child(
                    Text::new(format!("{} · {}", db::kind_name(topic.kind), organ_line))
                        .style(style(CAPTION, FontWeight::Bold, crate::ACCENT, 0.6)),
                ),
            ])
            .into(),
    );
    blocks.push(
        Text::new(topic.title.to_owned())
            .style(style(TITLE, FontWeight::Bold, crate::INK, -0.2))
            .into(),
    );
    if let Some(p) = passage {
        blocks.push(
            Flex::row()
                .spacing(10.0)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .children(children![
                    Container::new()
                        .decoration(BoxDecoration::new().color(crate::ACCENT).radius(2.0))
                        .width(3.0),
                    Flexible::new(1).child(Markdown::new(p)),
                ])
                .into(),
        );
    }
    blocks.push(Markdown::new(article).into());

    let related = related_topics(state, index);
    if !related.is_empty() {
        blocks.push(
            Flex::column()
                .spacing(2.0)
                .cross_axis_alignment(CrossAxisAlignment::Start)
                .children(children![
                    Text::new("NEARBY IN THE BODY".to_owned()).style(style(
                        MICRO,
                        FontWeight::Bold,
                        crate::MUTED,
                        1.4
                    )),
                    flow(related, 6.0),
                ])
                .into(),
        );
    }
    blocks.push(source_line(topic));
    blocks.push(disclaimer());
    blocks.push(SizedBox::height(8.0).into());

    Stack::new()
        .children(children![
            Scrollable::vertical(state.answer_scroll.offset()).child(
                Flex::column()
                    .spacing(10.0)
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .children(blocks),
            ),
            // The fade says "there is more below" without stealing the touch.
            Positioned::new().left(0.0).right(0.0).bottom(0.0).child(
                IgnorePointer::new().child(
                    Container::new()
                        .decoration(BoxDecoration::new().gradient(
                            vieww::foundation::Gradient::vertical().with_stops(&[
                                (0.0, Color::rgba(16, 22, 35, 0)),
                                (1.0, Color::rgba(16, 22, 35, 200)),
                            ]),
                        ))
                        .height(22.0),
                )
            ),
        ])
        .into()
}

fn back_button(state: &Rc<AppState>) -> WidgetNode {
    let state = state.clone();
    vieww_ui_kit::icon_button(
        &skin(),
        "Back",
        Icon::new(icons::chevron_left()).size(18.0).color(crate::INK).into(),
        Color::rgba(255, 255, 255, 18),
        move || go_back(&state),
    )
}

/// The line of `article` that carries the most query terms, with those
/// words in bold — the sentence that answers the question asked, shown
/// before the article it comes from. The corpus breaks paragraphs with
/// single newlines, so a line is a paragraph; headings and table rows are
/// skipped, and a long paragraph is cut at a sentence end near 320
/// characters. `None` without terms or a hit.
#[must_use]
pub fn matched_passage(article: &str, terms: &[String]) -> Option<String> {
    let terms: Vec<&str> = terms
        .iter()
        .map(String::as_str)
        .filter(|t| t.len() >= 3)
        .collect();
    if terms.is_empty() {
        return None;
    }
    let mut best: Option<(usize, &str)> = None;
    for para in article.lines() {
        let p = para.trim();
        if p.len() < 30 || p.starts_with('#') || p.starts_with('|') {
            continue;
        }
        let lower = p.to_lowercase();
        let score = terms.iter().filter(|t| lower.contains(*t)).count();
        if score > 0 && best.is_none_or(|(s, _)| score > s) {
            best = Some((score, p));
        }
    }
    let (_, para) = best?;
    let para = cut_at_sentence(para, 320);
    // Bold each word that begins with a query term (stems: "ston" marks
    // "stones"). Word by word, so the punctuation stays where it was.
    let mut out = String::with_capacity(para.len() + 16);
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() {
            let lw = word.to_lowercase();
            if terms.iter().any(|t| lw.starts_with(t)) {
                out.push_str("**");
                out.push_str(word);
                out.push_str("**");
            } else {
                out.push_str(word);
            }
            word.clear();
        }
    };
    for c in para.trim_start_matches(['-', '*', ' ']).chars() {
        if c.is_alphanumeric() || c == '\'' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            if c != '*' {
                out.push(c);
            }
        }
    }
    flush(&mut word, &mut out);
    Some(out)
}

/// `text` up to the last sentence end at or before `max` bytes (whole if
/// shorter, or if no sentence ends in time).
fn cut_at_sentence(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = None;
    for (i, c) in text.char_indices() {
        if i > max {
            break;
        }
        if matches!(c, '.' | '!' | '?') {
            end = Some(i + c.len_utf8());
        }
    }
    end.map_or(text, |e| &text[..e])
}

/// Markdown headings, set as bold lines: inside a card a few hundred
/// pixels tall, a 24 px heading reads as a page break, not a signpost.
#[must_use]
pub fn flatten_headings(article: &str) -> String {
    article
        .lines()
        .map(|line| {
            let t = line.trim_start();
            if t.starts_with('#') {
                let text = t.trim_start_matches('#').trim();
                if text.is_empty() {
                    String::new()
                } else {
                    format!("**{text}**")
                }
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Related topics: same organ, the most useful kinds first. Tapping one
/// opens it, and the camera flies to its element.
/// Chips laid out like words: as many to a line as fit, then the next line.
///
/// The toolkit has no wrapping row, and four topic titles side by side are
/// wider than any phone. Each chip comes with its label's length; widths are
/// estimated from that, generously, so a line is never over-filled.
fn flow(chips: Vec<(usize, WidgetNode)>, gap: f32) -> WidgetNode {
    LayoutBuilder::new(move |c| {
        let mut lines: Vec<Vec<WidgetNode>> = vec![Vec::new()];
        let mut used = 0.0f32;
        for (chars, chip) in &chips {
            // Estimated at the largest text the layout is tested for (1.3x):
            // a line planned at 1.0x overflowed a 320 pt phone at large text.
            let width = *chars as f32 * MICRO * 0.78 * 1.35 + 30.0;
            if used + width > c.max_width && lines.last().is_some_and(|l| !l.is_empty()) {
                lines.push(Vec::new());
                used = 0.0;
            }
            used += width + gap;
            if let Some(line) = lines.last_mut() {
                line.push(chip.clone());
            }
        }
        Flex::column()
            .main_axis_size(MainAxisSize::Min)
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .spacing(gap)
            .children(
                lines
                    .into_iter()
                    .map(|line| {
                        Flex::row().main_axis_size(MainAxisSize::Min).spacing(gap).children(line).into()
                    })
                    .collect::<Vec<WidgetNode>>(),
            )
            .into()
    })
    .into()
}

fn related_topics(state: &Rc<AppState>, index: usize) -> Vec<(usize, WidgetNode)> {
    let Some(topic) = state.db.topics.get(index) else {
        return Vec::new();
    };
    let Some(organ) = topic.organ else {
        return Vec::new();
    };
    let mut candidates: Vec<(usize, f32, &str)> = state
        .db
        .topics
        .iter()
        .enumerate()
        .filter(|(i, t)| *i != index && t.organ == Some(organ))
        .map(|(i, t)| {
            let boost = match t.kind {
                'B' => 0.5,
                'S' => 0.4,
                'D' => 0.3,
                'X' | 'T' | 'P' => 0.15,
                _ => 0.0,
            };
            let len = t.title.chars().count() as f32;
            (i, boost + (48.0 - len.min(48.0)) * 0.005, t.title)
        })
        .collect();
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    candidates
        .into_iter()
        .take(4)
        .map(|(i, _score, title)| {
            // 19: a chip of 22 wide letters did not fit a 320 pt phone at large text.
            let label = short(title, 19);
            (
                label.chars().count(),
                chip(
                    state,
                    &label,
                    crate::ACCENT,
                    Rc::new(move |s: &AppState| select_topic(s, i)),
                ),
            )
        })
        .collect()
}

/// The provenance block: whose words, from which page.
fn source_line(topic: &db::Topic) -> WidgetNode {
    Flex::column()
        .spacing(2.0)
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .children(children![
            Text::new("SOURCE".to_owned()).style(style(MICRO, FontWeight::Bold, crate::MUTED, 1.4)),
            Text::new(format!("“{}” · {}", topic.title, safety::SOURCE)).style(style(
                CAPTION,
                FontWeight::Medium,
                crate::INK.with_alpha(220),
                0.1
            )),
            Text::new(short(topic.url.trim_start_matches("https://"), 60)).style(style(
                CAPTION,
                FontWeight::Regular,
                crate::MUTED,
                0.1
            )),
        ])
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the callout must stay off: the title block and the buttons.
    fn clear(place: CalloutPlace, (vw, vh): (f32, f32), over: f32, high: bool) {
        let (left, right) = (place.left, place.left + place.width);
        let (top, bottom) = (place.top, place.top + CALLOUT_HEIGHT);
        assert!(left >= 8.0 && right <= vw - 8.0, "off the screen: {place:?}");
        assert!(top >= over + TITLE_END, "on the title: {place:?}");
        if high {
            let on_controls = left < 10.0 + HIT && bottom > vh - CONTROLS_RUN - 12.0;
            assert!(!on_controls, "on the buttons: {place:?}");
        } else {
            let on_controls = right > vw - HIT - 10.0 && top < over + 12.0 + CONTROLS_RUN;
            assert!(!on_controls, "on the buttons: {place:?}");
        }
    }

    #[test]
    fn the_callout_is_never_on_the_title_or_the_buttons() {
        for (vw, vh, over) in [(384.0, 823.0, 28.0), (360.0, 780.0, 24.0), (412.0, 915.0, 48.0), (320.0, 568.0, 20.0)] {
            for high in [false, true] {
                let mut fy = 0.0;
                while fy <= vh {
                    let mut fx = 0.0;
                    while fx <= vw {
                        clear(callout_place((fx, fy), (vw, vh), over, high), (vw, vh), over, high);
                        fx += 16.0;
                    }
                    fy += 16.0;
                }
            }
        }
    }

    #[test]
    fn the_callout_for_the_head_goes_under_it() {
        // The head, on an S23 Ultra: 150 down a screen whose title ends at 98.
        let place = callout_place((190.0, 150.0), (384.0, 823.0), 28.0, false);
        assert!(place.below, "{place:?}");
        // The chest has room above it and keeps its callout there.
        let place = callout_place((190.0, 330.0), (384.0, 823.0), 28.0, false);
        assert!(!place.below, "{place:?}");
    }

    #[test]
    fn the_passage_is_the_paragraph_that_answers() {
        let article = "## Overview\nThe kidneys filter blood in two bean-shaped organs.\nKidney stones are hard deposits that form in the kidneys.\nSee a doctor.";
        let terms = vec!["kidney".to_owned(), "ston".to_owned()];
        let p = matched_passage(article, &terms).unwrap();
        assert!(p.starts_with("**Kidney** **stones**"), "{p}");
        assert!(p.contains("**kidneys**"));
        assert_eq!(matched_passage(article, &[]), None);
        assert_eq!(matched_passage(article, &["zzz".to_owned()]), None);
    }

    #[test]
    fn headings_become_bold_lines() {
        assert_eq!(
            flatten_headings("## What is it?\nText\n#\n"),
            "**What is it?**\nText\n"
        );
    }

    #[test]
    fn small_helpers() {
        assert_eq!(group(11043), "11,043");
        assert_eq!(group(999), "999");
        assert_eq!(short("abcdef", 4), "abc…");
        assert_eq!(host("https://my.example.org/a/b"), "my.example.org");
    }
}

#[cfg(test)]
mod so01_tests {
    use super::*;
    use vieww::foundation::QualityProfile;

    #[test]
    fn the_settled_scale_follows_the_tier_and_a_desktop_is_sharp() {
        assert_eq!(settled_scale(QualityProfile::HIGH, 0.0), 1.0);
        assert!(settled_scale(QualityProfile::LOW, 0.0) <= 0.5 + f32::EPSILON);
        assert!(settled_scale(QualityProfile::HIGH, 1.0) < 1.0);
    }

    /// The Redmi Note 7's stall: the sharp picture of a body at rest took
    /// three frames, on the thread the screen is drawn on.
    #[test]
    fn a_slow_settled_picture_is_drawn_in_the_background() {
        let runtime = vieww::element::Runtime::new();
        let state = crate::build_state(&runtime);
        // Let the opening play out: the body at rest, nothing in flight.
        use vieww::animation::Ticker;
        for frame in 0..20_000_u64 {
            let mut rig = state.rig.borrow_mut();
            rig.tick(std::time::Duration::from_millis(frame * 16));
            if !rig.is_animating() {
                break;
            }
        }
        assert!(!state.rig.borrow().is_animating(), "the rig never came to rest");
        let pose = state.pose.get();
        let profile = QualityProfile::HIGH;
        // The first picture has nothing to stand in for it: drawn here.
        let first = body_frame(&state, &pose, profile, 120.0, 200.0);
        assert!(!state.settle.pending.get());
        // This phone needs longer than a frame for one…
        state.settle.cost_ms.set(60.0);
        // …and the camera has come to rest somewhere else.
        let mut turned = pose;
        turned.camera = vieww_3d::Camera::perspective(
            vieww_3d::Vec3::new(0.6, 1.35, 3.9),
            vieww_3d::Vec3::new(0.0, 1.02, 0.0),
            0.62,
        );
        let started = std::time::Instant::now();
        let shown = body_frame(&state, &turned, profile, 120.0, 200.0);
        assert!(state.settle.pending.get(), "the sharp picture was not sent off");
        assert_eq!(shown.pixels(), first.pixels(), "what was up did not stay up");
        // Asking again while it is on its way starts nothing new.
        let _ = body_frame(&state, &turned, profile, 120.0, 200.0);
        // It lands, and the next frame has it.
        let landed = state.settle.landed.peek();
        while state.settle.pending.get() {
            assert!(started.elapsed().as_secs() < 60, "the picture never landed");
            state.settle.collect();
            std::thread::yield_now();
        }
        assert_eq!(state.settle.landed.peek(), landed + 1);
        let sharp = body_frame(&state, &turned, profile, 120.0, 200.0);
        assert_ne!(sharp.pixels(), first.pixels(), "the new pose was never drawn");
        // The picture is the one this thread would have drawn.
        state.settle.cost_ms.set(0.0);
        *state.frame_cache.borrow_mut() = None;
        let here = body_frame(&state, &turned, profile, 120.0, 200.0);
        assert_eq!(sharp.pixels(), here.pixels());
    }

    #[test]
    fn rest_is_a_pose_that_has_held_not_one_unchanged_frame() {
        // A spring's tail: the pose holds for a frame or two between moves.
        // None of those is rest, so none of them draws the settled picture.
        let mut held = 0u8;
        let mut settled = 0;
        for changed in [true, false, true, false, false, true, false, true] {
            held = if changed { 0 } else { held + 1 };
            settled += usize::from(is_at_rest(held));
        }
        assert_eq!(settled, 0);
        // The sheet sliding over a camera that is not moving at all: at rest
        // from the sixth frame, and from then on.
        assert!(!is_at_rest(REST_FRAMES - 1));
        assert!(is_at_rest(REST_FRAMES));
        assert!(is_at_rest(u8::MAX));
    }

    #[test]
    fn a_sway_is_drawn_only_where_it_can_be_drawn_as_a_body() {
        // The governor's floor is far below what a sway is worth…
        assert!(!sway_is_worth_drawing(MIN_SCALE));
        assert!(!sway_is_worth_drawing(0.39));
        // …and a phone that holds the motion scale keeps its sway.
        assert!(sway_is_worth_drawing(SWAY_MIN_SCALE));
        assert!(sway_is_worth_drawing(crate::anatomy::RENDER_SCALE));
    }

    #[test]
    fn a_late_app_does_not_talk_itself_into_a_slow_display() {
        // A 120 Hz phone on which every other frame is missed: the gaps the
        // app can see are 16.7 ms, and the period learned from them follows.
        let mut learned = 1000.0 / 60.0;
        for _ in 0..60 {
            learned = observe_period(learned, 16.7);
        }
        assert!((learned - 16.7).abs() < 0.1, "{learned}");
        // The platform's word is what is budgeted against.
        let budget = budget_ms(governed_period(Some(1000.0 / 120.0), learned));
        assert!((budget - 4.17).abs() < 0.01, "{budget}");
        // With no word from the platform, the learned period still serves.
        assert_eq!(governed_period(None, learned), learned);
        assert_eq!(governed_period(Some(f32::NAN), learned), learned);
    }

    #[test]
    fn the_budget_is_half_the_displays_own_frame() {
        assert!((budget_ms(1000.0 / 60.0) - 8.33).abs() < 0.01);
        assert!((budget_ms(1000.0 / 120.0) - 4.17).abs() < 0.01);
        // The period is learned from gaps and ignores a pause.
        let p = observe_period(16.7, 8.3);
        assert!(p < 16.7 && p > 8.3);
        assert_eq!(observe_period(16.7, 900.0), 16.7);
    }

    #[test]
    fn a_camera_drag_rebuilds_the_viewport_and_not_the_screen() {
        let mut driver = vieww::FrameDriver::new(Size::new(390.0, 844.0));
        let state = crate::mount(&mut driver);
        let mut now = std::time::Duration::ZERO;
        for _ in 0..6 {
            now += std::time::Duration::from_millis(16);
            driver.draw_frame_at(now);
        }
        let screen = BODY_SCREEN_BUILDS.with(Cell::get);
        let view = BODY_VIEW_BUILDS.with(Cell::get);
        assert!(screen >= 1 && view >= 1);
        for i in 1..=5 {
            let mut pose = state.pose.peek();
            pose.camera = vieww_3d::Camera::perspective(
                vieww_3d::Vec3::new(0.2 * i as f32, 1.35, 3.9),
                vieww_3d::Vec3::new(0.0, 1.02, 0.0),
                0.62,
            );
            state.pose.set(pose);
            now += std::time::Duration::from_millis(16);
            driver.draw_frame_at(now);
        }
        assert_eq!(BODY_SCREEN_BUILDS.with(Cell::get), screen, "the screen rebuilt");
        assert!(BODY_VIEW_BUILDS.with(Cell::get) > view, "the viewport did not");
    }

    #[test]
    fn the_frame_is_cut_to_the_figure_and_the_cut_shows_the_same_picture() {
        let db = crate::db::parse();
        let frame = crate::anatomy::still(&db, 180, 400, None);
        let figure = figure_of(&frame);
        // A standing body in a phone-shaped frame: well under the whole of it.
        let share = (figure.right - figure.left) * (figure.bottom - figure.top);
        assert!(share < 0.6, "the figure's box is {share} of the frame");
        assert!(figure.image.width() < frame.width());

        // Every texel is where it was, and what was cut away was ground.
        let (w, h) = (frame.width() as usize, frame.height() as usize);
        let (x0, y0) = ((figure.left * w as f32).round() as usize, (figure.top * h as f32).round() as usize);
        let (cw, ch) = (figure.image.width() as usize, figure.image.height() as usize);
        let ground = [figure.ground.r, figure.ground.g, figure.ground.b, figure.ground.a];
        for y in 0..h {
            for x in 0..w {
                let was = &frame.pixels()[(y * w + x) * 4..(y * w + x) * 4 + 4];
                if (x0..x0 + cw).contains(&x) && (y0..y0 + ch).contains(&y) {
                    let at = ((y - y0) * cw + (x - x0)) * 4;
                    assert_eq!(was, &figure.image.pixels()[at..at + 4], "at ({x}, {y})");
                } else {
                    assert_eq!(was, ground, "({x}, {y}) was cut away and was not ground");
                }
            }
        }

        // A frame with no flat ground is left alone.
        let noisy: Vec<u8> = (0..64 * 64 * 4).map(|i| (i * 37 % 251) as u8).collect();
        let noisy = vieww::foundation::Image::from_rgba8(noisy, 64, 64);
        let kept = figure_of(&noisy);
        assert_eq!(kept.image, noisy);
        assert_eq!((kept.left, kept.top, kept.right, kept.bottom), (0.0, 0.0, 1.0, 1.0));
    }
}
