//! UX-03: every state of the atlas fits every phone, on every tier.
//!
//! The body at rest, a search with results, an answer open, a second answer
//! reached through history, a body part picked, and enlarged text — laid out
//! at seven sizes from a 4-inch SE to a tablet and a phone on its side, on
//! the lowest and highest quality tiers. The layout engine must not report
//! one box overflowing its parent.

use std::time::Duration;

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

fn walk(w: f32, h: f32, quality: QualityProfile, text_scale: f32) {
    overflow::forget_reported();
    let mut driver = FrameDriver::new(Size::new(w, h));
    driver.set_fonts(soma::fonts());
    driver.set_quality(quality);
    driver.set_accessibility(Accessibility::new(false, false, text_scale));
    let state = soma::mount(&mut driver);
    let mut now = Duration::ZERO;
    let mut check = |driver: &mut FrameDriver, what: &str| {
        for _ in 0..30 {
            now += Duration::from_millis(16);
            driver.draw_frame_at(now);
        }
        assert_eq!(overflow::reported(), 0, "{what} overflows at {w}x{h}, text x{text_scale}");
    };
    check(&mut driver, "the body at rest");

    soma::search_for(&state, "heart");
    check(&mut driver, "search results");
    assert!(!state.results.peek().is_empty(), "the atlas knows the heart");

    soma::select_topic(&state, 0);
    check(&mut driver, "an answer");
    if state.results.peek().len() > 1 {
        soma::select_topic(&state, 1);
        check(&mut driver, "a second answer, with history");
    }
    soma::go_back(&state);
    check(&mut driver, "back from an answer");

    soma::search_for(&state, "what is the longest and most improbable question anybody could type about a knee");
    check(&mut driver, "a long query");
    soma::clear(&state);
    check(&mut driver, "cleared");

    soma::pick_body(&state, w * 0.5, h * 0.35);
    check(&mut driver, "a body part picked");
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

#[test]
fn enlarged_text_still_fits_the_small_and_the_common_phone() {
    for (w, h) in [(320.0, 568.0), (390.0, 844.0)] {
        walk(w, h, QualityProfile::MEDIUM, 1.3);
    }
}
