//! twin — a digital life: a pixel twin that lives in a shared world, with
//! morse code in its pixels and an encrypted mind (see `CONCEPT.md`).
//!
//! This crate is the client's screens (TW-01): eight of them, built from
//! `design/screens-v2`, rendering headless through the native rasteriser.
//! Networking, the encrypted store and the phone hosts are separate work.
//!
//! # How it moves (UX-03)
//!
//! The five tabs are pages side by side, swiped between; Call, Friends and
//! Key slide in over them and are swiped back; every page scrolls with a
//! fling and a bounce; controls sink under the finger and tick. The room
//! leans with the phone (the accelerometer) and the twin bobs once a second.
//! All of it is `vieww_ui_kit::flow` and `sense`, so it honours reduced motion
//! and costs no frames at rest.
//!
//! # The tier-low rules, from day one
//!
//! * **No blur, no glass, no shadows** — every surface is a flat fill and a
//!   1 px edge, so the low tier draws exactly what the high tier does.
//! * **One 3 px pixel grid** — sprites and the world are filled rectangles
//!   on multiples of [`PX`]; nothing is scaled, so nothing is resampled.
//! * **Ambient motion is gated** — the idle sway and the morse blink read
//!   [`Motion`]: `Still` when the person asks for reduced motion or the tier
//!   is low, and the frame is then the same picture, held.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use vieww::element::{Runtime, ScrollController, Signal};
use vieww::foundation::{Color, FontWeight, Size, TextStyle};
use vieww::prelude::*;
use vieww::{ScrollPhysics, Ticker};
use vieww_ui_kit::sense::Tilt;

mod pixel;
pub mod scene;
mod screens;

pub use pixel::{morse_runs as pixel_runs, Avatar, Morse};
pub use screens::{screen_view, Screen, TABS};

/// The logical size the screens are drawn for (a 390×844 phone).
pub const SURFACE: Size = Size {
    width: 390.0,
    height: 844.0,
};

/// The pixel grid, in logical pixels.
pub const PX: f32 = 3.0;

// ---- tokens (DESIGN_SPEC: twin skin) ---------------------------------------

pub const GROUND: Color = Color::rgb(0x0B, 0x0D, 0x0B);
pub const PANEL: Color = Color::rgb(0x11, 0x16, 0x14);
pub const EDGE: Color = Color::rgb(0x23, 0x2B, 0x27);
/// Phosphor mint: the twin, and every action. 15.6:1 on [`GROUND`].
pub const MINT: Color = Color::rgb(0x7D, 0xFF, 0xA8);
/// Amber: morse, and only morse.
pub const AMBER: Color = Color::rgb(0xF6, 0xB9, 0x5A);
pub const BLUE: Color = Color::rgb(0x7A, 0xA2, 0xF7);
pub const INK: Color = Color::rgb(0xE8, 0xEE, 0xE8);
pub const MUTED: Color = Color::rgb(0x8C, 0x97, 0x8C);

/// Ambient motion, decided once from the tier and the accessibility setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// The twin sways and the morse strip blinks.
    Ambient,
    /// A held frame: low tier, or reduced motion asked for.
    Still,
}

impl Motion {
    /// `Still` when the tier is low or reduced motion is on.
    #[must_use]
    pub const fn gate(low_tier: bool, reduce_motion: bool) -> Self {
        if low_tier || reduce_motion {
            Self::Still
        } else {
            Self::Ambient
        }
    }
}

/// twin's skin for the shared kit (UX-01): the night plate and phosphor mint.
#[must_use]
pub fn skin() -> vieww_ui_kit::Skin {
    use vieww::foundation::FontWeight as W;
    vieww_ui_kit::Skin {
        ground: GROUND,
        panel: PANEL,
        edge: EDGE,
        accent: MINT,
        accent_tint: Color::rgb(0x12, 0x2A, 0x1E),
        ink: INK,
        muted: MUTED,
        danger: (Color::rgb(0x3A, 0x14, 0x18), Color::rgb(0xFF, 0x8A, 0x94), Color::rgb(0x6A, 0x24, 0x2C)),
        radius: 4.0,
        chip_radius: 4.0,
        badge_radius: 3.0,
        button_pad: (14.0, 12.0),
        button_text: 14.0,
        card_pad: (14.0, 12.0),
        chip_pad: (12.0, 8.0),
        chip_height: 40.0,
        chip_text: (12.0, 0.2),
        badge_pad: (6.0, 3.0),
        // 11 px: the floor (DESIGN_SPEC §1.2) is the pixel face's own size.
        badge_text: (11.0, 0.8),
        press_dim: 0.25,
        toast_fill: PANEL,
        toast_ink: INK,
        toast_pad: (16.0, 10.0),
        toast_text: (13.0, W::Medium),
        toast_max_width: 310.0,
        toast_shadow: None,
        icon_button: (28.0, 44.0),
        callout_pad: (12.0, 10.0),
        callout_text: (13.0, 12.0),
    }
}

// ---- state ---------------------------------------------------------------

/// What the screens read and the tab bar changes.
#[derive(Debug)]
pub struct TwinState {
    /// The screen on top: a tab, or one pushed over the tabs.
    pub screen: Signal<Screen>,
    pub motion: Motion,
    /// The tab under a pushed screen.
    tab: Cell<usize>,
    /// A pushed screen is on its way out.
    closing: Signal<bool>,
    /// How the phone is leaning; level when motion is still.
    pub tilt: Tilt,
    /// The twin's idle bob, in sprite cells.
    pub lift: Signal<i32>,
    /// The twin's eyes are closed: one frame of a blink.
    pub blink: Signal<bool>,
    /// One scroll position per screen, so a page comes back where it was left.
    scrolls: Vec<ScrollController>,
    idle: Rc<RefCell<Idle>>,
}

impl TwinState {
    /// The tab showing, or under the pushed screen.
    #[must_use]
    pub fn tab(&self) -> usize {
        self.tab.get()
    }

    pub(crate) fn scroll(&self, screen: Screen) -> &ScrollController {
        &self.scrolls[screen.index()]
    }

    /// Show `screen`.
    pub fn go(&self, screen: Screen) {
        self.closing.set(false);
        self.screen.set(screen);
    }

    /// The pushed screen has left: the tab under it is the screen again.
    pub(crate) fn dismissed(&self) {
        self.go(TABS[self.tab.get()]);
    }

    /// Go back one step: a pushed screen slides away, another tab returns to
    /// Home. `false` at Home, where Back leaves the app.
    pub fn back(&self) -> bool {
        let current = self.screen.peek();
        if !current.is_tab() {
            self.closing.set(true);
            true
        } else if current != Screen::Home {
            self.go(Screen::Home);
            true
        } else {
            false
        }
    }
}

/// The twin's idle life: up one cell and down again, [`Idle::BEAT`] apart,
/// and a blink every [`Idle::BLINK_EVERY`].
///
/// A handful of frames a second rather than sixty: it names its next change,
/// so the loop sleeps in between.
#[derive(Debug)]
struct Idle {
    lift: Signal<i32>,
    blink: Signal<bool>,
    reduced: bool,
}

impl Idle {
    const BEAT: u128 = 900;
    const BLINK_EVERY: u128 = 3_700;
    /// Where in each cycle the eyes close, and for how long.
    const BLINK_AT: u128 = 2_300;
    const BLINK_FOR: u128 = 140;

    /// The bob and the blink at `ms`.
    const fn pose(ms: u128) -> (i32, bool) {
        let phase = ms % Self::BLINK_EVERY;
        let shut = phase >= Self::BLINK_AT && phase < Self::BLINK_AT + Self::BLINK_FOR;
        ((ms / Self::BEAT % 2) as i32, shut)
    }

    /// The next time after `ms` that the pose changes.
    fn next_change(ms: u128) -> u128 {
        let bob = (ms / Self::BEAT + 1) * Self::BEAT;
        let cycle = ms / Self::BLINK_EVERY * Self::BLINK_EVERY;
        let blink = [
            cycle + Self::BLINK_AT,
            cycle + Self::BLINK_AT + Self::BLINK_FOR,
            cycle + Self::BLINK_EVERY + Self::BLINK_AT,
        ]
        .into_iter()
        .find(|at| *at > ms)
        .unwrap_or(bob);
        bob.min(blink)
    }
}

impl Ticker for Idle {
    fn tick(&mut self, now: Duration) -> bool {
        self.reduced = false;
        let (lift, shut) = Self::pose(now.as_millis());
        let mut changed = false;
        if self.lift.peek() != lift {
            self.lift.set(lift);
            changed = true;
        }
        if self.blink.peek() != shut {
            self.blink.set(shut);
            changed = true;
        }
        changed
    }

    fn is_animating(&self) -> bool {
        true
    }

    fn next_deadline(&self, now: Duration) -> Option<Duration> {
        if self.reduced {
            return Some(now + Duration::from_secs(3600));
        }
        let next = Self::next_change(now.as_millis());
        Some(Duration::from_millis(u64::try_from(next).unwrap_or(u64::MAX)))
    }

    /// Reduced motion: the twin stands still, eyes open.
    fn settle(&mut self, _now: Duration) -> bool {
        self.reduced = true;
        let moved = self.lift.peek() != 0 || self.blink.peek();
        if moved {
            self.lift.set(0);
            self.blink.set(false);
        }
        moved
    }
}

pub fn build_state(rt: &Runtime, motion: Motion) -> Rc<TwinState> {
    let lift = rt.signal(0);
    let blink = rt.signal(false);
    Rc::new(TwinState {
        screen: rt.signal(Screen::Home),
        motion,
        tab: Cell::new(0),
        closing: rt.signal(false),
        tilt: Tilt::new(rt),
        scrolls: Screen::ALL
            .iter()
            .map(|_| ScrollController::new(rt, ScrollPhysics::ios()))
            .collect(),
        idle: Rc::new(RefCell::new(Idle {
            lift: lift.clone(),
            blink: blink.clone(),
            reduced: false,
        })),
        lift,
        blink,
    })
}

// ---- shared text helpers --------------------------------------------------

#[must_use]
pub fn style(size: f32, weight: FontWeight, color: Color, spacing: f32) -> TextStyle {
    TextStyle::new(size)
        .weight(weight)
        .color(color)
        .letter_spacing(spacing)
}

/// The Geist faces, bundled; the pixel face (Silkscreen) is not yet, so
/// `pixel_label` approximates it with tracked capitals.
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

#[must_use]
pub fn theme() -> ThemeData {
    ThemeData::dark()
}

/// The root widget: the current screen inside the theme.
#[must_use]
pub fn root(state: &Rc<TwinState>) -> WidgetNode {
    Theme::new(theme()).child(screens::shell(state)).into()
}

/// Mount the app on a driver.
pub fn mount(driver: &mut vieww::FrameDriver, motion: Motion) -> Rc<TwinState> {
    let state = build_state(driver.elements().runtime(), motion);
    for scroll in &state.scrolls {
        scroll.attach(driver.tickers());
    }
    if motion == Motion::Ambient {
        state.tilt.attach(driver.tickers());
        driver.tickers().add(&state.idle);
    }
    driver.set_fonts(fonts());
    driver.set_root(root(&state));
    state
}

/// The app, and the slot its state lands in once the window exists.
#[cfg(not(target_arch = "wasm32"))]
type Slot = Rc<RefCell<Option<Rc<TwinState>>>>;

#[cfg(not(target_arch = "wasm32"))]
fn configure(app: vieww_platform_winit::App) -> (vieww_platform_winit::App, Slot) {
    let slot: Slot = Rc::new(RefCell::new(None));
    let for_back = Rc::clone(&slot);
    let app = app
        .title("twin")
        .background(GROUND)
        .theme(theme())
        .on_back(move |_| for_back.borrow().as_ref().is_some_and(|state| state.back()));
    (app, slot)
}

/// Mount on the device as it is: ambient motion only where the tier allows
/// it, and the accelerometer only then.
#[cfg(not(target_arch = "wasm32"))]
fn start(driver: &mut vieww::FrameDriver, slot: &Slot) {
    let motion = Motion::gate(!driver.quality().ambient_motion, false);
    let state = mount(driver, motion);
    if motion == Motion::Ambient {
        state
            .tilt
            .listen(&*vieww_platform_winit::sensors::device());
    }
    *slot.borrow_mut() = Some(state);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run() {
    use vieww_platform_winit::App;
    #[cfg(target_os = "ios")]
    vieww_ui_kit::sense::set_haptics(Rc::new(
        vieww_platform_winit::mobile_services::IosServices,
    ));
    let (app, slot) = configure(App::new().size(SURFACE));
    match app.run(move |driver| start(driver, &slot)) {
        Ok(report) => println!("{report}"),
        Err(error) => eprintln!("twin failed to start: {error}"),
    }
}

/// Android calls this, not `main`: the activity loads the library.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(android: vieww_platform_winit::AndroidApp) {
    vieww_ui_kit::sense::set_haptics(Rc::new(
        vieww_platform_winit::mobile_services::AndroidServices::new(&android),
    ));
    let (app, slot) = configure(vieww_platform_winit::App::new());
    if let Err(error) = app.run_android(android, move |driver| start(driver, &slot)) {
        eprintln!("twin failed to start: {error}");
    }
}

#[cfg(test)]
mod idle_tests {
    use super::*;

    #[test]
    fn the_twin_bobs_each_beat_and_blinks_briefly_each_cycle() {
        assert_eq!(Idle::pose(0), (0, false));
        assert_eq!(Idle::pose(900), (1, false));
        assert_eq!(Idle::pose(1800), (0, false));
        assert!(Idle::pose(2_350).1, "eyes shut mid-blink");
        assert!(!Idle::pose(2_440).1, "and open again 140 ms later");
        let shut = (0..Idle::BLINK_EVERY).filter(|ms| Idle::pose(*ms).1).count();
        assert_eq!(shut as u128, Idle::BLINK_FOR);
    }

    #[test]
    fn it_names_every_change_and_wakes_for_nothing_else() {
        let mut ms = 0;
        let mut wakes = 0;
        while ms < 37_000 {
            let next = Idle::next_change(ms);
            assert!(next > ms);
            // Nothing changes between now and the time it asked for.
            assert_eq!(Idle::pose(ms), Idle::pose(next - 1), "missed a change before {next}");
            assert_ne!(Idle::pose(next - 1), Idle::pose(next), "woke at {next} for nothing");
            ms = next;
            wakes += 1;
        }
        assert!(wakes < 37 * 4, "{wakes} wakes in 37 s is not sleeping");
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

    /// A11Y-01: twin's inks on its two grounds.
    #[test]
    fn text_tokens_meet_aa_on_every_ground() {
        for (what, fg) in [("INK", INK), ("MUTED", MUTED), ("MINT", MINT), ("AMBER", AMBER), ("BLUE", BLUE)] {
            for (on, bg) in [("GROUND", GROUND), ("PANEL", PANEL)] {
                let r = ratio(fg, bg);
                assert!(r >= 4.5, "{what} on {on}: {r:.2}:1");
            }
        }
    }
}
