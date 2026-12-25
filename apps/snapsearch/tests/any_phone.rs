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
