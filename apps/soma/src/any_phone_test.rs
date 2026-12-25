//! In the crate rather than in `tests/`, for the reason `keyboard_test` gives.
//!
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
    driver.set_fonts(crate::fonts());
    driver.set_quality(quality);
    driver.set_accessibility(Accessibility::new(false, false, text_scale));
    let state = crate::mount(&mut driver);
    let mut now = Duration::ZERO;
    let mut check = |driver: &mut FrameDriver, what: &str| {
        for _ in 0..30 {
            now += Duration::from_millis(16);
            driver.draw_frame_at(now);
        }
        assert_eq!(overflow::reported(), 0, "{what} overflows at {w}x{h}, text x{text_scale}");
    };
    check(&mut driver, "the body at rest");

    crate::search_for(&state, "heart");
    check(&mut driver, "search results");
    assert!(!state.results.peek().is_empty(), "the atlas knows the heart");

    crate::select_topic(&state, 0);
    check(&mut driver, "an answer");
    if state.results.peek().len() > 1 {
        crate::select_topic(&state, 1);
        check(&mut driver, "a second answer, with history");
    }
    crate::go_back(&state);
    check(&mut driver, "back from an answer");

    crate::search_for(&state, "what is the longest and most improbable question anybody could type about a knee");
    check(&mut driver, "a long query");
    crate::clear(&state);
    check(&mut driver, "cleared");

    crate::pick_body(&state, w * 0.5, h * 0.35);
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

#[test]
fn the_search_field_stays_in_sight_over_the_keyboard() {
    for (w, h, keyboard) in [(320.0, 568.0, 253.0), (390.0, 844.0, 336.0)] {
        overflow::forget_reported();
        let mut driver = FrameDriver::new(Size::new(w, h));
        driver.set_fonts(crate::fonts());
        let state = crate::mount(&mut driver);
        let mut now = Duration::ZERO;
        driver.draw_frame_at(now);
        let caret = caret_over_keyboard(&mut driver, &mut now, keyboard);
        assert!(caret.bottom <= h - keyboard, "{caret:?} is under the keyboard at {w}x{h}");
        assert!(caret.top >= 47.0, "{caret:?} is under the status bar at {w}x{h}");
        crate::search_for(&state, "chest pain");
        for _ in 0..90 {
            now += Duration::from_millis(16);
            driver.draw_frame_at(now);
        }
        let caret = driver.ime_cursor_area().expect("still typing");
        assert!(caret.bottom <= h - keyboard && caret.top >= 47.0, "with results: {caret:?}");
        assert_eq!(overflow::reported(), 0);
    }
}
