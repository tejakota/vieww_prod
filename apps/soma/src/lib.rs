//! Soma — a health explorer.
//!
//! One library, four entry points: [`run`] for desktop, `android_main` for
//! an Android activity, `vieww_ios_main` for `ios/App/main.m`, and
//! [`start`] for the browser (`web/index.html`). Everything they share is
//! in [`app`] and [`mount`], so the window cannot end up configured
//! differently depending on where it was started from — and neither can
//! the canvas.
//!
//! # What the app is
//!
//! A dark imaging suite with a 3D muscle body standing in it, blurred at
//! rest. A search box floats at the bottom. Typing runs the local search
//! engine (a regex engine, a grep and a ranker, in `search.rs`) over
//! the MedlinePlus health topics embedded in the binary (`db.rs`),
//! and as the leading hit changes the camera glides to that organ and the
//! blur clears. Choosing a result opens the bottom third of the screen —
//! the topic's overview, related conditions, and where it came from —
//! while the body holds the top two thirds, x-rayed down to the organ.
//! Tapping the body searches back: the tap ray-picks a muscle group or an
//! organ and brings up its page.
//!
//! Everything is offline. The APK carries no network permission at all.

use std::cell::RefCell;
use std::rc::Rc;

use vieww::foundation::{Color, Gradient, Size, TextEditingValue};
use vieww::prelude::*;
use vieww::ScrollController;
use vieww_3d::{RenderStats, Scene};
#[cfg(not(target_arch = "wasm32"))]
use vieww_platform_winit::App;

pub mod anatomy;
pub mod db;
pub mod figure;
pub mod safety;
pub mod screens;
pub mod search;
pub mod splash;

/// Soma opened inside a bundle (`vieww_platform_winit::hosted`).
#[cfg(not(target_arch = "wasm32"))]
pub mod hosted {
    use std::rc::Rc;

    use vieww_platform_winit::hosted::{Host, Hosted};

    use super::{clear, mount, search_for, system_back, theme, AppState};

    struct Open(Rc<AppState>);

    impl Hosted for Open {
        fn frame(&mut self, driver: &mut vieww::FrameDriver) {
            super::on_display(&self.0, driver.display_period());
        }

        fn back(&mut self) -> bool {
            system_back(&self.0)
        }

        fn sheet(&mut self, open: bool) {
            if open {
                search_for(&self.0, "migraine");
            } else {
                clear(&self.0);
            }
        }

        fn visit(&mut self, step: usize) -> Option<&'static str> {
            Some(match step {
                0 => {
                    search_for(&self.0, "migraine");
                    "results"
                }
                1 => {
                    super::select_topic(&self.0, super::lead_topic(&self.0.db, "brain").unwrap_or(0));
                    "topic"
                }
                2 | 3 => {
                    system_back(&self.0);
                    "back"
                }
                _ => return None,
            })
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            self.0.tilt.stop();
        }
    }

    /// Open the app on `driver`.
    pub fn open(driver: &mut vieww::FrameDriver, _host: Host) -> Box<dyn Hosted> {
        driver.set_theme(theme());
        Box::new(Open(mount(driver)))
    }
}

#[cfg(test)]
mod any_phone_test;
#[cfg(test)]
mod keyboard_test;

use anatomy::{Parts, Placement, Pose, Rig};
use db::Db;
use search::Hit;

/// The window's size at startup. Phone-shaped, because the screen in
/// `screens/home.rs` is laid out for one — change both together.
///
/// Ignored on a phone, where the window is whatever the device is.
pub const SURFACE: Size = Size {
    width: 402.0,
    height: 874.0,
};

// ---------------------------------------------------------------------------
// Palette — one deep ink field, one clinical teal, one warm coral.
// ---------------------------------------------------------------------------

/// The page's deepest ground.
pub const GROUND: Color = Color::rgb(8, 11, 18);
/// A raised card.
pub const CARD: Color = Color::rgb(19, 26, 40);
/// A card that floats above the body, slightly translucent in feel.
pub const CARD_GLASS: Color = Color::rgba(16, 22, 35, 242);
/// Primary ink.
pub const INK: Color = Color::rgb(237, 241, 247);
/// Secondary text.
pub const MUTED: Color = Color::rgb(147, 160, 180);
/// Hairlines.
pub const EDGE: Color = Color::rgba(255, 255, 255, 20);
/// The clinical teal the app points with.
pub const ACCENT: Color = Color::rgb(89, 235, 209);
/// The warm coral for conditions and symptoms.
pub const CORAL: Color = Color::rgb(240, 130, 116);

/// The ground wash behind everything, dithered so an eight-bit screen
/// cannot band it.
pub fn ground_gradient() -> Gradient {
    Gradient::vertical().with_dither().with_stops(&[
        (0.0, Color::rgb(16, 23, 37)),
        (0.52, Color::rgb(9, 13, 21)),
        (1.0, GROUND),
    ])
}

/// The app's theme.
#[must_use]
pub fn theme() -> ThemeData {
    let dark = ThemeData::dark();
    ThemeData {
        colors: ColorScheme {
            primary: ACCENT,
            on_primary: Color::rgb(6, 20, 18),
            surface: GROUND,
            on_surface: INK,
            surface_variant: CARD,
            on_surface_variant: MUTED,
            outline: EDGE,
            ..dark.colors
        },
        text: Typography::scale(INK),
        ..dark
    }
}

/// The typeface: Geist, embedded, so every screen on every platform has
/// the same voice.
#[must_use]
pub fn fonts() -> vieww::text::FontStore {
    const REGULAR: &[u8] = include_bytes!("../assets/fonts/vw-Geist-Regular.ttf");
    const MEDIUM: &[u8] = include_bytes!("../assets/fonts/vw-Geist-Medium.ttf");
    const BOLD: &[u8] = include_bytes!("../assets/fonts/vw-Geist-Bold.ttf");
    vieww::text::FontStore::with_application_faces(
        [REGULAR.to_vec(), MEDIUM.to_vec(), BOLD.to_vec()],
        Some("Geist"),
        Some("Geist"),
    )
}

// ---------------------------------------------------------------------------
// The state
// ---------------------------------------------------------------------------

/// Everything the screen needs, held together so the widget tree can reach
/// all of it through one `Rc`.
pub struct AppState {
    /// The corpus.
    pub db: Rc<Db>,
    /// The live camera pose, written by the rig every animated frame.
    pub pose: Signal<Pose>,
    /// Which organ region is targeted, if any (index into `db.organs`).
    pub selected: Signal<Option<usize>>,
    /// Which topic is open in the panel, if any (index into `db.topics`).
    pub topic: Signal<Option<usize>>,
    /// The search field.
    pub query: Signal<TextEditingValue>,
    /// The ranked results for the current query (empty when idle).
    pub results: Signal<Rc<Vec<Hit>>>,
    /// Whether the regex fell back to literal matching.
    pub regex_fallback: Signal<bool>,
    /// The results list's scroll.
    pub panel_scroll: ScrollController,
    /// The open answer's scroll — separate, so moving between the list and
    /// an answer never carries one's position into the other.
    pub answer_scroll: ScrollController,
    /// Topics opened before the current one, for Back.
    pub history: Signal<Vec<usize>>,
    /// The query terms the open answer was reached with, for the matched
    /// passage and the callout's citation.
    pub answer_terms: Signal<Vec<String>>,
    /// 3D scene handles.
    pub scene: Rc<RefCell<Scene>>,
    pub parts: Parts,
    pub placements: Vec<Placement>,
    /// The camera rig; also a ticker.
    pub rig: Rc<RefCell<Rig>>,
    /// How the phone is leaning, and what carries it to the rig (UX-03).
    pub tilt: vieww_ui_kit::sense::Tilt,
    lean: Rc<RefCell<LeanToRig>>,
    /// The last frame's 3D statistics, for the caption.
    pub stats: Rc<RefCell<RenderStats>>,
    /// The last 3D frame and what it was rendered for: a rebuild with the
    /// same pose, selection and size (typing, a scroll, a list update)
    /// reuses it instead of rasterising the body again.
    #[allow(clippy::type_complexity)]
    pub frame_cache: RefCell<Option<(anatomy::Pose, Option<usize>, u32, u32, bool, vieww::foundation::Image)>>,
    /// The frame last cut down to the figure, and what it was cut to: see
    /// `screens::home::figure_of`.
    pub figure_cache: RefCell<Option<(vieww::foundation::Image, screens::home::Figure)>>,
    /// How many sway frames in a row were drawn too coarse to be worth it:
    /// see `screens::home::SWAY_MIN_SCALE`.
    pub coarse_sway_frames: std::cell::Cell<u8>,
    /// For how many frames in a row the pose has been the one last drawn:
    /// see `screens::home::is_at_rest`.
    pub still_frames: std::cell::Cell<u8>,
    /// The sharp picture of a body at rest, when it is drawn in the
    /// background ([`Settle`]).
    pub settle: Rc<Settle>,
    /// The 3D quality governor's render scale, adapted to this device.
    pub quality: std::cell::Cell<f32>,
    /// The card's two springs `(panel, pill)`, apart from the camera: a memo,
    /// so it only notifies when one of them moves (SO-01).
    pub dock: vieww::element::Memo<(f32, f32)>,
    /// The running display frame period in ms, learned from moving renders
    /// — the fallback, for a display the platform cannot name a rate for.
    pub frame_period_ms: std::cell::Cell<f32>,
    /// The display's own frame period in ms, as the platform reports it.
    /// The governor budgets against this when it is known: a period learned
    /// from this app's own frames is only as short as the app is fast.
    pub display_period_ms: std::cell::Cell<Option<f32>>,
    /// When the previous moving render began.
    pub last_moving_render: std::cell::Cell<Option<std::time::Instant>>,
    /// The viewport's logical size, for projecting organ callouts.
    pub viewport: Signal<(f32, f32)>,
}

/// Build the whole app state against a runtime: the database, the scene,
/// the rig, the signals.
#[must_use]
pub fn build_state(runtime: &vieww::element::Runtime) -> Rc<AppState> {
    let database = db::shared();
    let pose = runtime.signal(Pose {
        camera: vieww_3d::Camera::perspective(
            vieww_3d::Vec3::new(0.0, 1.35, 3.9),
            vieww_3d::Vec3::new(0.0, 1.02, 0.0),
            0.62,
        ),
        blur: 1.0,
        xray: 0.0,
        panel: 0.0,
        pill: 0.0,
    });
    let selected = runtime.signal(None::<usize>);
    let (scene, parts, placements, rig) = Rig::new(&database, pose.clone(), selected.clone());
    let dock = runtime.memo({
        let pose = pose.clone();
        move || {
            let p = pose.get();
            (p.panel, p.pill)
        }
    });
    let tilt = vieww_ui_kit::sense::Tilt::new(runtime);
    let settle = Rc::new(Settle {
        pending: std::cell::Cell::new(false),
        waiting: RefCell::new(None),
        ready: RefCell::new(None),
        landed: runtime.signal(0_u32),
        cost_ms: std::cell::Cell::new(0.0),
    });
    let lean = Rc::new(RefCell::new(LeanToRig {
        tilt: tilt.clone(),
        rig: Rc::clone(&rig),
        settle: Rc::clone(&settle),
    }));
    Rc::new(AppState {
        tilt,
        lean,
        db: database,
        dock,
        frame_period_ms: std::cell::Cell::new(1000.0 / 60.0),
        display_period_ms: std::cell::Cell::new(None),
        last_moving_render: std::cell::Cell::new(None),
        pose,
        selected,
        topic: runtime.signal(None),
        query: runtime.signal(TextEditingValue::new(String::new())),
        results: runtime.signal(Rc::new(Vec::new())),
        regex_fallback: runtime.signal(false),
        panel_scroll: ScrollController::new(runtime, ScrollPhysics::android()),
        answer_scroll: ScrollController::new(runtime, ScrollPhysics::android()),
        history: runtime.signal(Vec::new()),
        answer_terms: runtime.signal(Vec::new()),
        scene,
        parts,
        placements,
        rig,
        stats: Rc::new(RefCell::new(RenderStats::default())),
        viewport: runtime.signal((SURFACE.width, SURFACE.height)),
        frame_cache: RefCell::new(None),
        figure_cache: RefCell::new(None),
        coarse_sway_frames: std::cell::Cell::new(0),
        still_frames: std::cell::Cell::new(0),
        settle,
        quality: std::cell::Cell::new(anatomy::RENDER_SCALE),
    })
}

/// Where the floating search should sit for a target at `height` (world
/// y): the head and neck answer low, everything from the chest down
/// answers high. Two ends, not a blend: a card parked mid-screen covers
/// whatever the camera centres, so the spring only ever glides between the
/// ends. This is the "answer and box never fight for pixels" rule.
fn pill_for_height(height: f32) -> f32 {
    if height < 1.30 {
        1.0
    } else {
        0.0
    }
}

/// Where the framed organ should sit on screen for a card at `pill`: the
/// opposite end. A card riding high (pill 1) frames the organ low (-1).
fn bias_for_pill(pill: f32) -> f32 {
    1.0 - 2.0 * pill
}

/// Run a query and publish the results, retargeting the camera at the
/// leading hit so the body follows the search live, and floating the
/// search to the side of the body the answer is not on.
pub fn run_search(state: &AppState) {
    let text = state.query.get().text.clone();
    let (hits, fell_back) = search::search(&state.db, &text, 24);
    state.regex_fallback.set(fell_back);
    state.results.set(Rc::new(hits));
    state.panel_scroll.jump_to(0.0);
    if text.trim().is_empty() {
        // Back to the resting body — unless a topic is open, in which case
        // the open topic keeps the camera.
        if state.topic.get().is_none() {
            state.selected.set(None);
            state.rig.borrow_mut().rest();
            state.rig.borrow_mut().set_panel(false);
            state.rig.borrow_mut().set_pill(0.0);
        }
        return;
    }
    // Typing is a new question: whatever topic was open gives way to the
    // results, and the panel rises to hold them.
    state.topic.set(None);
    state.history.set(Vec::new());
    state.rig.borrow_mut().set_panel(true);
    let results = state.results.get();
    if let Some(top) = results.first() {
        if let Some(topic) = state.db.topics.get(top.topic) {
            // How far the camera commits depends on how well the query is
            // matched: a strong title hit pulls a close, crisp preview; a
            // weak description-only graze keeps its distance.
            let strength = (top.score / 3.4).clamp(0.35, 1.0);
            if let Some(organ) = topic.organ {
                // The leading hit's organ is already the target: it takes
                // the accent while the person is still typing, so the body
                // answers the query live.
                // Only a new organ starts a flight: each letter of "kidney
                // stone" leads to the same kidneys, and restarting the
                // flight per keystroke kept the 3D drawing every frame.
                if state.selected.get() != Some(organ) {
                    let p = &state.placements[organ];
                    let pill = pill_for_height(p.anchor.y);
                    state.selected.set(Some(organ));
                    state.rig.borrow_mut().preview(
                        p.anchor,
                        p.zoom,
                        p.extent,
                        strength,
                        bias_for_pill(pill),
                    );
                    state.rig.borrow_mut().set_pill(pill);
                }
            } else {
                // No organ to fly to; hold the whole body but clear up.
                state.selected.set(None);
                state.rig.borrow_mut().preview(
                    vieww_3d::Vec3::new(0.0, 1.02, 0.0),
                    1.45,
                    0.75,
                    strength * 0.45,
                    0.0,
                );
                state.rig.borrow_mut().set_pill(0.35);
            }
        }
    }
}

/// Fly the camera to an organ's 3D element (or the whole body) and float
/// the card to the other end of the screen.
fn fly_to(state: &AppState, organ: Option<usize>) {
    match organ.and_then(|i| state.placements.get(i).map(|p| (i, p))) {
        Some((i, p)) => {
            let pill = pill_for_height(p.anchor.y);
            state.selected.set(Some(i));
            state
                .rig
                .borrow_mut()
                .focus(p.anchor, p.zoom, p.extent, bias_for_pill(pill));
            state.rig.borrow_mut().set_pill(pill);
        }
        None => {
            state.selected.set(None);
            state
                .rig
                .borrow_mut()
                .focus(vieww_3d::Vec3::new(0.0, 1.02, 0.0), 1.45, 0.75, 0.0);
            state.rig.borrow_mut().set_pill(0.35);
        }
    }
    state.rig.borrow_mut().set_panel(true);
}

/// Open a topic: fly to its organ's 3D element, x-ray the shell, raise the
/// panel, and float the search clear of the organ the answer lives at.
pub fn select_topic(state: &AppState, index: usize) {
    let Some(topic) = state.db.topics.get(index) else {
        return;
    };
    match state.topic.get() {
        // Back returns through the topics opened from this one.
        Some(current) if current != index => {
            let mut h = state.history.get();
            h.push(current);
            state.history.set(h);
        }
        Some(_) => {}
        // Reached from the results list: remember the words that found it.
        None => {
            let text = state.query.get().text.clone();
            if !text.trim().is_empty() {
                state.answer_terms.set(search::tokenize(&text));
            }
        }
    }
    state.topic.set(Some(index));
    state.answer_scroll.jump_to(0.0);
    fly_to(state, topic.organ);
}

/// Back one step: the previous topic, or the results it was opened from.
pub fn go_back(state: &AppState) {
    let mut h = state.history.get();
    match h.pop() {
        Some(prev) => {
            state.history.set(h);
            state.topic.set(Some(prev));
            state.answer_scroll.jump_to(0.0);
            fly_to(state, state.db.topics.get(prev).and_then(|t| t.organ));
        }
        None => {
            state.topic.set(None);
            if state.query.get().text.trim().is_empty() {
                clear(state);
            } else {
                run_search(state);
            }
        }
    }
}

/// Carries the phone's lean to the camera rig, once a frame.
struct LeanToRig {
    tilt: vieww_ui_kit::sense::Tilt,
    rig: Rc<RefCell<Rig>>,
    settle: Rc<Settle>,
}

impl vieww::Ticker for LeanToRig {
    fn tick(&mut self, _now: std::time::Duration) -> bool {
        self.rig.borrow_mut().set_lean(self.tilt.peek());
        self.settle.collect();
        false
    }

    /// The tilt has its own ticker to ask for frames; this follows it — and
    /// keeps the frames coming while a picture is being drawn in the
    /// background, so the one it lands on is not the next touch's.
    fn is_animating(&self) -> bool {
        self.settle.pending.get()
    }
}

/// What a settled picture is a picture of: the pose, the selection, and the
/// size it is drawn at.
pub type SettleKey = (Pose, Option<usize>, u32, u32);

/// The sharp picture of a body at rest, drawn off the screen's thread.
///
/// When the camera stops, the body is drawn once more at full size. That one
/// frame is several times a moving one — 45 to 60 ms on a Redmi Note 7, three
/// frames of a 60 Hz screen — and it used to be drawn where the screen is: a
/// stall at the end of every turn, of every scroll that moved the camera, and
/// one frame in six of the scroll test (USB run, 2026-12-31). Here it is
/// drawn on a thread of its own while the last moving frame stays up, and
/// swapped in when it is done.
pub struct Settle {
    /// A picture is on its way.
    pub pending: std::cell::Cell<bool>,
    waiting: RefCell<Option<(SettleKey, std::sync::mpsc::Receiver<(vieww::foundation::Image, vieww_3d::RenderStats)>)>>,
    ready: RefCell<Option<(SettleKey, vieww::foundation::Image, vieww_3d::RenderStats)>>,
    /// Counts the pictures that have landed; the viewport reads it, so a
    /// landing rebuilds it.
    pub landed: Signal<u32>,
    /// What the last settled picture drawn on the screen's thread took.
    pub cost_ms: std::cell::Cell<f32>,
}

impl std::fmt::Debug for Settle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Settle")
            .field("pending", &self.pending.get())
            .finish_non_exhaustive()
    }
}

impl Settle {
    /// Whether a picture of `key` is already on its way.
    #[must_use]
    pub fn awaits(&self, key: &SettleKey) -> bool {
        self.waiting.borrow().as_ref().is_some_and(|(k, _)| k == key)
    }

    /// Draw `scene` — already posed — as `key` in the background. A picture
    /// still on its way for something else is left to finish and is dropped.
    pub fn start(&self, key: SettleKey, mut scene: vieww_3d::Scene) {
        let (send, receive) = std::sync::mpsc::channel();
        let (pose, _, width, height) = key;
        let drawn = std::thread::Builder::new()
            .name("soma-settle".to_owned())
            .spawn(move || {
                // One thread: the raster pool is the screen's.
                let picture = vieww_3d::with_threads(1, || {
                    anatomy::draw_posed(&mut scene, &pose, width, height)
                });
                let _ = send.send(picture);
            });
        if drawn.is_ok() {
            *self.waiting.borrow_mut() = Some((key, receive));
            self.pending.set(true);
        }
    }

    /// Take in a picture that has finished. Once a frame.
    pub fn collect(&self) {
        let mut waiting = self.waiting.borrow_mut();
        let Some((key, receive)) = waiting.as_ref() else {
            return;
        };
        match receive.try_recv() {
            Ok((image, stats)) => {
                *self.ready.borrow_mut() = Some((*key, image, stats));
                *waiting = None;
                self.pending.set(false);
                self.landed.set(self.landed.peek().wrapping_add(1));
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                *waiting = None;
                self.pending.set(false);
            }
        }
    }

    /// The finished picture of `key`, if that is what has landed.
    pub fn take(&self, key: &SettleKey) -> Option<(vieww::foundation::Image, vieww_3d::RenderStats)> {
        let mut ready = self.ready.borrow_mut();
        if ready.as_ref().is_some_and(|(k, ..)| k == key) {
            ready.take().map(|(_, image, stats)| (image, stats))
        } else {
            None
        }
    }
}

/// Record how often the display shows a frame, as the platform reports it.
/// Unknown (`None`) keeps whatever was known before.
pub fn on_display(state: &AppState, period: Option<std::time::Duration>) {
    if let Some(period) = period {
        state
            .display_period_ms
            .set(Some(period.as_secs_f32() * 1000.0));
    }
}

/// The system Back button: the open answer, then the search. `false` on the
/// resting body, where Back leaves the app.
pub fn system_back(state: &AppState) -> bool {
    if state.topic.get().is_some() {
        go_back(state);
        true
    } else if !state.query.get().text.trim().is_empty() || !state.results.get().is_empty() {
        clear(state);
        true
    } else {
        false
    }
}

/// Start a search from a suggestion chip, as if it had been typed.
pub fn search_for(state: &AppState, text: &str) {
    state.query.set(TextEditingValue::new(text.to_owned()));
    run_search(state);
}

/// Everything back to the resting body.
pub fn clear(state: &AppState) {
    state.topic.set(None);
    state.selected.set(None);
    state.history.set(Vec::new());
    state.answer_terms.set(Vec::new());
    state.query.set(TextEditingValue::new(String::new()));
    state.results.set(Rc::new(Vec::new()));
    state.regex_fallback.set(false);
    state.rig.borrow_mut().set_panel(false);
    state.rig.borrow_mut().set_pill(0.0);
    state.rig.borrow_mut().rest();
}

/// A tap on the body: ray-pick through the live camera, then bring up the
/// organ or region that was hit.
pub fn pick_body(state: &AppState, x: f32, y: f32) {
    use vieww_3d::raycast::{raycast, Ray};

    let pose = state.pose.get();
    let (vw, vh) = state.viewport.get();
    // The 3D buffer runs at RENDER_SCALE of the logical size; the tap is in
    // logical coordinates, so scale it into buffer pixels.
    let bw = (vw * anatomy::RENDER_SCALE)
        .min(anatomy::MAX_INTERNAL_WIDTH as f32)
        .max(2.0);
    let bh = bw * vh / vw.max(1.0);
    let sx = x * bw / vw.max(1.0);
    let sy = y * bh / vh.max(1.0);
    let ray = Ray::from_screen(&pose.camera, bw, bh, sx, sy);
    let hit = raycast(&mut state.scene.borrow_mut(), &ray)
        .into_iter()
        .next();
    state.rig.borrow_mut().poke();
    let Some(hit) = hit else {
        return;
    };
    let name = state.scene.borrow().node(hit.node).name.clone();
    // The body is one picture-grown shell: which pixel was tapped names the
    // region, in the picture's own coordinates. Organ meshes inside the
    // shell keep their own names.
    let key = if name == "body" {
        anatomy::region_at(hit.point).to_owned()
    } else {
        match name.as_str() {
            "head" => "brain".to_owned(),
            "neck" => "thyroid".to_owned(),
            "chest" => "lungs".to_owned(),
            "abdomen" | "pelvis" => "intestines".to_owned(),
            other => other.to_owned(),
        }
    };
    let Some(organ) = state.db.organs.iter().position(|o| o.key == key) else {
        return;
    };
    let page = lead_topic(&state.db, &key);
    // A tap is a new question, asked with the body instead of words.
    state.answer_terms.set(Vec::new());
    state.topic.set(None);
    match page {
        Some(index) => select_topic(state, index),
        None => {
            // No article: still fly there and show what the region is.
            state.topic.set(None);
            fly_to(state, Some(organ));
        }
    }
}

/// The page a tap on a region opens: the library's overview for it.
const LEADS: &[(&str, &str)] = &[
    ("brain", "Brain Diseases"),
    ("spine", "Spine Injuries and Disorders"),
    ("heart", "Heart Diseases"),
    ("lungs", "Lung Diseases"),
    ("liver", "Liver Diseases"),
    ("kidneys", "Kidney Diseases"),
    ("stomach", "Stomach Disorders"),
    ("intestines", "Digestive Diseases"),
    ("pancreas", "Pancreatic Diseases"),
    ("liver_gall", "Gallbladder Diseases"),
    ("spleen", "Spleen Diseases"),
    ("thyroid", "Thyroid Diseases"),
    ("breasts", "Breast Diseases"),
    ("bladder", "Bladder Diseases"),
    ("skin", "Skin Conditions"),
    ("bones", "Bone Diseases"),
    ("muscles", "Muscle Disorders"),
    ("eyes", "Eye Diseases"),
    ("ears", "Ear Disorders"),
    ("mouth", "Mouth Disorders"),
    ("blood", "Blood Disorders"),
    ("nerves", "Neurologic Diseases"),
    ("head", "Head Injuries"),
];

/// The overview page for a region, when the library has one.
#[must_use]
pub fn lead_topic(db: &db::Db, key: &str) -> Option<usize> {
    let title = LEADS.iter().find(|lead| lead.0 == key)?.1;
    db.topics.iter().position(|t| t.title == title)
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

/// The application, configured but not started.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn app() -> App {
    App::new().title("Soma").size(SURFACE).theme(theme())
}

/// The root widget: the theme wrapped around the home screen.
#[must_use]
pub fn root(state: &Rc<AppState>) -> WidgetNode {
    Theme::new(theme()).child(screens::home::root(state)).into()
}

/// Mount the app: build the state, attach the tickers, set the root.
pub fn mount(driver: &mut vieww::FrameDriver) -> Rc<AppState> {
    let runtime = driver.elements().runtime().clone();
    let state = build_state(&runtime);
    state.rig.borrow_mut().set_sways(driver.quality().ambient_motion);
    driver.tickers().add(&state.rig);
    state.panel_scroll.attach(driver.tickers());
    state.answer_scroll.attach(driver.tickers());
    // The tilt, then what carries it to the rig: in that order, so a frame's
    // lean reaches the camera in the same frame.
    state.tilt.attach(driver.tickers());
    driver.tickers().add(&state.lean);
    // The accelerometer only where idle motion is in the device's budget.
    #[cfg(not(target_arch = "wasm32"))]
    if driver.quality().ambient_motion {
        state
            .tilt
            .listen(&*vieww_platform_winit::sensors::device());
    }
    driver.set_root(root(&state));
    state
}

/// Mount the app as a person launches it: under its splash.
pub fn launch(driver: &mut vieww::FrameDriver) -> Rc<AppState> {
    let splash = splash::splash();
    #[cfg(not(target_arch = "wasm32"))]
    let splash = splash.after(vieww_platform_winit::launch_screen_cover());
    let splash = splash.around(driver.elements().runtime());
    driver.set_around(Some(splash));
    mount(driver)
}

/// Start on a desktop, where the process owns its own event loop.
#[cfg(not(target_arch = "wasm32"))]
pub fn run() {
    #[cfg(target_os = "ios")]
    vieww_ui_kit::sense::set_haptics(Rc::new(
        vieww_platform_winit::mobile_services::IosServices,
    ));
    let slot: Rc<RefCell<Option<Rc<AppState>>>> = Rc::new(RefCell::new(None));
    let for_back = Rc::clone(&slot);
    let for_frame = Rc::clone(&slot);
    let app = app()
        .on_back(move |_| for_back.borrow().as_deref().is_some_and(system_back))
        // The display's own rate, for the 3D governor's budget.
        .before_frame(move |driver| {
            if let Some(state) = for_frame.borrow().as_deref() {
                on_display(state, driver.display_period());
            }
        });
    match app.run(move |driver| {
        *slot.borrow_mut() = Some(launch(driver));
    }) {
        Ok(report) => println!("{report}"),
        Err(error) => eprintln!("soma failed to start: {error}"),
    }
}

/// The browser's entry point, on the `<canvas id="vieww-canvas">` that
/// `web/index.html` carries.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() -> Result<(), wasm_bindgen::JsValue> {
    use vieww_platform_web::{WebApp, WebSurface};

    let surface = WebSurface::by_id("vieww-canvas")
        .map_err(|error| wasm_bindgen::JsValue::from_str(&error.to_string()))?;
    WebApp::new(surface)
        .background(theme().colors.surface)
        .mount_with(|driver| {
            launch(driver);
        })
        .map(std::mem::forget)
        .map_err(|error| wasm_bindgen::JsValue::from_str(&error.to_string()))
}

/// Android's entry point: the activity loads the library and calls this.
#[cfg(all(target_os = "android", not(feature = "hosted")))]
#[no_mangle]
fn android_main(android: vieww_platform_winit::AndroidApp) {
    // The platform wants a mount that returns nothing; the state handle is
    // ours to keep or drop, and on a phone nothing else needs it.
    // A Firebase Game Loop launch plays the per-app scenario (CI-01); the
    // sheet phase runs a search (the results card rises) and clears it.
    vieww_ui_kit::sense::set_haptics(Rc::new(
        vieww_platform_winit::mobile_services::AndroidServices::new(&android),
    ));
    let slot: Rc<RefCell<Option<Rc<AppState>>>> = Rc::new(RefCell::new(None));
    let for_back = Rc::clone(&slot);
    let farm = vieww_platform_winit::farm::Farm::from_launch(&android, "soma");
    // A farm run measures the app; the splash would be in its first frames.
    let measured = farm.is_some();
    let app = match farm {
        Some(farm) => {
            let slot = Rc::clone(&slot);
            farm.sheet(move |open| {
                if let Some(state) = slot.borrow().as_ref() {
                    if open {
                        search_for(state, "migraine");
                    } else {
                        clear(state);
                    }
                }
            })
            .install(app())
        }
        // Not a farm run: let the framework measure this phone and choose
        // the CPU or the GPU rasteriser (`App::auto_rasterizer`). Nothing
        // asked for the GPU before, so every phone drew on the CPU; on a
        // Galaxy A06 that was 15 frames a second where the GPU path held 40
        // (soma at rest, 2026-12-26). A farm run keeps the path its scenario
        // names.
        None => app().auto_rasterizer(),
    };
    let app = app.on_back(move |_| for_back.borrow().as_deref().is_some_and(system_back));
    if let Err(error) = app.run_android(android, move |driver| {
        *slot.borrow_mut() = Some(if measured { mount(driver) } else { launch(driver) });
    }) {
        log::error!("soma failed to start: {error}");
    }
}

/// iOS's entry point, called from `ios/App/main.m`.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn vieww_ios_main() {
    run();
}

#[cfg(test)]
mod lead_tests {
    /// A tap on the body opens a page: every region's overview is a title
    /// the library really has, so a rebuilt library cannot quietly lose one.
    #[test]
    fn every_regions_overview_is_in_the_library() {
        let db = crate::db::parse();
        for (key, title) in crate::LEADS {
            assert!(db.organs.iter().any(|o| o.key == *key), "{key} is not a region");
            assert!(crate::lead_topic(&db, key).is_some(), "the library has no page titled {title:?}");
        }
    }
}

#[cfg(test)]
mod motion_tests {
    use super::*;

    #[test]
    fn leaning_the_phone_looks_round_the_body_and_level_puts_it_back() {
        let runtime = vieww::element::Runtime::new();
        let state = build_state(&runtime);
        state.rig.borrow_mut().publish();
        let level = state.pose.peek().camera;

        state.rig.borrow_mut().set_lean((1.0, 0.0));
        let leaned = state.pose.peek().camera;
        assert!(
            (leaned.position.x - level.position.x).abs() > 0.3,
            "the view did not turn: {:?} to {:?}",
            level.position,
            leaned.position
        );
        // It looks at the same point from a different side: nothing was taken
        // over, so there is nothing to recentre afterwards.
        assert!((leaned.target.x - level.target.x).abs() < 1e-5);

        state.rig.borrow_mut().set_lean((0.0, 0.0));
        let back = state.pose.peek().camera;
        assert!((back.position.x - level.position.x).abs() < 1e-5);
        assert!((back.position.z - level.position.z).abs() < 1e-5);
    }

    #[test]
    fn back_closes_the_search_and_leaves_from_the_resting_body() {
        let runtime = vieww::element::Runtime::new();
        let state = build_state(&runtime);
        assert!(!system_back(&state), "at rest, Back leaves the app");

        search_for(&state, "migraine");
        assert!(!state.results.get().is_empty(), "the search found something");
        assert!(system_back(&state));
        assert!(state.results.get().is_empty());
        assert!(state.query.get().text.is_empty());
        assert!(!system_back(&state));
    }
}

#[cfg(test)]
mod contrast_tests {
    use super::*;

    /// WCAG 2.1 contrast ratio (SC 1.4.3).
    fn ratio(a: Color, b: Color) -> f32 {
        fn lin(v: u8) -> f32 {
            let c = f32::from(v) / 255.0;
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        fn lum(c: Color) -> f32 {
            0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
        }
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// A11Y-01: soma's text tokens on its grounds (the glass card composited
    /// over the ground, as it is drawn).
    #[test]
    fn text_tokens_meet_aa_on_every_ground() {
        let glass = CARD_GLASS.over(GROUND);
        for (what, fg) in [("INK", INK), ("MUTED", MUTED), ("ACCENT", ACCENT), ("CORAL", CORAL)] {
            for (on, bg) in [("GROUND", GROUND), ("CARD", CARD), ("CARD_GLASS", glass)] {
                let r = ratio(fg, bg);
                assert!(r >= 4.5, "{what} on {on}: {r:.2}:1");
            }
        }
    }
}
