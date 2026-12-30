//! What each gesture costs a frame, at a phone's size, with no phone.
//!
//! Drives the real app through the real input path — a finger scrolling a
//! page, turning tabs, dragging and pinching the map — and times the three
//! things a frame is made of: the tree (build, layout, paint), the GPU path's
//! plan, and the CPU path's raster of what changed. Which rasteriser runs on
//! a phone is `App::auto_rasterizer`'s choice; the tree is paid on both.
//!
//! ```console
//! cargo run --release --example bench -- [--size 384x824] [--dpr 2.8125] [--hz 120] [--no-raster] [--only home|pages|tabs|map]
//! ```
//!
//! The defaults are a Galaxy S23 Ultra at its shipping resolution (FHD+) and
//! 120 Hz. The times are this machine's: compare them with each other and
//! with the last run, not with the phone's budget. The shares and counts
//! (how much of the screen was redrawn, whether the GPU can draw it) hold
//! anywhere.

use std::time::{Duration, Instant};

use vieww::foundation::{EdgeInsets, Offset, PointerEvent, PointerId, Rect, Size, ViewMetrics};
use vieww::network::{HttpClient, HttpRequest, HttpResponse, NetError};
use vieww::FrameDriver;
use vieww_gpu::Planner;
use vieww_paint::native::NativeRenderer;

use travelnn::cal::Day;
use travelnn::{Host, Motion, Screen, PAPER};

struct Rig {
    driver: FrameDriver,
    now: Duration,
    step: Duration,
    dpr: f32,
    renderer: Option<NativeRenderer>,
    planner: Planner,
    /// Tree, plan and raster milliseconds, and the share of the screen redrawn.
    frames: Vec<[f64; 4]>,
    /// Frames the GPU path could not draw, and why the first could not.
    gaps: (usize, String),
}

impl Rig {
    fn frame(&mut self) {
        self.now += self.step;
        // A phone's loop turns the pointers' clocks too.
        self.driver.tick_pointers(self.now);
        let t = Instant::now();
        self.driver.draw_frame_at(self.now);
        let tree = t.elapsed().as_secs_f64() * 1e3;
        let size = self.driver.size();
        let (w, h) = ((size.width * self.dpr).round(), (size.height * self.dpr).round());
        let surface = Rect::new(0.0, 0.0, w, h);
        let damage = self.driver.damage().scaled(self.dpr, surface);
        let share = f64::from(damage.covered_area() / (w * h));
        let scene = self.driver.scene().scaled(self.dpr);
        let t = Instant::now();
        let plan = self.planner.plan(&scene, w, h);
        let planned = t.elapsed().as_secs_f64() * 1e3;
        if !plan.is_complete() {
            self.gaps.0 += 1;
            if self.gaps.1.is_empty() {
                self.gaps.1 = format!("{:?}", plan.unsupported);
            }
        }
        let t = Instant::now();
        if let Some(renderer) = &mut self.renderer {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            renderer.render_retained_in_place(&scene, &damage, w as u32, h as u32, PAPER).expect("a frame");
        }
        self.frames.push([tree, planned, t.elapsed().as_secs_f64() * 1e3, share]);
    }

    fn settle(&mut self) {
        for _ in 0..240 {
            self.frame();
            if !self.driver.is_animating() {
                break;
            }
        }
    }

    /// Move every finger along `path` for `frames` frames, then lift.
    fn fingers(&mut self, frames: u32, path: &dyn Fn(f32) -> Vec<Offset>) {
        let mut last = path(0.0);
        for (i, at) in last.iter().enumerate() {
            self.driver.handle_pointer(&PointerEvent::down(PointerId(i as u64 + 1), *at, self.now));
        }
        for frame in 1..=frames {
            #[allow(clippy::cast_precision_loss)]
            let next = path(frame as f32 / frames as f32);
            for (i, at) in next.iter().enumerate() {
                self.driver.handle_pointer(&PointerEvent::moved(PointerId(i as u64 + 1), last[i], *at, self.now));
            }
            self.frame();
            last = next;
        }
        for (i, at) in last.iter().enumerate() {
            self.driver.handle_pointer(&PointerEvent::up(PointerId(i as u64 + 1), *at, self.now));
        }
    }

    fn report(&mut self, name: &str) {
        let budget = self.step.as_secs_f64() * 1e3;
        let frames = std::mem::take(&mut self.frames);
        let column = |of: &dyn Fn(&[f64; 4]) -> f64| {
            let mut v: Vec<f64> = frames.iter().map(of).collect();
            v.sort_by(f64::total_cmp);
            (v[v.len() / 2], v[v.len() * 95 / 100], v[v.len() - 1])
        };
        let (tree, plan, raster) = (column(&|f| f[0]), column(&|f| f[1]), column(&|f| f[2]));
        let share = column(&|f| f[3] * 100.0);
        let late = frames.iter().filter(|f| f[0] + f[1] > budget).count();
        let gaps = std::mem::take(&mut self.gaps);
        println!(
            "{name:<14} {:>5} | {:>6.2} {:>6.2} {:>6.2} | {:>6.2} {:>6.2} {:>6.2} | {:>6.2} {:>6.2} | {:>5.0}% | {late:>4} | {}",
            frames.len(), tree.0, tree.1, tree.2, plan.0, plan.1, plan.2, raster.0, raster.1, share.0,
            if gaps.0 == 0 { "yes".to_owned() } else { format!("no: {} frames, {}", gaps.0, gaps.1.chars().take(160).collect::<String>()) },
        );
    }
}

/// A tile server whose tiles are as busy as a street map's. The tile is made
/// once: a server's work is not the phone's.
struct Streets(Vec<u8>);

impl HttpClient for Streets {
    fn send(&self, _: HttpRequest) -> vieww::foundation::task::Task<HttpResponse, NetError> {
        vieww::foundation::task::Task::ready(HttpResponse::ok(self.0.clone()))
    }
}

impl Streets {
    fn new() -> Self {
        let mut pixels = Vec::with_capacity(256 * 256 * 4);
        for y in 0..256_u32 {
            for x in 0..256_u32 {
                let road = (x * 3 + y) % 61 < 4 || (y * 2 + x) % 83 < 3;
                let grain = ((x * 7919 + y * 104_729) % 13) as u8;
                pixels.extend(if road { [250, 214, 164, 255] } else { [226 + grain, 224 + grain / 2, 208 + grain, 255] });
            }
        }
        Self(vieww_image::codec::png::encode(256, 256, &pixels))
    }
}

fn main() {
    let (mut size, mut dpr, mut hz, mut raster, mut only) = (Size::new(384.0, 824.0), 2.8125_f32, 120.0_f64, true, String::new());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--size" => {
                let v = value();
                let (w, h) = v.split_once('x').expect("--size WxH");
                size = Size::new(w.parse().expect("a width"), h.parse().expect("a height"));
            }
            "--dpr" => dpr = value().parse().expect("a number"),
            "--hz" => hz = value().parse().expect("a number"),
            "--only" => only = value(),
            "--no-raster" => raster = false,
            other => panic!("{other}?"),
        }
    }
    // As the platform layer does for every app it runs.
    vieww_paint::native::set_crisp_text(true);
    let mut driver = FrameDriver::new(size);
    driver.set_view_metrics(ViewMetrics {
        size,
        device_pixel_ratio: dpr,
        safe_area: EdgeInsets::only(0.0, 32.0, 0.0, 16.0),
        view_insets: EdgeInsets::default(),
    });
    let day = Day::ymd(2026, 12, 27).expect("a day");
    let dir = std::env::temp_dir().join(format!("travelnn-bench-{}", std::process::id()));
    let host = Host { dir: Some(dir.clone()), client: Some(std::rc::Rc::new(Streets::new())), workers: Some(std::sync::Arc::new(vieww::foundation::task::Pool::with_threads(2))), ..Host::default() };
    let app = travelnn::build(driver.elements().runtime(), Motion::Ambient, day, travelnn::store::Saved::fresh(), host);
    let app = travelnn::attach(&mut driver, app);
    app.budget.set(3);
    let t = Instant::now();
    let windows = app.windows();
    println!("finding the breaks once: {:.2} ms", t.elapsed().as_secs_f64() * 1e3);
    let trip = app.keep(app.draft(&windows[0]), Some(&windows[0]));
    app.open_trip.set(trip);

    let mut rig = Rig {
        driver,
        now: Duration::ZERO,
        step: Duration::from_secs_f64(1.0 / hz),
        dpr,
        renderer: raster.then(NativeRenderer::new),
        planner: Planner::new(),
        frames: Vec::new(),
        gaps: (0, String::new()),
    };
    println!("{}x{} @ {dpr}, {hz} Hz", size.width, size.height);
    println!("{:<14} {:>5} | {:^20} | {:^20} | {:^13} | {:>6} | {:>4} | gpu draws it", "", "", "tree ms", "gpu plan ms", "cpu raster ms", "redrawn", "late");
    println!("{:<14} {:>5} | {:>6} {:>6} {:>6} | {:>6} {:>6} {:>6} | {:>6} {:>6} |", "gesture", "frms", "p50", "p95", "worst", "p50", "p95", "worst", "p50", "p95");

    let (cx, w) = (size.width / 2.0, size.width);
    let scroll = |rig: &mut Rig| {
        for _ in 0..3 {
            rig.fingers(24, &|t| vec![Offset::new(cx, 620.0 - 380.0 * t)]);
            for _ in 0..50 {
                rig.frame();
            }
        }
        for _ in 0..3 {
            rig.fingers(24, &|t| vec![Offset::new(cx, 260.0 + 380.0 * t)]);
            for _ in 0..50 {
                rig.frame();
            }
        }
    };
    let wanted = |part: &str| only.is_empty() || only == part;
    rig.frame();
    rig.report("first frame");
    rig.settle();
    rig.report("home arrives");
    // A hand holding the phone: the scene leans all the time.
    for i in 0..if wanted("home") { 240_u16 } else { 1 } {
        let a = f32::from(i) * 0.05;
        rig.app_tilt(&app, a.sin() * 1.6, a.cos() * 1.2);
        rig.frame();
    }
    rig.report("home leans");
    app.tilt.stop();
    rig.settle();
    rig.frames.clear();
    for (name, screen) in [("scroll home", Screen::Home), ("scroll leaves", Screen::Leaves), ("scroll plan", Screen::Plan), ("scroll trip", Screen::Trip), ("scroll offline", Screen::Offline)] {
        if !wanted("pages") {
            continue;
        }
        app.go(screen);
        rig.settle();
        rig.report(&format!("open {}", screen.name()));
        scroll(&mut rig);
        rig.report(name);
    }
    if wanted("tabs") {
        app.go(Screen::Home);
        rig.settle();
        rig.frames.clear();
        for _ in 0..3 {
            rig.fingers(20, &|t| vec![Offset::new(w * (0.85 - 0.7 * t), 500.0)]);
            rig.settle();
        }
        rig.report("swipe tabs");
    }
    if !wanted("map") {
        let _ = std::fs::remove_dir_all(dir);
        return;
    }
    app.go(Screen::Map);
    rig.settle();
    rig.report("open map");
    for i in 0..4_u8 {
        let way = if i % 2 == 0 { 1.0 } else { -1.0 };
        rig.fingers(40, &|t| vec![Offset::new(cx + way * 140.0 * (t - 0.5), 420.0 + way * 200.0 * (t - 0.5))]);
        rig.settle();
    }
    rig.report("drag map");
    rig.fingers(90, &|t| vec![Offset::new(cx - 30.0 - 110.0 * t, 420.0), Offset::new(cx + 30.0 + 110.0 * t, 420.0)]);
    rig.settle();
    rig.report("pinch in");
    for i in 0..4_u8 {
        let way = if i % 2 == 0 { 1.0 } else { -1.0 };
        rig.fingers(40, &|t| vec![Offset::new(cx + way * 140.0 * (t - 0.5), 420.0 + way * 200.0 * (t - 0.5))]);
        rig.settle();
    }
    rig.report("drag closer");
    rig.fingers(90, &|t| vec![Offset::new(cx - 140.0 + 110.0 * t, 420.0), Offset::new(cx + 140.0 - 110.0 * t, 420.0)]);
    rig.settle();
    rig.report("pinch out");
    let _ = std::fs::remove_dir_all(dir);
}

impl Rig {
    /// The accelerometer says the phone leans by this much, in m/s².
    fn app_tilt(&self, app: &travelnn::App, x: f32, y: f32) {
        use vieww::foundation::capability::{MotionReading, Sensor, Vector3};
        app.tilt.feed(MotionReading {
            sensor: Sensor::Accelerometer,
            values: Vector3::new(x, y, 9.0),
            #[allow(clippy::cast_possible_truncation)]
            timestamp_ns: self.now.as_nanos() as u64,
        });
    }
}
