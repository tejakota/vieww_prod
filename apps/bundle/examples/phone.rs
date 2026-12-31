//! The device farm's scenario, on this machine, at a phone's pixel count:
//! `-- [APP] [low|medium|high] [OUT_DIR]`.
//!
//! A phone run costs one of five a day and says only how long a frame took.
//! This plays the same thing — `vieww_platform_winit::farm`'s scroll, sheet
//! and idle — against each app as the bundle hosts it, at a Pixel's 1080 x
//! 2424 and 2.625 pixels a point, through the CPU rasteriser with the same
//! damage the window path gives it, and says *where* each frame's time went:
//!
//! - `hook`: the app's own work before the frame (a 3D picture drawn in
//!   software, a search, a decode);
//! - `build`: the framework building, laying out and painting the tree;
//! - `raster`: turning the scene into pixels.
//!
//! The numbers are this machine's, not a phone's; what carries over is which
//! of the three is large, in which phase, and whether a change moved it.
//! With OUT_DIR, the last frame of each phase is written there as a PNG.
//!
//! `PHONE_CHECK=1` checks every frame instead of timing it: the picture the
//! damage-driven path left on the surface against the same scene drawn from
//! nothing. They must agree to within one level a channel — a scroll that
//! is carried, or a region left unrepainted, that leaves one stale pixel
//! shows up here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use vieww::foundation::task::FrameWaker;
use vieww::foundation::{DeviceClass, DeviceTier, QualityProfile};
use vieww::paint::native::NativeRenderer;
use vieww::prelude::*;
use vieww_platform_winit::farm::{app_schedule, FarmRun};
use vieww_platform_winit::{Physical, Scale};

/// The screen played on: a Pixel 9's unless `PHONE_SCREEN` names another as
/// `WIDTHxHEIGHT@ratio` — `720x1600@2` is a Galaxy A06.
fn screen() -> ((u32, u32), f32) {
    static SCREEN: std::sync::OnceLock<((u32, u32), f32)> = std::sync::OnceLock::new();
    *SCREEN.get_or_init(|| {
        let asked = std::env::var("PHONE_SCREEN").ok();
        let parsed = asked.as_deref().and_then(|text| {
            let (size, ratio) = text.split_once('@')?;
            let (width, height) = size.split_once('x')?;
            Some(((width.parse().ok()?, height.parse().ok()?), ratio.parse().ok()?))
        });
        parsed.unwrap_or(((1080, 2424), 2.625))
    })
}
/// A 120 Hz panel, as both phones of the first run had.
const BUDGET: Duration = Duration::from_micros(8333);

struct Asked(AtomicBool);

impl FrameWaker for Asked {
    fn wake(&self) {
        self.0.store(true, Ordering::Release);
    }
}

#[derive(Default)]
struct Phase {
    hook: Vec<f64>,
    build: Vec<f64>,
    raster: Vec<f64>,
    total: Vec<f64>,
    seconds: f64,
    /// Of the frames that drew: the share of the screen repainted, regions
    /// carried by copying, and what the scene held.
    repainted: Vec<f64>,
    carried: usize,
    held: [usize; 5],
    /// Frames the GPU planner could draw whole, and what it could not draw
    /// in the others: those frames fall back to the CPU, all of them.
    gpu_whole: usize,
    /// What planning the frame for the GPU cost on this thread.
    gpu_plan: Vec<f64>,
    gpu_missing: std::collections::BTreeMap<String, usize>,
}

fn at(samples: &[f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// What the GPU is asked to do in one frame: each target it opens and how
/// many screens' worth of pixels each layer and draw covers.
fn print_plan(app: &str, phase: &str, plan: &vieww_gpu::scene::ScenePlan, _ratio: f64) {
    use vieww_gpu::scene::Step;
    let area = |v: &[vieww_gpu::scene::Vertex], tri: &[u32]| -> f64 {
        tri.chunks_exact(3)
            .map(|t| {
                let [a, b, c] = [0, 1, 2].map(|k| v[t[k] as usize].position);
                f64::from(((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs()) / 2.0
            })
            .sum()
    };
    println!("{app:<11}{phase:<7}PLAN {} steps, {} runs, {} triangles, {} deep", plan.steps.len(), plan.runs.len(), plan.triangle_count(), plan.target_depth);
    let mut depth = 0usize;
    for step in &plan.steps {
        match step {
            Step::Draw { first_run, run_count } => {
                let runs = &plan.runs[*first_run..first_run + run_count];
                let covered: f64 = runs.iter().map(|r| area(&plan.vertices, &plan.indices[r.first_index as usize..(r.first_index + r.index_count) as usize])).sum();
                println!("    {:depth$}draw {} runs, {covered:.0} px", "", runs.len());
                // `PHONE_RUNS=1`: the largest runs, by the pixels their
                // triangles cover inside their scissor.
                if std::env::var_os("PHONE_RUNS").is_some() {
                    let mut sized: Vec<(f64, usize)> = runs
                        .iter()
                        .enumerate()
                        .map(|(i, r)| {
                            let tri = &plan.indices[r.first_index as usize..(r.first_index + r.index_count) as usize];
                            let inside: f64 = tri
                                .chunks_exact(6)
                                .map(|q| {
                                    let p: Vec<[f32; 2]> = q.iter().map(|&k| plan.vertices[k as usize].position).collect();
                                    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                                    for v in &p {
                                        x0 = x0.min(v[0]);
                                        y0 = y0.min(v[1]);
                                        x1 = x1.max(v[0]);
                                        y1 = y1.max(v[1]);
                                    }
                                    if let Some(s) = r.scissor {
                                        x0 = x0.max(s.left);
                                        y0 = y0.max(s.top);
                                        x1 = x1.min(s.right);
                                        y1 = y1.min(s.bottom);
                                    }
                                    f64::from((x1 - x0).max(0.0)) * f64::from((y1 - y0).max(0.0))
                                })
                                .sum();
                            (inside, i)
                        })
                        .collect();
                    let total: f64 = sized.iter().map(|s| s.0).sum();
                    println!("    {:depth$}  inside scissors: {total:.0} px", "");
                    sized.sort_by(|a, b| b.0.total_cmp(&a.0));
                    for (inside, i) in sized.iter().take(12) {
                        let r = &runs[*i];
                        println!("    {:depth$}  run {i}: {inside:.0} px, {} triangles, scissor {:?}, flat {}", "", r.index_count / 3, r.scissor.map(|s| (s.left, s.top, s.right, s.bottom)), r.flat);
                    }
                }
            }
            Step::PopLayer { .. } => {
                depth = depth.saturating_sub(2);
                println!("    {:depth$}{step:?}", "");
            }
            other => {
                println!("    {:depth$}{other:?}", "");
                if matches!(other, Step::PushLayer { .. }) {
                    depth += 2;
                }
            }
        }
    }
}

/// Every page change of one app, frame by frame. `work` is what this thread
/// does on a phone drawing with the GPU: the app's hook, the build, the plan.
/// The first frame is the one a finger waits for.
fn pages(id: &str, bundle: &bundle::Bundle, driver: &mut FrameDriver, asked: &Asked, pixels: (u32, u32), ratio: f32, out: Option<&std::path::Path>) {
    let mut planner = vieww_gpu::scene::Planner::new();
    // As the window does it on a phone below the high tier (`PHONE_FADE=layers`
    // for the exact groups a high-tier phone keeps).
    planner.fade_without_layers(std::env::var_os("PHONE_FADE").is_none_or(|v| v != "layers"));
    let mut renderer = NativeRenderer::new();
    let start = Instant::now();
    let mut play = |driver: &mut FrameDriver, seconds: f32| {
        let (mut frames, mut missing) = (Vec::new(), std::collections::BTreeMap::<String, usize>::new());
        let (mut whole, mut drawn) = (0usize, 0usize);
        // Frames that needed somewhere other than the screen to draw into —
        // a layer, a shadow, a filter: on a phone's GPU each is a pass over
        // the whole screen, and a frame with none goes straight to it.
        let (mut offscreen, mut deepest) = (0usize, 0usize);
        let began = Instant::now();
        while began.elapsed().as_secs_f32() < seconds {
            let woken = asked.0.swap(false, Ordering::AcqRel);
            if !(woken || driver.needs_frame() || frames.is_empty()) {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            let t = Instant::now();
            bundle.frame(driver);
            let hook = ms(t.elapsed());
            let t1 = Instant::now();
            driver.draw_frame_at(start.elapsed());
            let build = ms(t1.elapsed());
            let mut plan_ms = 0.0;
            if !driver.damage().is_clean() {
                let t2 = Instant::now();
                let plan = planner.plan(&driver.scene().scaled(ratio), pixels.0 as f32, pixels.1 as f32);
                plan_ms = ms(t2.elapsed());
                drawn += 1;
                whole += usize::from(plan.is_complete());
                offscreen += usize::from(plan.offscreen_step_count() > 0);
                if std::env::var_os("PHONE_LAYERS").is_some() && plan.offscreen_step_count() > deepest {
                    let mut said = String::new();
                    for step in &plan.steps {
                        if let vieww_gpu::Step::PopLayer { alpha, filter, mask, blend, .. } = step {
                            said.push_str(&format!(" [a={alpha:.2} f={filter:?} m={} {blend:?}]", mask.is_some()));
                        }
                        if let vieww_gpu::Step::PushLayer { rect, .. } = step {
                            said.push_str(&format!(" {rect:?}"));
                        }
                    }
                    println!("    layers:{said}");
                }
                deepest = deepest.max(plan.offscreen_step_count());
                for (kind, n) in &plan.unsupported {
                    *missing.entry(format!("{kind:?}")).or_default() += n;
                }
            }
            frames.push((hook, build, plan_ms));
            let spent = t.elapsed();
            let slots = (spent.as_nanos() / BUDGET.as_nanos()) as u32 + 1;
            std::thread::sleep(BUDGET * slots - spent);
        }
        (frames, whole, drawn, missing, (offscreen, deepest))
    };
    play(driver, 2.5);
    let cell = |(h, b, p): (f64, f64, f64)| format!("{:>6.1} ({h:>5.1} {b:>5.1} {p:>5.1})", h + b + p);
    for step in 0.. {
        let Some(name) = bundle.visit(step) else { break };
        let (frames, whole, drawn, missing, (offscreen, deepest)) = play(driver, 0.9);
        let sum = |f: &(f64, f64, f64)| f.0 + f.1 + f.2;
        let worst = frames.iter().copied().max_by(|a, b| sum(a).total_cmp(&sum(b))).unwrap_or_default();
        let late = frames.iter().filter(|f| sum(f) > ms(BUDGET)).count();
        let totals: Vec<f64> = frames.iter().map(sum).collect();
        println!(
            "{id:<11}{step:>2} {name:<10} first {}  worst {}  p50 {:>5.1}  late {late:>3} of {:<4} gpu whole {whole} of {drawn} {missing:?}  off-screen passes in {offscreen} frames, most {deepest}",
            cell(frames[0]), cell(worst), at(&totals, 0.5), frames.len()
        );
        if let Some(out) = out {
            let (png, _) = renderer.render_to_png(&driver.scene().scaled(ratio), pixels.0, pixels.1, bundle::home::GROUND).expect("a picture");
            std::fs::write(out.join(format!("{id}-{step:02}-{name}.png")), png).expect("write");
        }
    }
}

fn main() {
    let (pixels, ratio) = screen();
    // As a run on a phone has it: crisp text.
    vieww::paint::native::set_crisp_text(true);
    let mut args = std::env::args().skip(1);
    let only = args.next().filter(|a| a != "all");
    let tier = match args.next().as_deref() {
        Some("low") => DeviceTier::Low,
        Some("medium") => DeviceTier::Medium,
        _ => DeviceTier::High,
    };
    let out = args.next().map(std::path::PathBuf::from);
    if let Some(out) = &out {
        std::fs::create_dir_all(out).expect("the output folder");
    }
    println!("{tier:?} tier, {} x {} at {ratio}, CPU rasteriser; ms as p50 / p95", pixels.0, pixels.1);
    println!("{:<11}{:<7}{:>6}{:>7}  {:>13}  {:>13}  {:>13}  {:>13}", "app", "phase", "fps", "frames", "hook", "build", "raster", "frame");

    for (index, app) in bundle::APPS.iter().enumerate() {
        if only.as_deref().is_some_and(|only| only != app.id) {
            continue;
        }
        let logical = Size::new(pixels.0 as f32 / ratio, pixels.1 as f32 / ratio);
        let mut driver = FrameDriver::new(logical);
        driver.set_quality(QualityProfile::for_device(tier, DeviceClass::Handheld));
        let dir = std::env::temp_dir().join(format!("vieww-bundle-phone-{}", std::process::id()));
        let asked = Arc::new(Asked(AtomicBool::new(true)));
        let bundle = bundle::Bundle::new(driver.elements().runtime(), dir.clone(), asked.clone());
        let opening = Instant::now();
        bundle.show(&mut driver, index, false);
        // After the root is mounted: before it there is nothing to tell.
        // With a status bar and a three-button navigation bar over it, as an
        // Android phone has: a bar of the app's own must clear both.
        let safe_area = EdgeInsets::only(0.0, 28.0, 0.0, 48.0);
        driver.set_view_metrics(ViewMetrics { size: logical, device_pixel_ratio: ratio, safe_area, ..ViewMetrics::default() });
        let opened = ms(opening.elapsed());

        // `PHONE_PAGES=1`: walk the app's screens instead, and time each move.
        if std::env::var_os("PHONE_PAGES").is_some() {
            pages(app.id, &bundle, &mut driver, &asked, pixels, ratio, out.as_deref());
            let _ = std::fs::remove_dir_all(dir);
            continue;
        }

        let for_sheet = bundle.clone();
        let mut run = FarmRun::new(app_schedule(), |_| {}).with_sheet(move |open| for_sheet.sheet(open));
        let clock = run.clock();
        let seconds = run.seconds();
        let names: Vec<&str> = app_schedule().iter().map(|p| p.name).collect();
        let mut phases: Vec<Phase> = names.iter().map(|_| Phase::default()).collect();

        let mut renderer = NativeRenderer::new();
        // `PHONE_KINDS=1`: say what kind of drawing each phase's time went to.
        let kinds_on = std::env::var_os("PHONE_KINDS").is_some();
        renderer.profile_kinds(kinds_on);
        let mut kinds: Vec<[f64; 7]> = Vec::new();
        let check = std::env::var_os("PHONE_CHECK").is_some();
        let plan_at: Option<usize> = std::env::var("PHONE_PLAN").ok().and_then(|n| n.parse().ok());
        let mut fresh = NativeRenderer::new();
        let (mut checked, mut wrong, mut worst) = (0usize, 0usize, 0usize);
        let mut planner = vieww_gpu::scene::Planner::new();
        planner.fade_without_layers(std::env::var_os("PHONE_FADE").is_none_or(|v| v != "layers"));
        let scale = Scale::new(f64::from(ratio));
        let surface = Rect::new(0.0, 0.0, pixels.0 as f32, pixels.1 as f32);
        let start = Instant::now();
        let mut first = true;
        let mut now_phase = 0usize;
        let mut phase_started = Instant::now();
        // Two seconds to settle before the first phase, as the farm gives.
        let settle = Duration::from_secs(2);
        loop {
            let since = start.elapsed();
            let target = if since < settle {
                usize::MAX
            } else {
                let mut left = (since - settle).as_secs_f32();
                let mut i = 0;
                while i < seconds.len() && left >= seconds[i] {
                    left -= seconds[i];
                    i += 1;
                }
                i
            };
            if target != usize::MAX && target != now_phase {
                phases[now_phase].seconds = phase_started.elapsed().as_secs_f64();
                if let Some(out) = &out {
                    let (png, _) = renderer
                        .render_to_png(&driver.scene().scaled(ratio), pixels.0, pixels.1, bundle::home::GROUND)
                        .expect("a picture");
                    std::fs::write(out.join(format!("{}-{}.png", app.id, names[now_phase])), png).expect("write");
                }
                now_phase = target;
                phase_started = Instant::now();
            }
            if target != usize::MAX {
                clock.store(target, Ordering::Release);
            }
            if target != usize::MAX && target >= seconds.len() {
                run.before(&mut driver);
                break;
            }

            let frame_started = Instant::now();
            if target != usize::MAX {
                run.before(&mut driver);
            }
            // The loop draws when something asked: an animation, a finger, a
            // worker thread's wake. Otherwise it sleeps.
            let woken = asked.0.swap(false, Ordering::AcqRel);
            if !(first || woken || driver.needs_frame()) {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            let hooking = Instant::now();
            bundle.frame(&mut driver);
            let hook = hooking.elapsed();
            let building = Instant::now();
            driver.draw_frame_at(start.elapsed());
            let build = building.elapsed();
            let rasterising = Instant::now();
            let damaged = !driver.damage().is_clean();
            let mut drew = None;
            if first || damaged {
                let scaled = driver.scene().scaled(ratio);
                if first {
                    renderer.render_in_place(&scaled, pixels.0, pixels.1, bundle::home::GROUND).expect("a frame");
                } else {
                    let physical = Physical::new(driver.scene(), driver.damage(), scale, surface);
                    let report = renderer
                        .render_retained_in_place(&scaled, physical.damage(), pixels.0, pixels.1, bundle::home::GROUND)
                        .expect("a frame");
                    if std::env::var_os("PHONE_DAMAGE").is_some() {
                        println!("{:<11}DAMAGE {:?}", app.id, driver.damage());
                    }
                    let share = f64::from(physical.damage().covered_area()) / (f64::from(pixels.0) * f64::from(pixels.1));
                    drew = Some((share, report));
                }
            }
            let raster = rasterising.elapsed();
            if check && drew.is_some() {
                let scaled = driver.scene().scaled(ratio);
                fresh.render_in_place(&scaled, pixels.0, pixels.1, bundle::home::GROUND).expect("a frame");
                let differing = renderer
                    .last_frame()
                    .chunks_exact(4)
                    .zip(fresh.last_frame().chunks_exact(4))
                    // A carried picture was sampled where it used to be, and
                    // the same picture sampled eight pixels lower can round a
                    // channel the other way: one level of 255 is not a stale
                    // pixel. More than that is.
                    .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 1))
                    .count();
                checked += 1;
                if differing > 0 && wrong < 3 {
                    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
                    for (i, (a, b)) in renderer.last_frame().chunks_exact(4).zip(fresh.last_frame().chunks_exact(4)).enumerate() {
                        if a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 1) {
                            let (x, y) = (i as u32 % pixels.0, i as u32 / pixels.0);
                            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                        }
                    }
                    for y in y0.saturating_sub(2)..=(y1 + 2).min(pixels.1 - 1) {
                        let at = ((y * pixels.0 + (x0 + x1) / 2) * 4) as usize;
                        println!("    row {y}: kept {:?} fresh {:?}", &renderer.last_frame()[at..at + 4], &fresh.last_frame()[at..at + 4]);
                    }
                    println!("{:<11}CHECK frame {checked}: {differing} pixels differ inside ({x0}, {y0})-({x1}, {y1}) of the device; damage was {}", app.id, driver.damage());
                }
                if differing > 0 {
                    wrong += 1;
                    if differing > worst {
                        worst = differing;
                        if let Some(out) = &out {
                            let side = |bytes: &[u8]| vieww::foundation::Image::from_rgba8(bytes.to_vec(), pixels.0, pixels.1);
                            let _ = (side(renderer.last_frame()), side(fresh.last_frame()));
                            std::fs::write(out.join(format!("{}-wrong-kept.rgba", app.id)), renderer.last_frame()).expect("write");
                            std::fs::write(out.join(format!("{}-wrong-fresh.rgba", app.id)), fresh.last_frame()).expect("write");
                        }
                    }
                }
            }
            first = false;
            if target != usize::MAX {
                let phase = &mut phases[target];
                phase.hook.push(ms(hook));
                phase.build.push(ms(build));
                phase.raster.push(ms(raster));
                phase.total.push(ms(frame_started.elapsed()));
                if damaged {
                    // In device pixels, as the window path plans: masks are made
                    // at that size, and they are most of what planning costs.
                    // The lift is the window's `scale` stage, not its `plan`.
                    let lifted = driver.scene().scaled(ratio);
                    let planning = Instant::now();
                    let plan = planner.plan(&lifted, pixels.0 as f32, pixels.1 as f32);
                    phase.gpu_plan.push(ms(planning.elapsed()));
                    // `PHONE_FIRST=1`: every plan over 2 ms, and what of it
                    // was masks made and images placed for the first time.
                    if std::env::var_os("PHONE_FIRST").is_some() && planning.elapsed().as_secs_f64() > 0.002 {
                        let (masks, images) = planner.first_sight();
                        println!(
                            "{:<11}{:<7}plan {:>3} {:.1} ms: shadows {:.1}, masks {:.1} (now {}), images {:.1} (now {}), glyphs {}",
                            app.id,
                            names[target],
                            phase.gpu_plan.len(),
                            ms(planning.elapsed()),
                            ms(planner.shadows_blurred()),
                            ms(masks),
                            planner.mask_atlas().len(),
                            ms(images),
                            planner.image_atlas().len(),
                            planner.atlas().len(),
                        );
                    }
                    if plan.is_complete() {
                        phase.gpu_whole += 1;
                    }
                    // `PHONE_PLAN=N`: the GPU's program for frame N of each phase.
                    if plan_at.is_some_and(|n| n == phase.gpu_plan.len()) {
                        print_plan(app.id, names[target], &plan, f64::from(ratio));
                    }
                    for (kind, n) in &plan.unsupported {
                        *phase.gpu_missing.entry(format!("{kind:?}")).or_default() += n;
                    }
                }
                if let (true, Some(times)) = (drew.is_some(), renderer.last_kind_times()) {
                    if kinds.len() <= now_phase {
                        kinds.resize(now_phase + 1, [0.0; 7]);
                    }
                    let sums = &mut kinds[now_phase];
                    for (sum, time) in sums.iter_mut().zip([
                        times.rects,
                        times.paths,
                        times.text,
                        times.images,
                        times.shadows,
                        times.layers,
                        times.composite,
                    ]) {
                        *sum += time.as_secs_f64() * 1000.0;
                    }
                }
                if let Some((share, report)) = drew {
                    phase.repainted.push(share);
                    phase.carried += report.carried_regions;
                    for (slot, n) in phase.held.iter_mut().zip([report.images, report.layers, report.filtered_layers, report.shadows, report.shapes]) {
                        *slot = (*slot).max(n);
                    }
                }
            }
            // The display's pace: the next refresh after this frame's work.
            let spent = frame_started.elapsed();
            let slots = (spent.as_nanos() / BUDGET.as_nanos()) as u32 + 1;
            std::thread::sleep(BUDGET * slots - spent);
        }

        for (name, sums) in names.iter().zip(&kinds) {
            println!(
                "{:<11}{:<7}drawing, ms in all: rects {:.0}, paths {:.0}, text {:.0}, images {:.0}, shadows {:.0}, layers {:.0}, composite {:.0}",
                app.id, name, sums[0], sums[1], sums[2], sums[3], sums[4], sums[5], sums[6]
            );
        }
        for (name, phase) in names.iter().zip(&phases) {
            let cell = |v: &[f64]| format!("{:>5.1} /{:>6.1}", at(v, 0.5), at(v, 0.95));
            println!(
                "{:<11}{:<7}{:>6.0}{:>7}  {}  {}  {}  {}",
                app.id,
                name,
                phase.total.len() as f64 / phase.seconds.max(0.001),
                phase.total.len(),
                cell(&phase.hook),
                cell(&phase.build),
                cell(&phase.raster),
                cell(&phase.total),
            );
        }
        for (name, phase) in names.iter().zip(&phases) {
            if phase.repainted.is_empty() {
                continue;
            }
            println!(
                "{:<11}{:<7}repaints {:.0}% of the screen (p50), {:.0}% (p95); {} carried; most in one frame: {} images, {} layers ({} filtered), {} shadows, {} shapes",
                app.id,
                name,
                at(&phase.repainted, 0.5) * 100.0,
                at(&phase.repainted, 0.95) * 100.0,
                phase.carried,
                phase.held[0],
                phase.held[1],
                phase.held[2],
                phase.held[3],
                phase.held[4],
            );
            println!(
                "{:<11}{:<7}GPU could draw {} of {} frames whole (planning {:.1} / {:.1} ms); could not draw: {:?}",
                app.id,
                name,
                phase.gpu_whole,
                phase.gpu_plan.len(),
                at(&phase.gpu_plan, 0.5),
                at(&phase.gpu_plan, 0.95),
                phase.gpu_missing,
            );
        }
        if check {
            println!(
                "{:<11}CHECK {} of {checked} damage-driven frames differ from a fresh draw (worst: {worst} pixels)",
                app.id, wrong
            );
        }
        println!("{:<11}opened in {opened:.0} ms", app.id);
        drop(run);
        bundle.go_home();
        bundle.frame(&mut driver);
        let _ = std::fs::remove_dir_all(dir);
    }
}
