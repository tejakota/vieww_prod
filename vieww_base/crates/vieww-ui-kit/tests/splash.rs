//! The launch splash, through a real frame driver.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use vieww_foundation::{
    Accessibility, Color, KeyEvent, LogicalKey, NamedKey, Offset, PointerEvent, PointerId, Rect,
    Size,
};
use vieww_render::FrameDriver;
use vieww_ui_kit::splash::{tile, Splash, DURATION};
use vieww_widget::prelude::*;
use vieww_widget::GestureDetector;

struct App {
    driver: FrameDriver,
    taps: Rc<Cell<u32>>,
    /// How many times the mark has moved.
    drawn: Rc<Cell<u32>>,
    now: Duration,
}

impl App {
    fn launch(size: Size, reduce_motion: bool) -> Self {
        Self::launch_after(Duration::ZERO, size, reduce_motion)
    }

    fn launch_after(cover: Duration, size: Size, reduce_motion: bool) -> Self {
        let (taps, drawn) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let mut driver = FrameDriver::new(size);
        driver.set_accessibility(Accessibility {
            reduce_motion,
            ..Accessibility::default()
        });
        let (count, last) = (Rc::clone(&drawn), Cell::new(f32::NAN));
        let splash = Splash::new("app", Color::BLACK, Color::WHITE, move |book, side, t| {
            if last.replace(t).to_bits() != t.to_bits() {
                count.set(count.get() + 1);
            }
            tile(book, Rect::new(0.0, 0.0, side, side), 4.0, Color::WHITE, t);
        });
        let splash = splash.after(cover).around(driver.elements().runtime());
        driver.set_around(Some(splash));
        let tapped = Rc::clone(&taps);
        driver.set_root(
            GestureDetector::new()
                .on_tap(move |_| tapped.set(tapped.get() + 1))
                .child(Container::new().color(Color::rgb(10, 20, 30))),
        );
        let mut app = Self {
            driver,
            taps,
            drawn,
            now: Duration::ZERO,
        };
        app.run(Duration::from_millis(100));
        app
    }

    fn run(&mut self, time: Duration) {
        let end = self.now + time;
        while self.now < end {
            self.now += Duration::from_millis(10);
            self.driver.draw_frame_at(self.now);
        }
    }

    fn tap(&mut self) {
        let at = Offset::new(50.0, 50.0);
        self.driver
            .handle_pointer(&PointerEvent::down(PointerId(1), at, self.now));
        self.run(Duration::from_millis(20));
        self.driver
            .handle_pointer(&PointerEvent::up(PointerId(1), at, self.now));
        self.run(Duration::from_millis(20));
    }

    /// Whether the splash is on screen: it is moving.
    fn playing(&mut self) -> bool {
        let before = self.drawn.get();
        self.run(Duration::from_millis(30));
        self.drawn.get() > before
    }
}

const PHONE: Size = Size::new(390.0, 844.0);

#[test]
fn it_plays_then_leaves_the_app_alone() {
    assert!(DURATION <= Duration::from_millis(600));
    let mut app = App::launch(PHONE, false);
    assert!(app.playing());
    app.run(DURATION);
    assert!(!app.playing());
    assert!(
        !app.driver.tickers().is_animating(),
        "a finished splash still asks for frames"
    );
    app.tap();
    assert_eq!(app.taps.get(), 1, "a finished splash still takes taps");
}

#[test]
fn it_plays_in_full_once_the_launch_screen_has_cleared() {
    let cover = Duration::from_millis(400);
    let mut app = App::launch_after(cover, PHONE, false);
    assert!(!app.playing(), "it plays behind the system's launch screen");
    app.run(cover);
    assert!(app.playing());
    app.tap();
    assert_eq!(app.taps.get(), 0, "the tap reached the app underneath");
    let mut app = App::launch_after(cover, PHONE, false);
    app.run(cover + DURATION);
    assert!(!app.driver.tickers().is_animating());
    app.tap();
    assert_eq!(app.taps.get(), 1);
}

#[test]
fn a_slow_first_frame_does_not_use_it_up() {
    let mut app = App::launch(PHONE, false);
    app.now += Duration::from_secs(2);
    assert!(app.playing(), "the splash was over before it was seen");
}

#[test]
fn a_tap_ends_it_and_goes_no_further() {
    let mut app = App::launch(PHONE, false);
    app.tap();
    assert!(!app.playing());
    assert_eq!(app.taps.get(), 0, "the tap reached the app underneath");
    app.tap();
    assert_eq!(app.taps.get(), 1);
}

#[test]
fn any_key_ends_it() {
    let mut app = App::launch(PHONE, false);
    app.driver.handle_key(&KeyEvent::down(
        LogicalKey::Named(NamedKey::Escape),
        app.now,
    ));
    app.run(Duration::from_millis(20));
    assert!(!app.playing());
}

#[test]
fn reduced_motion_never_shows_it() {
    let app = App::launch(PHONE, true);
    assert_eq!(app.drawn.get(), 0);
}

#[test]
fn it_fits_every_window() {
    use vieww_render::overflow;
    for (w, h) in [
        (280.0, 560.0),
        (844.0, 390.0),
        (402.0, 874.0),
        (640.0, 200.0),
        (2560.0, 1440.0),
    ] {
        overflow::forget_reported();
        App::launch(Size::new(w, h), false).run(DURATION);
        assert_eq!(overflow::reported(), 0, "the splash overflows at {w}x{h}");
    }
}
