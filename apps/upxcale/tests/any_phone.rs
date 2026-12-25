//! UX-03: every screen fits every phone, on every tier.
//!
//! The grid, the picker (with each state of the "your photos" button, and
//! with the person's own photos in it), the progress overlay, the rendered
//! grid, the compare sheet and a toast are laid out at seven sizes — a 4-inch
//! SE to a tablet, and a phone on its side — on the lowest and highest
//! quality tiers and with enlarged text. The layout engine must not report
//! one box overflowing its parent.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use upxcale::photos::{self, Library};
use upxcale::screens::landing::{compare_route, landing_route, picker_route, progress_route, Landing};
use upxcale::state::{Access, AppState};

use vieww_asset::{AssetBundle, DirectoryBundle};
use vieww_element::NavigatorController;
use vieww_foundation::task::{FrameWaker, Inline, NoWaker, Spawn};
use vieww_foundation::{Accessibility, QualityProfile, Size};
use vieww_render::{overflow, FrameDriver};
use vieww_widget::prelude::*;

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
        let mut driver = FrameDriver::new(Size::new(w, h));
        driver.set_quality(quality);
        driver.set_accessibility(Accessibility::new(false, false, text_scale));
        let runtime = driver.elements().runtime().clone();
        let bundle: Rc<dyn AssetBundle> =
            Rc::new(DirectoryBundle::at(concat!(env!("CARGO_MANIFEST_DIR"), "/assets")));
        let nav = NavigatorController::new(
            &runtime,
            Route::new("bootstrap", Rc::new(|_| SizedBox::shrink().into())),
        );
        let spawner: Rc<dyn Spawn> = Rc::new(Inline);
        let waker: Arc<dyn FrameWaker> = Arc::new(NoWaker);
        let state = AppState::new(runtime, Rc::new(Library::new(bundle)), nav.clone(), spawner, waker);
        let landing = Landing { state: state.clone() };
        nav.replace(landing_route(landing.clone()));
        nav.attach(driver.tickers());
        state.grid_scroll.attach(driver.tickers());
        state.picker_scroll.attach(driver.tickers());
        driver.set_root(landing);
        Self { driver, state, now: Duration::ZERO, what: format!("{w}x{h}, text x{text_scale}") }
    }

    fn check(&mut self, screen: &str) {
        for _ in 0..40 {
            self.now += Duration::from_millis(16);
            self.driver.draw_frame_at(self.now);
        }
        assert_eq!(overflow::reported(), 0, "{screen} overflows at {}", self.what);
    }
}

fn walk(w: f32, h: f32, quality: QualityProfile, text_scale: f32) {
    overflow::forget_reported();
    let mut rig = Rig::new(w, h, quality, text_scale);
    let state = rig.state.clone();
    rig.check("the grid");

    // The picker, with each thing its "your photos" button can say.
    state.nav.push(picker_route(state.clone()));
    rig.check("the picker");
    for access in [Access::Ask, Access::Blocked, Access::Add] {
        state.access.set(access);
        rig.check(&format!("the picker, {access:?}"));
    }
    state.access.set(Access::Ready);
    state.more.set(true);
    // And with photos of the person's own in it, in awkward shapes.
    let own = vec![
        photos::register_user("fit-tall", "a very long camera file name 2024-08-12 15.30.12", 1080, 2400),
        photos::register_user("fit-wide", "wide", 1600, 900),
    ];
    for photo in &own {
        state.library.adopt_source(photo, state.library.source(&photos::CATALOGUE[0]).unwrap());
    }
    state.own.set(own.clone());
    rig.check("the picker, with the person's photos");
    state.more.set(false);

    for id in ["a1", "a5", own[0].id] {
        state.toggle_pick(id);
    }
    rig.check("the picker, three picked");

    state.nav.replace(progress_route(state.clone()));
    state.progress.set(upxcale::state::RenderState {
        stages_done: 3,
        stages_total: 6,
        photos_done: 1,
        photos_total: 3,
        status: "Photo 2 of 3".to_string(),
    });
    rig.check("the progress overlay");

    assert!(state.start_render());
    while !state.poll_render() {}
    rig.check("the rendered grid");

    for id in ["a1", own[0].id] {
        state.open_compare(id);
        state.nav.push(compare_route(&state));
        rig.check("the compare sheet");
        state.toast.set(Some("Saved to your photos, in the upxcale album".into()));
        rig.check("the compare sheet with a toast");
        state.toast.set(None);
        state.back();
        rig.check("back on the grid");
    }
}

#[test]
fn every_screen_fits_every_phone_on_the_lowest_tier() {
    for (w, h) in SIZES {
        walk(w, h, QualityProfile::LOW, 1.0);
    }
}

#[test]
fn every_screen_fits_every_phone_on_the_highest_tier() {
    for (w, h) in SIZES {
        walk(w, h, QualityProfile::HIGH, 1.0);
    }
}

#[test]
fn enlarged_text_still_fits_the_small_and_the_common_phone() {
    for (w, h) in [(320.0, 568.0), (390.0, 844.0)] {
        walk(w, h, QualityProfile::MEDIUM, 1.3);
    }
}
