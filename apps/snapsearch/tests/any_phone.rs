//! UX-03: every state of the screen fits every phone, on every tier.
//!
//! A 4-inch SE, small and tall Androids, a large phone, a tablet, and a phone
//! on its side; the lowest and highest quality tiers; ordinary and enlarged
//! text. For each: the library, each photo-access card, the search sheet in
//! both modes, results, the Space map and the detail view are laid out, and
//! the layout engine must not report a single box overflowing its parent.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use snapsearch::photo;
use snapsearch::state::{Access, AppState, LibraryView, SearchMode};
use vieww::foundation::{Accessibility, QualityProfile, Size};
use vieww::render::overflow;
use vieww::FrameDriver;

const SIZES: [(f32, f32); 7] = [
    (280.0, 560.0),
    (320.0, 568.0),
    (360.0, 640.0),
    (390.0, 844.0),
    (430.0, 932.0),
    (768.0, 1024.0),
    (844.0, 390.0),
];

struct Rig {
    driver: FrameDriver,
    state: AppState,
    now: Duration,
    what: String,
}

impl Rig {
    fn new(w: f32, h: f32, quality: QualityProfile, text_scale: f32) -> Self {
        std::env::set_var("SNAPSEARCH_PHOTOS", "/nonexistent-snapsearch-photos");
        let mut driver = FrameDriver::new(Size::new(w, h));
        driver.set_quality(quality);
        driver.set_accessibility(Accessibility::new(false, false, text_scale));
        let slot = Rc::new(RefCell::new(None));
        snapsearch::app::build_root(&mut driver, &slot);
        let state = slot.borrow().clone().expect("state");
        state.photos.set(photo::sample_library(24));
        Self { driver, state, now: Duration::ZERO, what: format!("{w}x{h}, text x{text_scale}") }
    }

    fn check(&mut self, screen: &str) {
        for _ in 0..12 {
            self.now += Duration::from_millis(50);
            self.state.pump_loader();
            self.state.advance_clock();
            self.driver.draw_frame_at(self.now);
        }
        assert_eq!(overflow::reported(), 0, "{screen} overflows at {}", self.what);
    }
}

fn walk(w: f32, h: f32, quality: QualityProfile, text_scale: f32) {
    overflow::forget_reported();
    let mut rig = Rig::new(w, h, quality, text_scale);
    rig.check("the library");

    for access in [Access::Ask, Access::Blocked, Access::Add] {
        rig.state.access.set(access);
        rig.check(&format!("the {access:?} card"));
    }
    rig.state.access.set(Access::Ready);

    rig.state.open_sheet();
    rig.check("the search sheet");
    rig.state.set_mode(SearchMode::Photo);
    rig.check("the search sheet, by photo");
    rig.state.set_mode(SearchMode::Text);

    rig.state.text_query.set("sunset over the ocean with a very long description indeed".into());
    rig.state.run_search();
    // The search runs on a worker and is held on screen for a real quarter
    // second, so this waits in real time.
    for _ in 0..400 {
        std::thread::sleep(Duration::from_millis(5));
        rig.now += Duration::from_millis(50);
        rig.state.pump_loader();
        rig.state.advance_clock();
        rig.driver.draw_frame_at(rig.now);
        if rig.state.results.peek().is_some() {
            break;
        }
    }
    assert!(rig.state.results.peek().is_some(), "the search finished");
    rig.check("the results");

    rig.state.set_view(LibraryView::Space);
    rig.check("the Space map");
    rig.state.set_view(LibraryView::Grid);
    rig.state.clear_search();

    let first = rig.state.photos.peek()[0].clone();
    rig.state.open_detail(first);
    rig.check("the detail view");
    rig.state.close_detail();
    rig.check("the library again");
}

#[test]
fn every_state_fits_every_phone_on_the_lowest_tier() {
    for (w, h) in SIZES {
        walk(w, h, QualityProfile::LOW, 1.0);
    }
}

#[test]
fn every_state_fits_every_phone_on_the_highest_tier() {
    for (w, h) in SIZES {
        walk(w, h, QualityProfile::HIGH, 1.0);
    }
}

/// Somebody who has turned the system text size up still gets a screen that
/// fits.
#[test]
fn enlarged_text_still_fits_the_small_and_the_common_phone() {
    for (w, h) in [(320.0, 568.0), (390.0, 844.0)] {
        walk(w, h, QualityProfile::MEDIUM, 1.3);
    }
}

/// Focus the screen's text field the way a keyboard-only person would, then
/// open the on-screen keyboard and find the caret.
fn caret_over_keyboard(driver: &mut FrameDriver, now: &mut Duration, keyboard: f32) -> vieww::foundation::Rect {
    use vieww::foundation::{EdgeInsets, KeyEvent, LogicalKey, NamedKey};
    let mut frames = |driver: &mut FrameDriver, n: u32| {
        for _ in 0..n {
            *now += Duration::from_millis(16);
            driver.draw_frame_at(*now);
        }
    };
    for _ in 0..60 {
        if driver.accepts_text() {
            break;
        }
        driver.handle_key(&KeyEvent::down(LogicalKey::Named(NamedKey::Tab), Duration::ZERO));
        frames(driver, 2);
    }
    assert!(driver.accepts_text(), "no text field was reached");
    let size = driver.size();
    driver.set_view_metrics(vieww::ViewMetrics {
        view_insets: EdgeInsets::only(0.0, 0.0, 0.0, keyboard),
        safe_area: EdgeInsets::only(0.0, 47.0, 0.0, 34.0),
        ..vieww::ViewMetrics::plain(size)
    });
    frames(driver, 60);
    driver.ime_cursor_area().expect("a caret")
}

/// The description is typed into a sheet at the bottom of the screen, which
/// is exactly where a phone puts its keyboard.
#[test]
fn the_field_stays_in_sight_over_the_keyboard() {
    for (w, h, keyboard) in [(320.0, 568.0, 253.0), (390.0, 844.0, 336.0)] {
        overflow::forget_reported();
        let mut rig = Rig::new(w, h, QualityProfile::HIGH, 1.0);
        rig.state.open_sheet();
        rig.check("the sheet");
        let caret = caret_over_keyboard(&mut rig.driver, &mut rig.now, keyboard);
        assert!(caret.bottom <= h - keyboard, "{caret:?} is under the keyboard at {w}x{h}");
        assert!(caret.top >= 47.0, "{caret:?} was pushed off the top at {w}x{h}");
        rig.check("the sheet over a keyboard");
    }
}

/// A photo is left the way photos are left on a phone: pulled down and let
/// go. A short pull puts it back.
#[test]
fn an_open_photo_is_flicked_away() {
    use vieww::foundation::{Offset, PointerEvent, PointerId};
    let mut rig = Rig::new(390.0, 844.0, QualityProfile::HIGH, 1.0);
    let photo = rig.state.photos.peek()[0].clone();
    let pull = |rig: &mut Rig, by: f32, steps: u32| {
        let id = PointerId(1);
        let mut last = Offset::new(195.0, 300.0);
        rig.driver.handle_pointer(&PointerEvent::down(id, last, rig.now));
        for step in 1..=steps {
            let at = Offset::new(195.0, 300.0 + by * step as f32 / steps as f32);
            rig.now += Duration::from_millis(16);
            rig.driver.handle_pointer(&PointerEvent::moved(id, last, at, rig.now));
            rig.driver.draw_frame_at(rig.now);
            last = at;
        }
        // Held still a moment, so only the distance counts for a short pull.
        if by < 100.0 {
            rig.now += Duration::from_millis(200);
            rig.driver.handle_pointer(&PointerEvent::moved(id, last, last, rig.now));
        }
        rig.driver.handle_pointer(&PointerEvent::up(id, last, rig.now));
        for _ in 0..90 {
            rig.now += Duration::from_millis(16);
            rig.driver.draw_frame_at(rig.now);
        }
    };
    rig.state.open_detail(photo.clone());
    rig.check("the photo");
    pull(&mut rig, 40.0, 10);
    assert!(rig.state.detail.peek().is_some(), "a short pull puts it back");
    pull(&mut rig, 420.0, 10);
    assert!(rig.state.detail.peek().is_none(), "a long one sends it away");
    // And the system Back slides it out as well.
    rig.state.open_detail(photo);
    rig.check("the photo again");
    assert!(rig.state.back());
    pull(&mut rig, 0.0, 1);
    assert!(rig.state.detail.peek().is_none());
}
