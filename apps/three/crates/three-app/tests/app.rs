//! The app, driven headless: it fits any phone, its gestures go where the
//! finger sends them, and it stops asking for frames when nothing moves.

use std::path::PathBuf;
use std::time::Duration;

use three_app::shell;
use three_app::state::{surface, Screen, Surface, Tab, Ui};
use three_core::{
    CaptureMode, DepthSource, HomeView, Moment, Provenance, RgbImage, TexturedMesh, Vec3,
};
use vieww::foundation::capability::{MotionReading, Sensor, Vector3};
use vieww::foundation::{Accessibility, Offset, PointerEvent, PointerId, QualityProfile, Size};
use vieww::FrameDriver;

/// A capture small enough to make in a test: a textured tetrahedron that
/// says it was seen from every side.
fn capture(shade: u8) -> Vec<u8> {
    let p = [
        [0.0, 0.0, 0.0],
        [0.3, 0.0, 0.0],
        [0.0, 0.3, 0.0],
        [0.0, 0.0, 0.3],
    ];
    let tris = [[0usize, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    let mut mesh = TexturedMesh {
        positions: vec![],
        normals: vec![],
        uvs: vec![],
        indices: vec![],
        atlas: RgbImage::filled(64, 64, [shade, 80, 200]),
    };
    for (ti, t) in tris.iter().enumerate() {
        for (k, &v) in t.iter().enumerate() {
            mesh.positions.push(p[v]);
            let n = Vec3::from_array(p[v]);
            mesh.normals.push(if n.length() < 0.5 {
                [0.0, -1.0, 0.0]
            } else {
                n.normalized().to_array()
            });
            mesh.uvs
                .push([(ti as f32 * 0.25 + k as f32 * 0.07).min(1.0), 0.5]);
            mesh.indices.push(mesh.indices.len() as u32);
        }
    }
    let moment = Moment {
        mesh,
        front_loop: None,
        provenance: Provenance {
            mode: CaptureMode::TurnInPlace,
            depth_source: DepthSource::Synthetic,
            frames_fused: 123,
            coverage: 0.97,
            voxel_size: 0.005,
        },
        home: HomeView {
            target: Vec3::new(0.1, 0.1, 0.1),
            distance: 1.6,
            yaw: 0.0,
            pitch: -0.12,
        },
        poster: RgbImage::filled(36, 48, [shade, 20, 20]),
        surroundings: None,
    };
    three_format::encode(&moment).expect("encodes")
}

/// The app on a headless driver, with three posts in the feed.
struct Rig {
    driver: FrameDriver,
    ui: Ui,
    now: Duration,
    dir: PathBuf,
}

impl Rig {
    fn new(size: Size, prepare: impl FnOnce(&mut FrameDriver)) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("three-app-test-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut store, me) = shell::open(&dir).expect("a fresh store");
        for (i, shade) in [40u8, 120, 220].into_iter().enumerate() {
            store
                .publish(
                    me,
                    &format!("post {i} #3d"),
                    &capture(shade),
                    1_000 + i as u64,
                )
                .expect("publishes");
        }
        let mut driver = FrameDriver::new(size);
        prepare(&mut driver);
        let ui = shell::mount(&mut driver, store, me);
        ui.inner.fixed_now.set(Some(2_000));
        let mut rig = Self {
            driver,
            ui,
            now: Duration::ZERO,
            dir,
        };
        rig.run(3);
        rig
    }

    fn frame(&mut self) -> bool {
        self.now += Duration::from_millis(16);
        let moving = self.ui.pump(0.016);
        self.driver.draw_frame_at(self.now);
        moving
    }

    fn run(&mut self, frames: u32) {
        for _ in 0..frames {
            self.frame();
        }
    }

    /// A finger from `from` to `to` over `ms`, lifted at the end.
    fn drag(&mut self, from: Offset, to: Offset, ms: u64) {
        let id = PointerId(1);
        self.driver
            .handle_pointer(&PointerEvent::down(id, from, self.now));
        let steps = (ms / 16).max(2);
        let mut last = from;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let at = Offset::new(
                from.dx + (to.dx - from.dx) * t,
                from.dy + (to.dy - from.dy) * t,
            );
            self.now += Duration::from_millis(16);
            self.driver
                .handle_pointer(&PointerEvent::moved(id, last, at, self.now));
            self.ui.pump(0.016);
            self.driver.draw_frame_at(self.now);
            last = at;
        }
        self.driver
            .handle_pointer(&PointerEvent::up(id, to, self.now));
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const PHONE: Size = Size {
    width: 390.0,
    height: 844.0,
};

/// The screens a person reaches, in the order they would.
fn tour(rig: &mut Rig, mut at_each: impl FnMut(&mut Rig, &str)) {
    let first = rig
        .ui
        .social(|s| s.feed(rig.ui.me, None, 1).first().map(|v| v.post.id));
    let first = first.expect("a post in the feed");
    rig.run(20);
    at_each(rig, "home");
    rig.ui.open_viewer(first);
    rig.run(40);
    at_each(rig, "viewer");
    rig.ui.pop_now();
    rig.ui.push(Screen::Comments(first));
    rig.run(40);
    at_each(rig, "comments");
    rig.ui.pop_now();
    let me = rig.ui.me;
    rig.ui.push(Screen::Profile(me));
    rig.run(40);
    at_each(rig, "profile, pushed");
    rig.ui.pop_now();
    for (tab, name) in [
        (Tab::Explore, "explore"),
        (Tab::Activity, "activity"),
        (Tab::Profile, "profile"),
    ] {
        rig.ui.go_tab(tab);
        rig.run(20);
        at_each(rig, name);
    }
    rig.ui.go_tab(Tab::Home);
    rig.ui.go_tab(Tab::Create);
    rig.run(40);
    at_each(rig, "create");
    rig.ui.pop_now();
    rig.run(5);
}

/// A 4-inch phone, small and tall Androids, a foldable's cover and a tablet.
/// One test, because the surface and the overflow count are per process.
#[test]
fn every_screen_fits_every_phone_on_every_tier() {
    let sizes = [
        (320.0, 568.0),
        (360.0, 640.0),
        (390.0, 844.0),
        (412.0, 915.0),
        (280.0, 653.0),
        (768.0, 1024.0),
    ];
    for (w, h) in sizes {
        for quality in [QualityProfile::LOW, QualityProfile::HIGH] {
            vieww::render::overflow::forget_reported();
            let mut rig = Rig::new(Size::new(w, h), |d| {
                d.set_quality(quality);
            });
            assert_eq!(
                (surface().width, surface().height),
                (w, h),
                "the root read the surface"
            );
            tour(&mut rig, |_, screen| {
                assert_eq!(
                    vieww::render::overflow::reported(),
                    0,
                    "{screen} overflows at {w}x{h} on the {} tier",
                    quality.tier
                );
            });
        }
    }

    // A low tier renders a quarter of the 3D pixels; a tablet never more
    // than a phone's worth.
    let low = Surface {
        render_scale: 0.5,
        ..Surface::DESIGN
    };
    assert_eq!(low.render_size(414.0, 518.0), (207, 259));
    let tablet = Surface {
        width: 1024.0,
        height: 1366.0,
        ..Surface::DESIGN
    };
    assert_eq!(tablet.render_size(1024.0, 1366.0).0, 720);

    gestures();
    the_field_stays_over_the_keyboard();
    frames_only_while_something_moves();
}

fn the_field_stays_over_the_keyboard() {
    let mut rig = Rig::new(PHONE, |_| {});
    let first = rig
        .ui
        .social(|s| s.feed(rig.ui.me, None, 1).first().map(|v| v.post.id))
        .expect("a post");
    rig.ui.push(Screen::Comments(first));
    rig.run(60);
    let caret = caret_over_keyboard(&mut rig, 336.0);
    assert!(
        caret.bottom <= PHONE.height - 336.0 && caret.top >= 47.0,
        "the comment being typed is at {caret:?}"
    );
}

fn gestures() {
    // A pushed page is swiped back, and the page under it is still there.
    let mut rig = Rig::new(PHONE, |_| {});
    let first = rig
        .ui
        .social(|s| s.feed(rig.ui.me, None, 1).first().map(|v| v.post.id))
        .expect("a post");
    rig.ui.push(Screen::Comments(first));
    rig.run(60);
    assert_eq!(rig.ui.stack.get().len(), 1);
    rig.drag(Offset::new(30.0, 420.0), Offset::new(350.0, 430.0), 160);
    rig.run(90);
    assert!(rig.ui.stack.get().is_empty(), "the swipe did not go back");

    // The back arrow and the system Back slide it away rather than cutting.
    rig.ui.push(Screen::Comments(first));
    rig.run(60);
    assert!(rig.ui.back());
    assert_eq!(
        rig.ui.stack.get().len(),
        1,
        "still on screen while it slides"
    );
    rig.run(90);
    assert!(rig.ui.stack.get().is_empty());
    // Then to the feed from another tab, then out of the app.
    rig.ui.go_tab(Tab::Explore);
    assert!(rig.ui.back());
    assert_eq!(rig.ui.tab.get(), Tab::Home);
    assert!(!rig.ui.back(), "nowhere left to go: Back leaves the app");

    // The feed is flung: it keeps going after the finger lifts, then stops.
    rig.run(10);
    rig.drag(Offset::new(200.0, 700.0), Offset::new(205.0, 380.0), 96);
    let at_release = rig.ui.feed_scroll.peek();
    assert!(
        at_release > 200.0,
        "the feed did not follow the finger: {at_release}"
    );
    rig.run(30);
    let coasting = rig.ui.feed_scroll.peek();
    assert!(
        coasting > at_release + 40.0,
        "no fling: {at_release} then {coasting}"
    );
    // And scrolling moved the focus to a later post without a rebuild asking.
    assert!(
        rig.ui.inner.focus.get() >= 1,
        "the post in focus did not follow the scroll"
    );

    // Leaning the phone turns the post in focus.
    let mut rig = Rig::new(PHONE, |_| {});
    let yaw = |rig: &Rig| {
        rig.ui
            .inner
            .inline
            .borrow()
            .as_ref()
            .map(|(_, v)| v.orbit.yaw)
            .expect("a live post")
    };
    rig.ui.inner.turned.set(std::f32::consts::TAU); // its idle turn is done
    rig.run(5);
    let level = yaw(&rig);
    let reading = |x: f32, ms: u64| MotionReading {
        sensor: Sensor::Accelerometer,
        values: Vector3::new(x, 0.0, 9.8),
        timestamp_ns: ms * 1_000_000,
    };
    rig.ui.tilt.feed(reading(0.0, 0));
    rig.ui.tilt.feed(reading(-3.0, 20));
    rig.run(90);
    assert!(
        yaw(&rig) > level + 0.2,
        "the post did not turn with the phone: {level} to {}",
        yaw(&rig)
    );
}

fn frames_only_while_something_moves() {
    // The feed's post makes one turn to show it is 3D, and then rests.
    let mut rig = Rig::new(PHONE, |_| {});
    let mut frames = 0;
    while rig.frame() && frames < 4_000 {
        frames += 1;
    }
    let seconds = frames as f32 * 0.016;
    assert!(frames < 4_000, "the feed never came to rest");
    assert!(
        (12.0..22.0).contains(&seconds),
        "one slow turn takes about 15 s, not {seconds}"
    );
    assert!(
        !rig.frame() && !rig.driver.is_animating(),
        "at rest it asks for nothing"
    );

    // Where idle motion is not in the budget, it does not turn at all.
    for prepare in [
        (|d: &mut FrameDriver| {
            d.set_quality(QualityProfile::LOW);
        }) as fn(&mut FrameDriver),
        |d: &mut FrameDriver| {
            d.set_accessibility(Accessibility::new(true, false, 1.0));
        },
    ] {
        let mut rig = Rig::new(PHONE, prepare);
        rig.run(5);
        assert!(!rig.frame(), "it turned where it should rest");
    }
}

/// A capture whose worker ends by itself — the camera was refused, say —
/// must leave the viewfinder and say why, not sit on a frozen picture.
#[test]
fn a_camera_that_fails_says_so_instead_of_freezing() {
    use std::sync::{Arc, Mutex};
    let runtime = vieww::element::Runtime::new();
    let dir = std::env::temp_dir().join(format!("three-camera-fails-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (store, me) = shell::open(&dir).expect("a store");
    let ui = Ui::new(&runtime, store, me);
    ui.stack.set(vec![Screen::Capture]);
    let shared = three_app::state::CaptureShared {
        result: Some(Err("no pictures".into())),
        ..Default::default()
    };
    *ui.inner.capture.borrow_mut() = Some(Arc::new(Mutex::new(shared)));
    ui.poll_capture();
    assert_eq!(ui.stack.peek(), vec![Screen::Processing]);
    assert_eq!(ui.cap.peek().error.as_deref(), Some("no pictures"));
}

/// Focus the screen's text field the way a keyboard-only person would, then
/// open the on-screen keyboard and find the caret.
fn caret_over_keyboard(rig: &mut Rig, keyboard: f32) -> vieww::foundation::Rect {
    use vieww::foundation::{EdgeInsets, KeyEvent, LogicalKey, NamedKey};
    for _ in 0..60 {
        if rig.driver.accepts_text() {
            break;
        }
        rig.driver.handle_key(&KeyEvent::down(LogicalKey::Named(NamedKey::Tab), Duration::ZERO));
        rig.run(2);
    }
    assert!(rig.driver.accepts_text(), "no text field was reached");
    let size = rig.driver.size();
    rig.driver.set_view_metrics(vieww::ViewMetrics {
        view_insets: EdgeInsets::only(0.0, 0.0, 0.0, keyboard),
        safe_area: EdgeInsets::only(0.0, 47.0, 0.0, 34.0),
        ..vieww::ViewMetrics::plain(size)
    });
    rig.run(60);
    rig.driver.ime_cursor_area().expect("a caret")
}

/// A new install makes itself one sample post, says so while it does, and
/// labels the post as what it is.
#[test]
fn a_new_install_makes_itself_a_labelled_sample_post() {
    let runtime = vieww::element::Runtime::new();
    let dir = std::env::temp_dir().join(format!("three-sample-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (store, me) = shell::open(&dir).expect("a store");
    let ui = Ui::new(&runtime, store, me);
    assert!(ui.social(|s| s.feed(me, None, 5)).is_empty());
    ui.start_sample();
    assert!(ui.sample_progress().is_some(), "a fresh store starts a sample");
    let started = std::time::Instant::now();
    while ui.sample_progress().is_some() {
        assert!(started.elapsed() < Duration::from_secs(900), "the sample never finished");
        assert!(ui.pump(0.016), "the app must keep asking for frames while the sample is made");
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("sample post made in {:?}", started.elapsed());
    let feed = ui.social(|s| s.feed(me, None, 5));
    assert_eq!(feed.len(), 1, "the sample is in the person's feed");
    assert!(feed[0].post.synthetic, "it is tagged as a synthetic subject");
    assert!(feed[0].post.caption.starts_with("Sample post"));
    assert_eq!(feed[0].author.handle, three_app::state::SAMPLE_HANDLE);
    // Once is enough: a store with the samples account never makes another.
    ui.start_sample();
    assert!(ui.sample_progress().is_none());
    let size = std::fs::read_dir(dir.join("media")).map(|d| d.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum::<u64>()).unwrap_or(0);
    println!("sample post is {} KB", size / 1024);
    let _ = std::fs::remove_dir_all(&dir);
}
