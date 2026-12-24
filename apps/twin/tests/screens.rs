//! TW-01: the eight screens render headless, none overflows, none is blank,
//! and the morse is the morse. UX-03: they fit any phone, on any tier, and
//! the gestures go where the finger sends them.

use std::time::Duration;

use vieww::foundation::{Accessibility, Offset, PointerEvent, PointerId, QualityProfile, Size};
use vieww::FrameDriver;
use vieww_paint::native::NativeRenderer;

use twin::{mount, pixel_runs, Motion, Screen, GROUND, SURFACE, TABS};

/// A driver and a clock that only goes forward.
struct Rig {
    driver: FrameDriver,
    now: Duration,
}

impl Rig {
    fn new(size: Size) -> Self {
        Self { driver: FrameDriver::new(size), now: Duration::ZERO }
    }

    fn frame(&mut self) {
        self.now += Duration::from_millis(16);
        self.driver.draw_frame_at(self.now);
    }

    /// Draw until nothing moves; the frames it took.
    fn settle(&mut self) -> u32 {
        self.frame();
        self.frame();
        let mut frames = 2;
        while self.driver.is_animating() && frames < 400 {
            self.frame();
            frames += 1;
        }
        assert!(frames < 400, "never came to rest");
        frames
    }

    /// Draw this many frames: for ambient motion, where the twin's bob never
    /// stops and "at rest" is not a state.
    fn run(&mut self, frames: u32) {
        for _ in 0..frames {
            self.frame();
        }
    }

    /// A finger from `from` to `to` over `ms` milliseconds, then lifted.
    fn drag(&mut self, from: Offset, to: Offset, ms: u64) {
        let id = PointerId(1);
        self.driver.handle_pointer(&PointerEvent::down(id, from, self.now));
        let steps = (ms / 16).max(2);
        let mut last = from;
        for step in 1..=steps {
            #[allow(clippy::cast_precision_loss)]
            let t = step as f32 / steps as f32;
            let at = Offset::new(from.dx + (to.dx - from.dx) * t, from.dy + (to.dy - from.dy) * t);
            self.now += Duration::from_millis(16);
            self.driver.handle_pointer(&PointerEvent::moved(id, last, at, self.now));
            self.driver.draw_frame_at(self.now);
            last = at;
        }
        self.driver.handle_pointer(&PointerEvent::up(id, to, self.now));
    }

    fn tap(&mut self, at: Offset) {
        let id = PointerId(1);
        self.driver.handle_pointer(&PointerEvent::down(id, at, self.now));
        self.now += Duration::from_millis(40);
        self.driver.handle_pointer(&PointerEvent::up(id, at, self.now));
    }

    fn inked(&self, renderer: &mut NativeRenderer) -> usize {
        let size = self.driver.size();
        let (pixels, _) = renderer
            .render_to_pixels(self.driver.scene(), size.width as u32, size.height as u32, GROUND)
            .expect("renders");
        let bg = [GROUND.r, GROUND.g, GROUND.b];
        pixels.data().chunks(4).filter(|p| p[..3] != bg).count()
    }
}

#[test]
fn all_eight_screens_render_without_overflow_and_are_not_blank() {
    vieww_render::overflow::forget_reported();
    let mut renderer = NativeRenderer::new();
    let mut rig = Rig::new(SURFACE);
    let state = mount(&mut rig.driver, Motion::Still);
    assert_eq!(Screen::ALL.len(), 8);
    for screen in Screen::ALL {
        state.go(screen);
        rig.settle();
        let inked = rig.inked(&mut renderer);
        assert!(inked > 4_000, "{} is not blank ({inked} px inked)", screen.name());
    }
    assert_eq!(vieww_render::overflow::reported(), 0, "no screen overflows its box");
}

/// The phones people have: a 4-inch SE, small and tall Androids, a foldable's
/// cover, and a tablet. And a phone turned on its side.
#[test]
fn every_screen_fits_every_phone() {
    let sizes = [
        (320.0, 568.0),
        (360.0, 640.0),
        (360.0, 800.0),
        (412.0, 915.0),
        (430.0, 932.0),
        (280.0, 653.0),
        (768.0, 1024.0),
        (844.0, 390.0),
    ];
    let mut renderer = NativeRenderer::new();
    for (w, h) in sizes {
        vieww_render::overflow::forget_reported();
        let mut rig = Rig::new(Size::new(w, h));
        let state = mount(&mut rig.driver, Motion::Ambient);
        for screen in Screen::ALL {
            state.go(screen);
            rig.run(90);
            assert!(rig.inked(&mut renderer) > 2_000, "{} is blank at {w}x{h}", screen.name());
            assert_eq!(
                vieww_render::overflow::reported(),
                0,
                "{} overflows at {w}x{h}",
                screen.name()
            );
        }
    }
}

/// Low, medium and high: the same screens, whatever the device can afford.
#[test]
fn every_screen_renders_on_every_tier() {
    let mut renderer = NativeRenderer::new();
    for quality in [QualityProfile::LOW, QualityProfile::MEDIUM, QualityProfile::HIGH] {
        vieww_render::overflow::forget_reported();
        let mut rig = Rig::new(SURFACE);
        rig.driver.set_quality(quality);
        let motion = Motion::gate(!quality.ambient_motion, false);
        let state = mount(&mut rig.driver, motion);
        for screen in Screen::ALL {
            state.go(screen);
            rig.run(90);
            assert!(rig.inked(&mut renderer) > 4_000, "{} on {}", screen.name(), quality.tier);
        }
        assert_eq!(vieww_render::overflow::reported(), 0, "overflow on {}", quality.tier);
    }
}

#[test]
fn the_screen_signal_is_what_the_shell_shows() {
    let mut rig = Rig::new(SURFACE);
    let state = mount(&mut rig.driver, Motion::Still);
    rig.settle();
    assert_eq!(state.screen.get(), Screen::Home);
    state.go(Screen::Chat);
    rig.settle();
    assert_eq!(state.screen.get(), Screen::Chat);
    assert_eq!(state.tab(), 2);
}

#[test]
fn a_swipe_left_turns_to_the_next_tab_and_a_swipe_right_turns_back() {
    let mut rig = Rig::new(SURFACE);
    let state = mount(&mut rig.driver, Motion::Still);
    rig.settle();
    rig.drag(Offset::new(330.0, 400.0), Offset::new(60.0, 410.0), 160);
    rig.settle();
    assert_eq!(state.screen.get(), TABS[1], "a swipe left is the next tab");
    rig.drag(Offset::new(60.0, 400.0), Offset::new(330.0, 410.0), 160);
    rig.settle();
    assert_eq!(state.screen.get(), TABS[0], "and a swipe right is the one before");
    // The first page has nothing before it: it gives, and stays.
    rig.drag(Offset::new(60.0, 400.0), Offset::new(330.0, 410.0), 160);
    rig.settle();
    assert_eq!(state.screen.get(), TABS[0]);
}

#[test]
fn a_vertical_drag_scrolls_the_page_and_does_not_turn_it() {
    let mut rig = Rig::new(Size::new(320.0, 568.0));
    let state = mount(&mut rig.driver, Motion::Still);
    rig.settle();
    let mut renderer = NativeRenderer::new();
    let before = rig.inked(&mut renderer);
    rig.drag(Offset::new(160.0, 420.0), Offset::new(170.0, 140.0), 200);
    rig.settle();
    assert_eq!(state.screen.get(), Screen::Home, "scrolling must not page");
    assert_ne!(rig.inked(&mut renderer), before, "the page did not scroll");
}

#[test]
fn a_pushed_screen_is_swiped_back_and_back_steps_home_then_out() {
    let mut rig = Rig::new(SURFACE);
    let state = mount(&mut rig.driver, Motion::Still);
    state.go(Screen::Mind);
    rig.settle();
    state.go(Screen::Key);
    rig.settle();
    // Swiped away to the right: the tab it was pushed over is back.
    rig.drag(Offset::new(40.0, 300.0), Offset::new(340.0, 310.0), 160);
    rig.settle();
    assert_eq!(state.screen.get(), Screen::Mind);

    // The Back button: a pushed screen first, then to Home, then out.
    state.go(Screen::Call);
    rig.settle();
    assert!(state.back());
    rig.settle();
    assert_eq!(state.screen.get(), Screen::Mind);
    assert!(state.back());
    rig.settle();
    assert_eq!(state.screen.get(), Screen::Home);
    assert!(!state.back(), "nowhere left to go: Back leaves the app");
}

#[test]
fn a_tab_tapped_is_the_tab_shown() {
    let mut rig = Rig::new(SURFACE);
    let state = mount(&mut rig.driver, Motion::Still);
    rig.settle();
    // The fourth of five tabs, in the bar along the bottom.
    rig.tap(Offset::new(SURFACE.width * 0.7, SURFACE.height - 30.0));
    rig.settle();
    assert_eq!(state.screen.get(), TABS[3]);
}

/// At rest nothing asks for a frame.
#[test]
fn a_still_screen_costs_no_frames() {
    let mut rig = Rig::new(SURFACE);
    let _state = mount(&mut rig.driver, Motion::Still);
    rig.settle();
    assert!(!rig.driver.is_animating());
}

/// With ambient motion the only thing asking is the twin's bob, and it asks
/// for its next beat rather than for every frame.
#[test]
fn the_idle_twin_asks_for_a_beat_not_for_every_frame() {
    let mut rig = Rig::new(SURFACE);
    let state = mount(&mut rig.driver, Motion::Ambient);
    rig.run(120);
    let deadline = rig.driver.tickers().next_deadline(rig.now);
    let wait = deadline.expect("the bob names its next change") - rig.now;
    assert!(wait > Duration::from_millis(100) || wait.is_zero(), "woke after {wait:?}");
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..150 {
        rig.frame();
        seen.insert(state.lift.get());
    }
    assert_eq!(seen.len(), 2, "the twin never bobbed: {seen:?}");
}

#[test]
fn reduced_motion_cuts_instead_of_sliding() {
    let mut rig = Rig::new(SURFACE);
    rig.driver.set_accessibility(Accessibility::new(true, false, 1.0));
    let state = mount(&mut rig.driver, Motion::Still);
    rig.settle();
    state.go(Screen::Teach);
    let frames = rig.settle();
    assert!(frames <= 4, "it slid for {frames} frames");
}

#[test]
fn ambient_motion_is_gated_on_the_low_tier_and_reduced_motion() {
    assert_eq!(Motion::gate(true, false), Motion::Still);
    assert_eq!(Motion::gate(false, true), Motion::Still);
    assert_eq!(Motion::gate(false, false), Motion::Ambient);
}

#[test]
fn morse_timing_is_one_three_five() {
    // "e" = dot; "t" = dash; "et" = dot, 3u gap, dash.
    assert_eq!(pixel_runs("e"), vec![(true, 1)]);
    assert_eq!(pixel_runs("t"), vec![(true, 3)]);
    assert_eq!(pixel_runs("et"), vec![(true, 1), (false, 3), (true, 3)]);
    // "i" = dot gap dot (1u); a word gap is 5u.
    assert_eq!(pixel_runs("i"), vec![(true, 1), (false, 1), (true, 1)]);
    assert_eq!(pixel_runs("e e"), vec![(true, 1), (false, 5), (true, 1)]);
}
