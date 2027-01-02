//! All eight apps in one install, for testing.
//!
//! The home screen lists them; tapping one opens the real app — its own
//! `hosted::open`, on this program's window — and the small handle at the
//! left edge, or Back when the app has nowhere left to go, returns home.
//! The app is closed then, not hidden: opening it again is a fresh start.
//!
//! On a device farm nothing is tapped. Firebase launches the bundle once per
//! scenario, and [`APPS`] decides which app each one opens (`farm.rs`).

pub mod home;
pub mod splash;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use vieww::element::Runtime;
use vieww::ScrollController;
use vieww::foundation::task::FrameWaker;
use vieww::prelude::*;
use vieww_platform_winit::hosted::{Host, Hosted};

type Open = fn(&mut FrameDriver, Host) -> Box<dyn Hosted>;

/// One app in the bundle.
#[derive(Clone, Copy)]
pub struct Entry {
    /// Its project's name: its data folder, and its name in farm reports.
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub color: Color,
    pub open: Open,
}

#[cfg(target_os = "android")]
use vavlt_android as vavlt;
#[cfg(not(target_os = "android"))]
use vavlt_ios as vavlt;

/// The apps, in the home screen's order and the farm's.
pub const APPS: [Entry; 8] = [
    Entry {
        id: "snapsearch",
        name: "SnapSearch",
        about: "Find a photo by describing it",
        color: Color::rgb(0x9B, 0x8C, 0xFF),
        open: snapsearch::hosted::open,
    },
    Entry {
        id: "upxcale",
        name: "upxcale",
        about: "Enlarge photos and compare",
        color: Color::rgb(0x5F, 0xB0, 0xFF),
        open: upxcale::hosted::open,
    },
    Entry {
        id: "soma",
        name: "Soma",
        about: "Ask the body a health question",
        color: Color::rgb(0x5E, 0xD3, 0xB8),
        open: soma::hosted::open,
    },
    Entry {
        id: "three",
        name: "3",
        about: "A feed of posts in real 3D",
        color: Color::rgb(0xFF, 0xA3, 0x66),
        open: three_app::hosted::open,
    },
    Entry {
        id: "twin",
        name: "twin",
        about: "A pixel twin in a shared world",
        color: Color::rgb(0x8F, 0xE3, 0x88),
        open: twin::hosted::open,
    },
    Entry {
        id: "vavlt",
        name: "vavlt",
        about: "Shrink photos without losing them",
        color: Color::rgb(0xF2, 0x7D, 0x9B),
        open: vavlt::hosted::open,
    },
    Entry {
        id: "u",
        name: "U",
        about: "Think a decision through, offline",
        color: Color::rgb(0x7C, 0xC4, 0xFF),
        open: u::hosted::open,
    },
    Entry {
        id: "travelnn",
        name: "travelnn",
        about: "Trips from the leave you have",
        color: Color::rgb(0xF2, 0xC1, 0x4E),
        open: travelnn::hosted::open,
    },
];

/// The bundle: which app is open, and the way in and out.
pub struct Bundle {
    /// Where the platform lets this program keep files; an app gets its own
    /// folder inside.
    dir: PathBuf,
    waker: Arc<dyn FrameWaker>,
    #[cfg(target_os = "android")]
    android: vieww_platform_winit::AndroidApp,
    open: RefCell<Option<(usize, Box<dyn Hosted>)>>,
    /// What the next frame should do: a tap happens inside the tree that
    /// opening or closing an app replaces, so it only leaves a note.
    next: Rc<Cell<Option<Go>>>,
    /// Apps opened since launch, for the ticks on the home screen.
    tried: Signal<Vec<usize>>,
    scroll: ScrollController,
    /// Where down the edge the handle sits, as a share of the height.
    handle: Signal<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Go {
    Home,
    App(usize),
}

impl std::fmt::Debug for Bundle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bundle").field("open", &self.open()).finish_non_exhaustive()
    }
}

impl Bundle {
    #[must_use]
    pub fn new(
        runtime: &Runtime,
        dir: PathBuf,
        waker: Arc<dyn FrameWaker>,
        #[cfg(target_os = "android")] android: vieww_platform_winit::AndroidApp,
    ) -> Rc<Self> {
        Rc::new(Self {
            dir,
            waker,
            #[cfg(target_os = "android")]
            android,
            open: RefCell::new(None),
            next: Rc::new(Cell::new(None)),
            tried: runtime.signal(Vec::new()),
            scroll: ScrollController::new(runtime, ScrollPhysics::android()),
            handle: runtime.signal(0.5),
        })
    }

    /// The app that is open, by its place in [`APPS`].
    #[must_use]
    pub fn open(&self) -> Option<usize> {
        self.open.borrow().as_ref().map(|(index, _)| *index)
    }

    /// Open an app on the next frame.
    pub fn go(&self, index: usize) {
        self.next.set(Some(Go::App(index)));
        self.waker.wake();
    }

    /// Close whatever is open and show the home screen, on the next frame.
    pub fn go_home(&self) {
        self.next.set(Some(Go::Home));
        self.waker.wake();
    }

    /// Before every frame: a pending switch, then the open app's own work.
    pub fn frame(&self, driver: &mut FrameDriver) {
        match self.next.take() {
            Some(Go::Home) => self.show_home(driver),
            Some(Go::App(index)) => self.show(driver, index, true),
            None => {}
        }
        if let Some((_, app)) = self.open.borrow_mut().as_mut() {
            app.frame(driver);
        }
    }

    /// Back: the app's own first, then home, then out.
    pub fn back(&self) -> bool {
        let inside = match self.open.borrow_mut().as_mut() {
            Some((_, app)) => app.back(),
            None => return false,
        };
        if !inside {
            self.go_home();
        }
        true
    }

    /// The farm's sheet phase, passed to the open app.
    pub fn sheet(&self, open: bool) {
        if let Some((_, app)) = self.open.borrow_mut().as_mut() {
            app.sheet(open);
        }
    }

    /// The `step`th page change of the open app ([`Hosted::visit`]).
    pub fn visit(&self, step: usize) -> Option<&'static str> {
        self.open.borrow_mut().as_mut().and_then(|(_, app)| app.visit(step))
    }

    /// Take down whatever is on screen, entirely: its tree, its state, its
    /// animations, and the fonts and theme it brought.
    fn clear(&self, driver: &mut FrameDriver) {
        driver.set_around(None);
        driver.remount(Container::new().color(home::GROUND));
        let was = self.open.borrow_mut().take();
        let had_app = was.is_some();
        drop(was);
        driver.tickers().clear();
        driver.set_theme(ThemeData::dark());
        if had_app {
            let waker = self.waker.clone();
            driver.use_system_fonts_in_background(move || waker.wake());
        }
    }

    pub fn show_home(&self, driver: &mut FrameDriver) {
        self.clear(driver);
        self.scroll.attach(driver.tickers());
        driver.set_root(home::screen(self));
    }

    /// The home screen as a person launches the bundle: under the splash.
    /// Opening an app takes the splash's wrapper away for good.
    pub fn launch(&self, driver: &mut FrameDriver) {
        self.clear(driver);
        self.scroll.attach(driver.tickers());
        let splash = splash::splash()
            .after(vieww_platform_winit::launch_screen_cover())
            .around(driver.elements().runtime());
        driver.set_around(Some(splash));
        driver.remount(home::screen(self));
    }

    /// Open an app now. `handle` is the way home; a farm run, which measures
    /// the app alone, goes without.
    pub fn show(&self, driver: &mut FrameDriver, index: usize, handle: bool) {
        let entry = APPS[index];
        self.clear(driver);
        self.tried.update(|tried| {
            if !tried.contains(&index) {
                tried.push(index);
            }
        });
        if handle {
            driver.set_around(Some(home::with_handle(self)));
        }
        let dir = self.dir.join(entry.id);
        if let Err(error) = std::fs::create_dir_all(&dir) {
            eprintln!("bundle: could not create {}: {error}", dir.display());
        }
        let app = (entry.open)(
            driver,
            Host {
                waker: self.waker.clone(),
                dir,
                unattended: !handle,
                #[cfg(target_os = "android")]
                android: self.android.clone(),
            },
        );
        *self.open.borrow_mut() = Some((index, app));
    }
}

type Slot = Rc<RefCell<Option<Rc<Bundle>>>>;

/// The window, and the slot the bundle lands in once it exists.
fn configure() -> (vieww_platform_winit::App, Slot) {
    let slot = Slot::default();
    let (for_back, for_frame) = (slot.clone(), slot.clone());
    let app = vieww_platform_winit::App::new()
        .title("vieww apps")
        .size(Size::new(412.0, 892.0))
        .background(home::GROUND)
        .theme(ThemeData::dark())
        .on_back(move |_| {
            let bundle = for_back.borrow().clone();
            bundle.is_some_and(|b| b.back())
        })
        .before_frame(move |driver| {
            let bundle = for_frame.borrow().clone();
            if let Some(bundle) = bundle {
                bundle.frame(driver);
            }
        });
    (app, slot)
}

/// Start on iOS or a desktop.
#[cfg(not(target_os = "android"))]
pub fn run() {
    #[cfg(target_os = "ios")]
    vieww_ui_kit::sense::set_haptics(Rc::new(vieww_platform_winit::mobile_services::IosServices));
    let (app, slot) = configure();
    let waker = Arc::new(app.waker());
    let result = app.run(move |driver| {
        let dir = vieww_platform_winit::storage::data_dir().join("vieww-bundle");
        let bundle = Bundle::new(driver.elements().runtime(), dir, waker);
        bundle.launch(driver);
        *slot.borrow_mut() = Some(bundle);
    });
    match result {
        Ok(report) => println!("{report}"),
        Err(error) => eprintln!("the bundle failed to start: {error}"),
    }
}

/// Nothing starts here on Android; the activity calls `android_main`.
#[cfg(target_os = "android")]
pub fn run() {}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(android: vieww_platform_winit::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info));
    // Two Test Lab runs on a Galaxy S23 Ultra (53185395541 and 53247784814,
    // 2027-01-01) each had one launch whose process started and then said
    // nothing at all, not even the farm's first line, until the phone's 45
    // minutes ran out. These four lines say how far such a launch got, and
    // one that has not got through them in 20 s ends, so the launches after
    // it are not lost with it.
    static THROUGH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(20));
        if !THROUGH.load(std::sync::atomic::Ordering::Acquire) {
            log::error!("vieww bundle: start-up did not finish in 20 s; ending the process");
            std::process::exit(3);
        }
    });
    log::info!("vieww bundle: start-up 1 of 4, main is running");
    vieww_ui_kit::sense::set_haptics(Rc::new(
        vieww_platform_winit::mobile_services::AndroidServices::new(&android),
    ));
    log::info!("vieww bundle: start-up 2 of 4, the phone's services answered");
    let (app, slot) = configure();
    log::info!("vieww bundle: start-up 3 of 4, the apps are set up");
    let waker = Arc::new(app.waker());
    let names = APPS.map(|app| app.id);
    let launch = vieww_platform_winit::farm::Farm::from_launch_among(&android, &names);
    THROUGH.store(true, std::sync::atomic::Ordering::Release);
    log::info!("vieww bundle: start-up 4 of 4, the launch was read");
    let (app, first) = match launch {
        Some((index, farm)) => {
            let slot = slot.clone();
            let farm = farm.sheet(move |open| {
                if let Some(bundle) = slot.borrow().as_ref() {
                    bundle.sheet(open);
                }
            });
            // Each app measures the phone for itself: what a photo grid
            // costs says nothing about a list.
            (farm.install(app.calibration_scope(names[index])), Some(index))
        }
        // Not a farm run: let the framework measure this phone and choose
        // the CPU or the GPU rasteriser (`App::auto_rasterizer`). Nothing
        // asked for the GPU before, so every phone drew on the CPU; on a
        // Galaxy A06 that was 15 frames a second where the GPU path held 40
        // (soma at rest, 2026-12-26). A farm run keeps the path its scenario
        // names.
        None => (app.auto_rasterizer(), None),
    };
    let dir = android.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
    let for_bundle = android.clone();
    let result = app.run_android(android, move |driver| {
        let bundle = Bundle::new(driver.elements().runtime(), dir, waker, for_bundle);
        match first {
            Some(index) => bundle.show(driver, index, false),
            None => bundle.launch(driver),
        }
        *slot.borrow_mut() = Some(bundle);
    });
    if let Err(error) = result {
        log::error!("the bundle failed to start: {error}");
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use std::time::Duration;

    use vieww::foundation::task::NoWaker;
    use vieww::foundation::{Offset, PointerEvent, PointerId};

    use super::*;

    struct Phone {
        driver: FrameDriver,
        bundle: Rc<Bundle>,
        now: Duration,
    }

    impl Phone {
        fn new(name: &str) -> Self {
            Self::sized(name, 390.0, 844.0)
        }

        fn sized(name: &str, w: f32, h: f32) -> Self {
            // travelnn asks its server whether it is there; a test does not.
            std::env::set_var("TRAVELNN_SERVER", "off");
            let dir = std::env::temp_dir().join(format!("vieww-bundle-{name}-{}", std::process::id()));
            let mut driver = FrameDriver::new(Size::new(w, h));
            let bundle = Bundle::new(driver.elements().runtime(), dir, Arc::new(NoWaker));
            bundle.show_home(&mut driver);
            let mut phone = Self { driver, bundle, now: Duration::ZERO };
            phone.frames(3);
            phone
        }

        fn frames(&mut self, n: u32) {
            for _ in 0..n {
                self.now += Duration::from_millis(16);
                self.bundle.frame(&mut self.driver);
                self.driver.draw_frame_at(self.now);
            }
        }

        fn tap(&mut self, x: f32, y: f32) {
            let at = Offset::new(x, y);
            self.driver.handle_pointer(&PointerEvent::down(PointerId(1), at, self.now));
            self.frames(2);
            self.driver.handle_pointer(&PointerEvent::up(PointerId(1), at, self.now));
            self.frames(3);
        }
    }

    impl Drop for Phone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.bundle.dir);
        }
    }

    #[test]
    fn every_app_opens_runs_and_closes_twice() {
        let mut phone = Phone::new("all");
        for round in 0..2 {
            for (index, app) in APPS.iter().enumerate() {
                phone.bundle.go(index);
                phone.frames(20);
                assert_eq!(phone.bundle.open(), Some(index), "{} did not open, round {round}", app.id);
                assert!(!phone.driver.scene().is_empty(), "{} drew nothing", app.id);
                phone.bundle.sheet(true);
                phone.frames(10);
                phone.bundle.sheet(false);
                phone.frames(10);
                phone.bundle.go_home();
                phone.frames(3);
                assert_eq!(phone.bundle.open(), None, "{} did not close", app.id);
            }
        }
        assert_eq!(phone.bundle.tried.peek().len(), APPS.len());
    }

    #[test]
    fn the_splash_plays_once_and_then_the_list_works() {
        let mut phone = Phone::new("splash");
        phone.bundle.launch(&mut phone.driver);
        phone.frames(3);
        // A tap ends the splash and opens nothing under it.
        phone.tap(195.0, 190.0);
        assert_eq!(phone.bundle.open(), None, "a tap went through the splash");
        phone.tap(195.0, 190.0);
        assert!(phone.bundle.open().is_some(), "the list does not answer after the splash");
        phone.bundle.go_home();
        phone.frames(3);
        phone.tap(195.0, 190.0);
        assert!(phone.bundle.open().is_some(), "the splash came back with the home screen");
    }

    #[test]
    fn a_tap_opens_an_app_and_the_handle_brings_you_home() {
        let mut phone = Phone::new("tap");
        phone.tap(195.0, 190.0);
        let opened = phone.bundle.open();
        assert!(opened.is_some(), "a tap on the list opened nothing");
        phone.frames(20);
        // The handle: the left edge, just under half way down.
        phone.tap(5.0, 844.0 * 0.5 + 30.0);
        assert_eq!(phone.bundle.open(), None, "the handle did not go home");
    }

    #[test]
    fn back_leaves_the_app_and_then_the_bundle() {
        let mut phone = Phone::new("back");
        for index in 0..APPS.len() {
            phone.bundle.go(index);
            phone.frames(10);
            // An app may have somewhere of its own to go back to first.
            for _ in 0..4 {
                if phone.bundle.open().is_none() {
                    break;
                }
                assert!(phone.bundle.back());
                phone.frames(40);
            }
            assert_eq!(phone.bundle.open(), None, "Back never left {}", APPS[index].id);
        }
        assert!(!phone.bundle.back(), "Back on the home screen leaves the bundle");
    }

    /// Every text box an app shows on its first screen or its sheet, on a
    /// phone with three buttons and a keyboard over them: it is above the
    /// keyboard, whatever the app does or does not do about one.
    #[test]
    fn a_text_box_is_never_under_the_keyboard() {
        use vieww::foundation::{EdgeInsets, ViewMetrics};
        let keyboard = 330.0;
        let mut phone = Phone::new("typing");
        let bars = EdgeInsets::only(0.0, 29.0, 0.0, 47.0);
        let height = phone.driver.surface().height();
        let mut seen = std::collections::BTreeMap::new();
        for (index, app) in APPS.iter().enumerate() {
            phone.bundle.go(index);
            phone.frames(30);
            for sheet in [false, true] {
                phone.bundle.sheet(sheet);
                phone.frames(40);
                if app.id == "u" && !sheet {
                    // Its boxes are behind "New decision".
                    phone.frames(400);
                    phone.tap(195.0, 532.0);
                    phone.frames(90);
                }
                let boxes: Vec<_> = {
                    let tree = phone.driver.renders();
                    tree.ids()
                        .into_iter()
                        .filter(|&id| tree.object(id).is_some_and(|o| o.accepts_text()))
                        // Where a finger can reach it: a closed drawer's is not.
                        .filter(|&id| {
                            let r = tree.global_bounds(id);
                            let middle = Offset::new((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
                            tree.hit_test(middle).bubble().any(|entry| entry.id == id)
                        })
                        .collect()
                };
                for id in boxes {
                    let metrics = phone.driver.view_metrics();
                    phone.driver.set_focus(Some(id));
                    phone.driver.set_view_metrics(ViewMetrics {
                        safe_area: bars,
                        view_insets: EdgeInsets::only(0.0, 0.0, 0.0, keyboard),
                        ..metrics
                    });
                    phone.frames(40);
                    if let Some(caret) = phone.driver.ime_cursor_area() {
                        assert!(
                            caret.top >= 0.0 && caret.bottom <= height - keyboard,
                            "{} (sheet {sheet}): typing at {caret:?}, the keyboard starts at {}",
                            app.id,
                            height - keyboard
                        );
                        *seen.entry(app.id).or_insert(0) += 1;
                    }
                    phone.driver.set_focus(None);
                    phone.driver.set_view_metrics(ViewMetrics { safe_area: bars, view_insets: EdgeInsets::ZERO, ..metrics });
                    phone.frames(10);
                }
            }
            phone.bundle.go_home();
            phone.frames(3);
        }
        println!("text boxes checked: {seen:?}");
        for app in ["soma", "u"] {
            assert!(seen.contains_key(app), "{app} showed no text box: {seen:?}");
        }
    }

    /// The caret blinks in every app, whatever the bundle or the app did to
    /// the driver's animations on the way in.
    #[test]
    fn the_caret_blinks_in_every_app() {
        let mut phone = Phone::new("blink");
        phone.driver.set_caret_blink(true);
        let mut turns = std::collections::BTreeMap::new();
        for id in ["snapsearch", "soma"] {
            let index = APPS.iter().position(|app| app.id == id).expect("in the bundle");
            phone.bundle.go(index);
            phone.frames(60);
            let field = {
                let tree = phone.driver.renders();
                tree.ids().into_iter().find(|&id| tree.object(id).is_some_and(|o| o.accepts_text()))
            };
            phone.driver.set_focus(Some(field.expect("a text box")));
            phone.frames(30);
            let mut before = phone.driver.scene().commands().len();
            for _ in 0..250 {
                phone.frames(1);
                let now = phone.driver.scene().commands().len();
                *turns.entry(id).or_insert(0) += i32::from(now != before);
                before = now;
            }
            phone.driver.set_focus(None);
            phone.bundle.go_home();
            phone.frames(3);
        }
        // Four seconds, twice a second.
        assert!(turns.values().all(|n| (7..=9).contains(n)), "{turns:?}");
    }

    /// Every page change of every app, at a phone's pixel count, is drawn
    /// by the GPU in every frame of it. A frame the planner cannot express is
    /// the CPU's, all of it: on a Galaxy S23 Ultra upxcale's picker came up
    /// at 62 frames a second for that (2026-12-30), and SnapSearch closed a
    /// photo through fifteen such frames.
    #[test]
    fn no_page_change_is_left_to_the_cpu() {
        let (width, height, ratio) = (1080.0_f32, 2316.0_f32, 2.8125_f32);
        let mut walked = 0;
        for (index, app) in APPS.iter().enumerate() {
            let mut phone = Phone::sized(&format!("pages-{}", app.id), width / ratio, height / ratio);
            phone.bundle.go(index);
            phone.frames(2);
            // As the window tells it on a phone: its pixels, and the bars.
            let size = Size::new(width / ratio, height / ratio);
            let safe_area = EdgeInsets::only(0.0, 28.0, 0.0, 48.0);
            phone.driver.set_view_metrics(ViewMetrics { size, device_pixel_ratio: ratio, safe_area, ..ViewMetrics::default() });
            phone.frames(120);
            let mut planner = vieww_gpu::scene::Planner::new();
            for step in 0.. {
                let Some(name) = phone.bundle.visit(step) else { break };
                walked += 1;
                for frame in 0..60 {
                    // A 120 Hz panel's frames.
                    phone.now += Duration::from_millis(8);
                    phone.bundle.frame(&mut phone.driver);
                    phone.driver.draw_frame_at(phone.now);
                    if phone.driver.damage().is_clean() {
                        continue;
                    }
                    let plan = planner.plan(&phone.driver.scene().scaled(ratio), width, height);
                    assert!(
                        plan.is_complete(),
                        "{} to {name} (step {step}), frame {frame}: the GPU could not draw {:?}",
                        app.id,
                        plan.unsupported
                    );
                }
            }
        }
        assert!(walked >= 40, "every app has pages to walk: {walked}");
    }

    #[test]
    fn an_app_left_behind_costs_nothing() {
        let mut phone = Phone::new("quiet");
        for index in 0..APPS.len() {
            phone.bundle.go(index);
            phone.frames(20);
            phone.bundle.go_home();
            phone.frames(60);
            assert!(!phone.driver.tickers().is_animating(), "{} still animates after it closed", APPS[index].id);
        }
    }

    #[test]
    fn the_home_screen_fits_every_phone() {
        use vieww::render::overflow;
        for (w, h) in [(280.0, 560.0), (320.0, 568.0), (390.0, 844.0), (844.0, 390.0), (768.0, 1024.0)] {
            overflow::forget_reported();
            let mut phone = Phone::sized("fits", w, h);
            phone.bundle.tried.set((0..APPS.len()).collect());
            phone.frames(3);
            assert_eq!(overflow::reported(), 0, "the list overflows at {w}x{h}");
        }
    }

    /// The farm job reads the order from ci.toml; a scenario must open the
    /// app the report will name.
    #[test]
    fn the_farms_list_is_this_list() {
        let ids: Vec<String> = APPS.iter().map(|app| format!("\"{}\"", app.id)).collect();
        let line = format!("apps = [{}]", ids.join(", "));
        assert!(include_str!("../ci.toml").contains(&line), "ci.toml should say: {line}");
    }
}
