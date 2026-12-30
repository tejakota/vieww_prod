//! The eight screens render headless, none overflows, none is blank; they
//! fit any phone on any tier; and the gestures go where the finger sends
//! them — a sideways drag turns a page everywhere except on the map, where
//! it moves the map.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use vieww::foundation::{Offset, PointerEvent, PointerId, QualityProfile, Size};
use vieww::FrameDriver;
use vieww_paint::native::NativeRenderer;

use travelnn::cal::Day;
use travelnn::{mount, Motion, Screen, PAPER, SURFACE, TABS};

/// The day the tests run on: the Sunday after Christmas, 2026.
fn today() -> Day {
    Day::ymd(2026, 12, 27).unwrap()
}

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
        while self.driver.is_animating() && frames < 600 {
            self.frame();
            frames += 1;
        }
        assert!(frames < 600, "never came to rest");
        frames
    }

    fn run(&mut self, frames: u32) {
        for _ in 0..frames {
            self.frame();
        }
    }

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
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (pixels, _) = renderer
            .render_to_pixels(self.driver.scene(), size.width as u32, size.height as u32, PAPER)
            .expect("renders");
        let bg = [PAPER.r, PAPER.g, PAPER.b];
        pixels.data().chunks(4).filter(|p| p[..3] != bg).count()
    }
}

/// A first launch with a trip kept, so the Trip screen has one to show.
fn with_a_trip(rig: &mut Rig, motion: Motion) -> std::rc::Rc<travelnn::App> {
    let app = mount(&mut rig.driver, motion, today());
    let windows = app.windows();
    let trip = app.draft(&windows[0]);
    let index = app.keep(trip, Some(&windows[0]));
    app.open_trip.set(index);
    app
}

#[test]
fn all_eight_screens_render_without_overflow_and_are_not_blank() {
    vieww_render::overflow::forget_reported();
    let mut renderer = NativeRenderer::new();
    let mut rig = Rig::new(SURFACE);
    let app = with_a_trip(&mut rig, Motion::Still);
    for screen in Screen::ALL {
        app.go(screen);
        rig.settle();
        let inked = rig.inked(&mut renderer);
        assert!(inked > 6_000, "{} is blank ({inked} px inked)", screen.name());
        assert_eq!(vieww_render::overflow::reported(), 0, "{} overflows its box", screen.name());
    }
}

/// A 4-inch SE, small and tall Androids, a foldable's cover, a tablet, and a
/// phone turned on its side.
#[test]
fn every_screen_fits_every_phone() {
    let sizes = [
        (320.0, 568.0), (360.0, 640.0), (360.0, 800.0), (412.0, 915.0), (430.0, 932.0), (280.0, 653.0),
        (768.0, 1024.0), (844.0, 390.0),
        // Laptops: 16:9 at three sizes, and a 16:10.
        (1280.0, 720.0), (1366.0, 768.0), (1920.0, 1080.0), (1440.0, 900.0),
    ];
    let mut renderer = NativeRenderer::new();
    for (w, h) in sizes {
        vieww_render::overflow::forget_reported();
        let mut rig = Rig::new(Size::new(w, h));
        let app = with_a_trip(&mut rig, Motion::Ambient);
        for screen in Screen::ALL {
            app.go(screen);
            rig.run(70);
            assert!(rig.inked(&mut renderer) > 3_000, "{} is blank at {w}x{h}", screen.name());
            assert_eq!(vieww_render::overflow::reported(), 0, "{} overflows at {w}x{h}", screen.name());
        }
    }
}

#[test]
fn every_screen_renders_on_every_tier() {
    let mut renderer = NativeRenderer::new();
    for quality in [QualityProfile::LOW, QualityProfile::MEDIUM, QualityProfile::HIGH] {
        vieww_render::overflow::forget_reported();
        let mut rig = Rig::new(SURFACE);
        rig.driver.set_quality(quality);
        let app = with_a_trip(&mut rig, Motion::gate(!quality.ambient_motion, false));
        for screen in Screen::ALL {
            app.go(screen);
            rig.run(70);
            assert!(rig.inked(&mut renderer) > 6_000, "{} on {}", screen.name(), quality.tier);
        }
        assert_eq!(vieww_render::overflow::reported(), 0, "overflow on {}", quality.tier);
    }
}

#[test]
fn a_still_screen_asks_for_no_frames() {
    let mut rig = Rig::new(SURFACE);
    let app = with_a_trip(&mut rig, Motion::Ambient);
    for screen in Screen::ALL {
        app.go(screen);
        rig.settle();
        assert!(!rig.driver.is_animating(), "{} never rests", screen.name());
    }
}

#[test]
fn a_swipe_turns_the_tabs_and_back_steps_home_then_out() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    rig.settle();
    rig.drag(Offset::new(330.0, 500.0), Offset::new(60.0, 510.0), 160);
    rig.settle();
    assert_eq!(app.screen.get(), TABS[1], "a swipe left is the next tab");
    rig.drag(Offset::new(60.0, 500.0), Offset::new(330.0, 510.0), 160);
    rig.settle();
    assert_eq!(app.screen.get(), TABS[0], "and a swipe right is the one before");

    app.go(Screen::Plan);
    app.go(Screen::Offline);
    rig.settle();
    assert_eq!(app.tab(), 2, "the tab under a pushed screen is remembered");
    assert!(app.back(), "back closes the pushed screen");
    rig.settle();
    assert_eq!(app.screen.get(), Screen::Plan);
    assert!(app.back(), "then goes home");
    assert_eq!(app.screen.get(), Screen::Home);
    assert!(!app.back(), "and at home, leaves the app");
}

#[test]
fn a_pushed_screen_is_swiped_back() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    app.go(Screen::Leaves);
    app.go(Screen::Import);
    rig.settle();
    rig.drag(Offset::new(30.0, 300.0), Offset::new(340.0, 310.0), 160);
    rig.settle();
    assert_eq!(app.screen.get(), Screen::Leaves);
}

#[test]
fn on_the_map_a_drag_moves_the_map_and_does_not_turn_the_page() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    app.go(Screen::Map);
    rig.settle();
    let before = app.map_view();
    let size = app.map_size();
    let under = before.to_place(Offset::new(200.0, 300.0), size);
    rig.drag(Offset::new(300.0, 420.0), Offset::new(120.0, 360.0), 200);
    rig.settle();
    assert_eq!(app.screen.get(), Screen::Map, "panning the map must not page");
    let after = app.map_view();
    assert_ne!(after.center, before.center, "the map did not move");
    let now = after.to_screen(under, size);
    // The finger went 180 left and 60 up; the first few pixels are the
    // slop that tells a drag from a tap.
    assert!((15.0..=60.0).contains(&now.dx) && (235.0..=262.0).contains(&now.dy), "the map did not follow the finger: {now:?}");
}

#[test]
fn the_map_coasts_after_a_fling_and_comes_to_rest() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Ambient, today());
    app.go(Screen::Map);
    rig.settle();
    rig.drag(Offset::new(300.0, 420.0), Offset::new(180.0, 400.0), 64);
    let let_go = app.map_view();
    let frames = rig.settle();
    assert_ne!(app.map_view().center, let_go.center, "it stopped dead");
    assert!(frames > 6, "a coast takes a moment");
    assert!(!rig.driver.is_animating());
}

/// What the phone farm measures is the map moving, and it ends at Home.
#[test]
fn a_farm_run_sends_the_map_travelling() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Ambient, today());
    rig.settle();
    app.show_for_measuring(true);
    rig.run(4);
    let early = app.map_view();
    rig.run(4);
    assert_eq!(app.screen.peek(), Screen::Map);
    assert!(app.map_view().zoom < early.zoom, "still on its way out");
    rig.settle();
    app.show_for_measuring(false);
    rig.settle();
    assert_eq!(app.screen.peek(), Screen::Home);
}

#[test]
fn tapping_a_place_on_the_map_picks_it_and_adds_it_to_a_trip() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    app.go(Screen::Map);
    rig.settle();
    let goa = travelnn::places::PLACES.iter().position(|p| p.name == "Goa").unwrap();
    let place = &travelnn::places::PLACES[goa];
    let size = app.map_size();
    let at = app.map_view().to_screen((place.lat, place.lon), size);
    assert_eq!(app.place_at(at), Some(goa));
    assert_eq!(app.place_at(Offset::new(4.0, 4.0)), None, "the sea is not a place");
    // The map sits under the status inset: find it by tapping where Goa is.
    let top = SURFACE.height - 62.0 - size.height;
    rig.tap(Offset::new(at.dx, at.dy + top));
    rig.settle();
    assert_eq!(app.spot.get(), Some(goa), "the tap picked Goa");
}

#[test]
fn tapping_a_working_day_takes_it_off_and_tapping_again_gives_it_back() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    let monday = Day::ymd(2027, 1, 25).unwrap();
    let before = app.peek(|s| s.me.left(2027));
    app.toggle_leave(monday);
    assert_eq!(app.peek(|s| s.me.left(2027)), before - 1);
    app.toggle_leave(Day::ymd(2027, 1, 26).unwrap());
    assert_eq!(app.peek(|s| s.me.left(2027)), before - 1, "Republic Day is off already");
    assert!(app.note.get().is_some(), "and it says so");
    app.toggle_leave(monday);
    assert_eq!(app.peek(|s| s.me.left(2027)), before);
    rig.settle();
}

#[test]
fn keeping_a_plan_books_its_leaves_and_opens_the_trip() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    app.budget.set(3);
    let windows = app.windows();
    let best = windows[0].clone();
    assert!(best.days() >= 9, "three leaves buy at least the Holi week: {best:?}");
    let trip = app.draft(&best);
    assert!(trip.spare_days() >= 0);
    let another = {
        app.shuffle();
        app.draft(&best)
    };
    assert_eq!((another.start, another.days), (trip.start, trip.days), "a shuffle keeps the days");
    let left = app.peek(|s| s.me.left(2027));
    let index = app.keep(trip.clone(), Some(&best));
    app.open(index);
    rig.settle();
    assert_eq!(app.screen.get(), Screen::Trip);
    assert_eq!(app.peek(|s| s.me.left(2027)), left - best.cost);
    assert_eq!(app.peek(|s| s.trips[index].clone()), trip);
    // Those days have a trip now: they are not offered again.
    for budget in [0, 3] {
        app.budget.set(budget);
        assert!(app.windows().iter().all(|w| w.end < trip.start || w.start > trip.end()));
    }
}

#[test]
fn a_friends_code_joins_the_crew_and_changes_what_suits_everyone() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    let mut asha = travelnn::leave::Almanac::india_2027("Asha", 1);
    asha.weekend = travelnn::leave::Weekend::Sun;
    let code = travelnn::share::free_code(&travelnn::leave::Friend::of(&asha, 2027));
    app.paste.set(vieww::TextEditingValue::new(&code));
    app.take_paste();
    assert_eq!(app.peek(|s| s.friends.len()), 1);
    assert!(app.note.get().unwrap().contains("Asha"));
    app.budget.set(3);
    let alone = app.windows();
    app.together.set(true);
    let together = app.windows();
    assert!(together.iter().all(|w| w.cost <= 1), "Asha has one leave: {together:?}");
    assert!(alone[0].days() > together[0].days(), "alone goes further");
    assert_eq!(app.draft(&together[0]).crew, vec!["Asha".to_owned()]);

    app.paste.set(vieww::TextEditingValue::new("TNF1.broken"));
    app.take_paste();
    assert_eq!(app.peek(|s| s.friends.len()), 1);
    rig.settle();
}

#[test]
fn nothing_downloads_until_a_tile_server_is_set() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    assert!(!app.download(7, travelnn::map::Detail::Overview));
    assert!(app.note.get().unwrap().contains("tile server"));
    app.set_tile_url("ftp://nope/{z}/{x}/{y}.png");
    assert_eq!(app.peek(|s| s.tile_url.clone()), None);
    app.set_tile_url("http://tiles.example/{z}/{x}/{y}.png");
    assert!(app.peek(|s| s.tile_url.is_some()));
    // Tests have no network client: it still does not start.
    assert!(!app.download(7, travelnn::map::Detail::Overview));
    assert!(app.peek(|s| s.packs.is_empty()));
    rig.settle();
}

/// On a laptop the map is beside every tab, so a plan and its map are read
/// together; the rail turns the tabs; and the map still follows the pointer.
#[test]
fn a_laptop_gets_the_rail_the_column_and_the_map_beside_it() {
    let size = Size::new(1366.0, 768.0);
    assert!(travelnn::is_wide(size) && travelnn::is_wide(Size::new(1920.0, 1080.0)));
    assert!(!travelnn::is_wide(SURFACE) && !travelnn::is_wide(Size::new(768.0, 1024.0)));
    assert!(!travelnn::is_wide(Size::new(844.0, 390.0)), "a phone on its side is still a phone");

    vieww_render::overflow::forget_reported();
    let mut rig = Rig::new(size);
    let app = mount(&mut rig.driver, Motion::Still, today());
    rig.settle();
    // The map has the room right of the rail and the column.
    let map = app.map_size();
    assert!(map.width > 700.0 && (map.height - 768.0).abs() < 1.0, "{map:?}");
    // The rail: the third item down is Plan.
    rig.tap(Offset::new(48.0, 64.0 + 68.0 * 2.0 + 34.0));
    rig.settle();
    assert_eq!(app.screen.get(), Screen::Plan);
    assert_eq!(app.map_size(), map, "the map stays where it was");
    // Beside the Plan tab the map frames the plan on offer: zoomed in from India.
    let framed = app.map_view();
    assert!(framed.zoom > 5.0, "the map did not frame the plan: {framed:?}");
    // A drag on the map pane moves the map and nothing else.
    rig.drag(Offset::new(1100.0, 400.0), Offset::new(900.0, 340.0), 200);
    rig.settle();
    assert_ne!(app.map_view().center, framed.center);
    assert_eq!(app.screen.get(), Screen::Plan);
    // On the Map tab the column steps aside.
    app.go(Screen::Map);
    rig.settle();
    assert!(app.map_size().width > 1200.0);
    // A pushed screen covers the column, not the map.
    app.go(Screen::Offline);
    rig.settle();
    assert_eq!(app.screen.get(), Screen::Offline);
    assert_eq!(vieww_render::overflow::reported(), 0);
}

/// The browser-drawn pages: the same screens as elements. Every screen is
/// there at a laptop's size and a phone's, with its text as text, its icons
/// as vector images, its buttons reachable, and the browser's own fields.
#[test]
fn the_browser_drawn_pages_are_real_elements() {
    for (size, wide) in [(Size::new(1366.0, 768.0), true), (SURFACE, false)] {
        for screen in Screen::ALL {
            let runtime = vieww::element::Runtime::new();
            let app = travelnn::build(&runtime, Motion::Still, today(), travelnn::store::Saved::fresh(), travelnn::Host::default());
            app.draw_with_browser(size);
            let windows = app.windows();
            let index = app.keep(app.draft(&windows[0]), Some(&windows[0]));
            app.open_trip.set(index);
            app.go(screen);
            let html = travelnn::dom::html(&app, runtime);
            let what = format!("{} at {}x{}", screen.name(), size.width, size.height);
            assert!(html.contains("position:fixed"), "{what}: no frame");
            assert!(html.contains("role=\"button\""), "{what}: nothing to press");
            assert!(html.contains("data:image/svg+xml"), "{what}: no icons");
            assert!(!html.contains("<canvas"), "{what}: the pages are not pixels");
            // The rail on a laptop, the tab bar on a phone.
            assert_eq!(html.contains("stays here"), wide, "{what}");
            assert_eq!(html.contains("class=\"tab on\""), !wide, "{what}");
            let title = match screen {
                Screen::Home => "travelnn",
                Screen::Leaves => "Leave calendar",
                Screen::Plan => "Plan a break",
                Screen::Map => "all India",
                Screen::Crew => "Plan with family and friends",
                Screen::Trip => "day by day",
                Screen::Offline => "Offline maps",
                Screen::Import => "Holiday list",
                Screen::History => "Travel history",
            };
            assert!(html.to_lowercase().contains(&title.to_lowercase()), "{what}: no “{title}”");
            if screen == Screen::Offline {
                assert!(html.contains("<input") && html.contains("data-field"), "{what}: no field");
            }
            if screen == Screen::Import {
                assert!(html.contains("<textarea"), "{what}: no field");
            }
        }
    }
}

/// A trip that is over moves from the home page to the history, with what
/// the trips add up to.
#[test]
fn a_trip_that_is_over_is_history() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    assert!(app.history().is_empty());
    // One last month, one to come.
    let went = travelnn::plan::auto_plan(0, Day::ymd(2026, 11, 20).unwrap(), 4, &[], 1);
    let ahead = travelnn::plan::auto_plan(0, Day::ymd(2027, 3, 20).unwrap(), 9, &[], 1);
    app.keep(went.clone(), None);
    app.keep(ahead, None);
    let past = app.history();
    assert_eq!(past.len(), 1);
    assert_eq!(past[0].1.stops, went.stops);
    let html = {
        let runtime = vieww::element::Runtime::new();
        let page = travelnn::build(&runtime, Motion::Still, today(), app.peek(Clone::clone), travelnn::Host::default());
        page.draw_with_browser(SURFACE);
        page.go(Screen::History);
        travelnn::dom::html(&page, runtime)
    };
    assert!(html.contains("Travel history") && html.contains("days away"), "the history page has its sums");
    assert!(html.contains(&went.stops.len().to_string()));
    app.go(Screen::History);
    rig.settle();
    assert_eq!(vieww_render::overflow::reported(), 0);
}

/// A tile server that answers every request, and remembers them.
#[derive(Default, Clone)]
struct AnyTile(Rc<RefCell<Vec<vieww::network::HttpRequest>>>);

impl vieww::network::HttpClient for AnyTile {
    fn send(&self, request: vieww::network::HttpRequest) -> vieww::foundation::task::Task<vieww::network::HttpResponse, vieww::network::NetError> {
        self.0.borrow_mut().push(request);
        vieww::foundation::task::Task::ready(vieww::network::HttpResponse::ok(vieww_image::codec::png::encode(2, 2, &[200, 180, 140, 255].repeat(4))))
    }
}

/// With a network client the map is OpenStreetMap's: the tiles in view are
/// fetched over https as the map is looked at, kept, credited, and not
/// asked for twice; and a region is not downloaded from OSM's own server.
#[test]
fn the_map_fetches_openstreetmap_tiles_as_it_is_looked_at() {
    let dir = std::env::temp_dir().join(format!("travelnn-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let client = AnyTile::default();
    let mut rig = Rig::new(SURFACE);
    let host = travelnn::Host { dir: Some(dir.clone()), client: Some(Rc::new(client.clone())), ..travelnn::Host::default() };
    let app = travelnn::build(rig.driver.elements().runtime(), Motion::Still, today(), travelnn::store::Saved::fresh(), host);
    let app = travelnn::attach(&mut rig.driver, app);
    assert_eq!(app.live_tiles().as_deref(), Some(travelnn::OSM_TILES));
    app.go(Screen::Map);
    rig.settle();
    let asked = client.0.borrow().clone();
    assert!(asked.len() >= 4, "only {} tiles asked for", asked.len());
    for request in &asked {
        assert_eq!(request.url.scheme(), vieww::network::Scheme::Https);
        assert_eq!(request.url.host(), "tile.openstreetmap.org");
        assert!(request.header_value("User-Agent").is_some_and(|agent| agent.starts_with("travelnn/")), "OSM asks an app to name itself");
    }
    let mut paths: Vec<String> = asked.iter().map(|r| r.url.path().clone()).collect();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), asked.len(), "a tile was asked for twice");
    // They are on the phone now: looking again asks for nothing.
    assert!(dir.join("tiles").exists() || std::fs::read_dir(&dir).is_ok_and(|d| d.count() > 0));
    app.go(Screen::Home);
    rig.settle();
    app.go(Screen::Map);
    rig.settle();
    assert_eq!(client.0.borrow().len(), asked.len(), "kept tiles were fetched again");
    // Closer in is a new set of tiles, and those are fetched.
    app.zoom(Offset::new(200.0, 400.0), 4.0);
    rig.settle();
    assert!(client.0.borrow().len() > asked.len(), "zooming in fetched nothing");
    // OSM's own server is for looking, not for taking a region away.
    assert!(!app.download(7, travelnn::map::Detail::Overview));
    assert!(app.note.get().unwrap().contains("OpenStreetMap"));
    let _ = std::fs::remove_dir_all(&dir);
}

impl Rig {
    /// Two fingers along a line through `middle`: the first lands, drifts by
    /// `drift` as fingers do, then the second lands and they move from
    /// `from` apart to `to` apart.
    fn pinch(&mut self, middle: Offset, drift: f32, from: f32, to: f32) {
        let (a, b) = (PointerId(1), PointerId(2));
        let at = |d: f32| (Offset::new(middle.dx - d / 2.0, middle.dy), Offset::new(middle.dx + d / 2.0, middle.dy));
        let (mut one, mut two) = at(from);
        let landed = Offset::new(one.dx, one.dy + drift);
        self.driver.handle_pointer(&PointerEvent::down(a, landed, self.now).with_kind(vieww::foundation::PointerDeviceKind::Touch));
        self.now += Duration::from_millis(30);
        self.driver.handle_pointer(&PointerEvent::moved(a, landed, one, self.now).with_kind(vieww::foundation::PointerDeviceKind::Touch));
        self.driver.draw_frame_at(self.now);
        self.driver.handle_pointer(&PointerEvent::down(b, two, self.now).with_kind(vieww::foundation::PointerDeviceKind::Touch));
        for step in 1..=20_u8 {
            let (x, y) = at(from + (to - from) * f32::from(step) / 20.0);
            self.now += Duration::from_millis(16);
            self.driver.handle_pointer(&PointerEvent::moved(a, one, x, self.now).with_kind(vieww::foundation::PointerDeviceKind::Touch));
            self.driver.handle_pointer(&PointerEvent::moved(b, two, y, self.now).with_kind(vieww::foundation::PointerDeviceKind::Touch));
            self.driver.draw_frame_at(self.now);
            (one, two) = (x, y);
        }
        self.driver.handle_pointer(&PointerEvent::up(b, two, self.now).with_kind(vieww::foundation::PointerDeviceKind::Touch));
        self.driver.handle_pointer(&PointerEvent::up(a, one, self.now).with_kind(vieww::foundation::PointerDeviceKind::Touch));
    }
}

/// Spreading two fingers zooms in by as much as they spread, about the
/// point between them; closing them zooms out by the same.
#[test]
fn two_fingers_zoom_the_map() {
    for drift in [0.0, 40.0] {
        let mut rig = Rig::new(SURFACE);
        let app = mount(&mut rig.driver, Motion::Still, today());
        app.go(Screen::Map);
        rig.settle();
        let before = app.view.peek();
        rig.pinch(Offset::new(200.0, 400.0), drift, 80.0, 320.0);
        rig.settle();
        let spread = app.view.peek();
        assert!((spread.zoom - before.zoom - 2.0).abs() < 0.15, "drift {drift}: spread fourfold went {} to {}", before.zoom, spread.zoom);
        rig.pinch(Offset::new(200.0, 400.0), drift, 320.0, 80.0);
        rig.settle();
        let closed = app.view.peek();
        assert!((closed.zoom - before.zoom).abs() < 0.2, "drift {drift}: closing went {} to {}", spread.zoom, closed.zoom);
    }
}

/// The wheel rolled away, and two fingers spreading on a trackpad, zoom in;
/// the other way zooms out. (`delta.dy` is positive for both of the first.)
#[test]
fn the_wheel_and_the_trackpad_zoom_the_way_the_fingers_go() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    app.go(Screen::Map);
    rig.settle();
    let before = app.view.peek().zoom;
    let mut roll = |dy: f32| {
        rig.driver.handle_scroll(&vieww::foundation::ScrollEvent::new(Offset::new(200.0, 400.0), Offset::new(0.0, dy), rig.now));
        rig.settle();
        app.view.peek().zoom
    };
    let nearer = roll(160.0);
    assert!((nearer - before - 1.0).abs() < 0.05, "away: {before} to {nearer}");
    let farther = roll(-160.0);
    assert!((farther - before).abs() < 0.05, "back: {nearer} to {farther}");
}

/// A company's PDF, chosen on the Plan tab: read, shown, and only then used —
/// in place of the list that was there, so the breaks are the real ones.
#[test]
fn a_holiday_file_is_shown_before_it_is_used() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    app.go(Screen::Plan);
    rig.settle();
    let before = app.peek(|s| s.me.holidays.clone());
    let read = |name: &str| std::fs::read(format!("{}/tests/files/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();

    app.take_file("Holidays 2027.pdf", &read("chrome.pdf"));
    rig.settle();
    assert_eq!(app.screen.peek(), Screen::Import);
    assert_eq!(app.found.peek().unwrap().holidays.len(), 10);
    assert_eq!(app.peek(|s| s.me.holidays.clone()), before, "nothing has changed yet");
    app.drop_found(Day::ymd(2027, 1, 15).unwrap());
    app.use_found(true);
    rig.settle();
    assert_eq!(app.screen.peek(), Screen::Plan);
    let now = app.peek(|s| s.me.holidays.clone());
    assert_eq!(now.len(), 9 + before.keys().filter(|d| d.year() != 2027).count(), "the file's own, less the one left out");
    assert_eq!(now.get(&Day::ymd(2027, 3, 22).unwrap()).map(String::as_str), Some("Holi"));
    // The breaks say when each holiday is.
    assert!(app.windows().iter().any(|w| w.holidays.contains(&(Day::ymd(2027, 3, 22).unwrap(), "Holi".to_owned()))));

    // A file with nothing in it for us says so, and changes nothing.
    app.take_file("photo.pdf", &read("scan.pdf"));
    rig.settle();
    assert!(app.found.peek().is_none());
    assert!(app.note.get().unwrap().contains("picture"));
    assert_eq!(app.peek(|s| s.me.holidays.clone()), now);
}

/// Planning asks when and then where, one break at a time: a swipe or an
/// arrow brings the next.
#[test]
fn breaks_come_one_at_a_time() {
    let mut rig = Rig::new(SURFACE);
    let app = mount(&mut rig.driver, Motion::Still, today());
    app.go(Screen::Plan);
    rig.settle();
    assert_eq!((app.step.peek(), app.picked.peek()), (0, 0));
    rig.drag(Offset::new(300.0, 260.0), Offset::new(80.0, 262.0), 120);
    rig.settle();
    assert_eq!((app.screen.peek(), app.picked.peek()), (Screen::Plan, 1), "a swipe on the card is the next break, not the next tab");
    app.flick(-1);
    app.flick(-1);
    assert_eq!(app.picked.peek(), 0, "it stops at the first");
    app.step.set(1);
    rig.settle();
    let window = app.windows()[0].clone();
    app.keep(app.draft(&window), Some(&window));
    assert_eq!(app.step.peek(), 0, "the next plan starts from the top");
}
