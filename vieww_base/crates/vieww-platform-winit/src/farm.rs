//! Per-app device runs (CI-01): any app, launched by a phone farm, measures
//! itself through a fixed scenario and narrates it in Market Watch's protocol.
//!
//! # What a run is
//!
//! Firebase Test Lab launches an app as a *Game Loop* test
//! (`com.google.intent.action.TEST_LOOP`, with a `scenario` number). An app
//! that hands its [`App`] to `Farm::from_launch` (Android) then plays the scenario on
//! its own and exits:
//!
//! | phase | what happens | what it measures |
//! |---|---|---|
//! | (start) | the first frame | cold start: process start to first present |
//! | `scroll` | synthetic finger strokes through the middle of the screen | frame work, presented fps, jank while scrolling |
//! | `sheet` | the app's own sheet opens, then closes (`Farm::sheet`) | the same, over a modal's entrance and exit |
//! | `idle` | nothing | the frames an idle screen still presents (should be ~0) |
//!
//! Scenario 1 runs on the CPU rasteriser, scenario 2 on the GPU path
//! ([`App::prefer_gpu`]). The tier, memory (PSS) and per-phase CPU time are
//! read by the app, because Test Lab has no shell.
//!
//! # The protocol
//!
//! One logcat line per event, `__MW__ {json}`, exactly the lines
//! `examples/market-watch/firebase/to_farm.py` and `compare_report.py`
//! already read: `device`, `start`, `phase`, `stats`, `proc`, `first_frame`,
//! `quality`, `mem`, `done`. So the per-app report, `compare.json` and the
//! scorecard (`tools/make_scorecard.py`) need no reader of their own.
//!
//! # Not a launcher run
//!
//! Started any other way (the home screen, `adb shell am start`)
//! `Farm::from_launch` (Android) returns `None` and the app runs as it always does.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use vieww_render::element::Animation;
use vieww_render::foundation::{Offset, PointerEvent, PointerId};
use vieww_render::FrameDriver;
use vieww_widget::animation::Tween;

use crate::stats::FrameLog;

/// What a phase does to the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseKind {
    /// Synthetic finger strokes; the loop is kept drawing.
    Scroll,
    /// The app's sheet opens at the start and closes halfway.
    Sheet,
    /// Nothing at all: the loop may sleep, and should.
    Idle,
}

/// One step of the scenario.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Phase {
    pub name: &'static str,
    pub kind: PhaseKind,
    pub seconds: f32,
}

/// The scenario every app plays (DESIGN of CI-01: cold start, scroll, open a
/// sheet, 10 s idle). About 22 s with the settle, well inside Test Lab's
/// per-phone timeout, and twice per phone (CPU, GPU).
#[must_use]
pub fn app_schedule() -> Vec<Phase> {
    vec![
        Phase {
            name: "scroll",
            kind: PhaseKind::Scroll,
            seconds: 6.0,
        },
        Phase {
            name: "sheet",
            kind: PhaseKind::Sheet,
            seconds: 4.0,
        },
        Phase {
            name: "idle",
            kind: PhaseKind::Idle,
            seconds: 10.0,
        },
    ]
}

/// p50, p95, p99 and max of `samples` (zeros for none).
#[must_use]
pub fn summary(samples: &[f64]) -> (f64, f64, f64, f64) {
    if samples.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let mut v = samples.to_vec();
    v.sort_by(f64::total_cmp);
    #[expect(
        clippy::cast_precision_loss,
        reason = "a phase holds far fewer than 2^52 frames"
    )]
    let at = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
    (at(0.5), at(0.95), at(0.99), v[v.len() - 1])
}

/// The stages of putting a frame on screen that a phase reports, in the order
/// `FrameStages` names them.
const STAGES: [&str; 10] = [
    "scale",
    "plan",
    "cpu_raster",
    "gpu_upload",
    "gpu_record",
    "gpu_submit",
    "gpu_wait",
    "gpu_readback",
    "acquire",
    "present",
];

/// A synthetic finger: where it is and which way it is going.
#[derive(Debug, Clone, Copy)]
struct Stroke {
    from: Offset,
    at: Offset,
}

/// The scenario as it runs: a state machine the frame hooks drive.
///
/// Platform-free, so a headless test can play it against a `FrameDriver`:
/// the Android half (`Farm`) only supplies the clock thread, the sink and
/// the way out.
pub struct FarmRun {
    start: Instant,
    phases: Vec<Phase>,
    /// The phase the clock has moved to; `current` catches up before a frame.
    target: Arc<AtomicUsize>,
    current: Option<usize>,
    phase_started: Option<Instant>,
    keepalive: Option<Animation<f32>>,
    work: Vec<f64>,
    wait: Vec<f64>,
    interval: Vec<f64>,
    /// The application's own before-frame work, per frame.
    hook: Vec<f64>,
    /// Where each frame's present went, by stage ([`STAGES`]), for the frames
    /// that recorded a breakdown.
    stages: Vec<[f64; STAGES.len()]>,
    /// The GPU's own time for each frame that reported one, in ms.
    gpu_time: Vec<f64>,
    /// Draw calls of each planned frame.
    draws: Vec<f64>,
    /// Per drawn frame: ms making masks, ms on images, and the scale.
    mask_ms: Vec<f64>,
    image_ms: Vec<f64>,
    shadow_ms: Vec<f64>,
    scales: Vec<f64>,
    /// The last planned frame's counts, and how many slow frames this phase
    /// has already described.
    last_counts: crate::native::FrameCounts,
    slow_said: u32,
    /// The log's count of GPU-drawn frames when the phase began.
    gpu_frames_at_start: u64,
    /// Frames of this phase the GPU drew.
    gpu_frames: u64,
    last_present: Option<Instant>,
    seen_frames: u64,
    budget_ms: f64,
    phase_ticks: Option<u64>,
    first_frame_emitted: bool,
    sheet_closed: bool,
    stroke: Option<Stroke>,
    strokes: u32,
    done: bool,
    /// Where to save a picture of the screen, if this run is to take one.
    shot: Option<std::path::PathBuf>,
    /// Since when the run has been waiting for that picture to be written.
    picturing: Option<Instant>,
    emit: Box<dyn FnMut(&str)>,
    sheet: Option<Box<dyn FnMut(bool)>>,
    finish: Option<Box<dyn FnMut()>>,
}

impl std::fmt::Debug for FarmRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FarmRun")
            .field("current", &self.current)
            .field("done", &self.done)
            .finish_non_exhaustive()
    }
}

/// A JSON number, or `null` for a reading the device refused.
fn num<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map_or_else(|| "null".to_owned(), |v| v.to_string())
}

impl FarmRun {
    /// A run of `phases`, narrating through `emit` (one JSON object per call,
    /// without the `__MW__ ` prefix).
    #[must_use]
    pub fn new(phases: Vec<Phase>, emit: impl FnMut(&str) + 'static) -> Self {
        Self {
            start: Instant::now(),
            phases,
            target: Arc::new(AtomicUsize::new(0)),
            current: None,
            phase_started: None,
            keepalive: None,
            work: Vec::new(),
            wait: Vec::new(),
            interval: Vec::new(),
            hook: Vec::new(),
            stages: Vec::new(),
            gpu_time: Vec::new(),
            draws: Vec::new(),
            mask_ms: Vec::new(),
            image_ms: Vec::new(),
            shadow_ms: Vec::new(),
            scales: Vec::new(),
            last_counts: crate::native::FrameCounts::default(),
            slow_said: 0,
            gpu_frames_at_start: 0,
            gpu_frames: 0,
            last_present: None,
            seen_frames: 0,
            budget_ms: 0.0,
            phase_ticks: None,
            first_frame_emitted: false,
            sheet_closed: false,
            stroke: None,
            strokes: 0,
            done: false,
            shot: None,
            picturing: None,
            emit: Box::new(emit),
            sheet: None,
            finish: None,
        }
    }

    /// The app's sheet: called with `true` to open it, `false` to close it.
    #[must_use]
    pub fn with_sheet(mut self, sheet: impl FnMut(bool) + 'static) -> Self {
        self.sheet = Some(Box::new(sheet));
        self
    }

    /// Save a picture of the screen to `path` when the scenario is over and
    /// the screen has been at rest: the frame the CPU rasteriser handed to the
    /// display, at the phone's own resolution, as a PNG. A run on the GPU
    /// path has no such frame in memory and saves nothing.
    #[must_use]
    pub fn with_shot(mut self, path: std::path::PathBuf) -> Self {
        self.shot = Some(path);
        self
    }

    /// What to do once the scenario is over (end the Game Loop test).
    #[must_use]
    pub fn with_finish(mut self, finish: impl FnMut() + 'static) -> Self {
        self.finish = Some(Box::new(finish));
        self
    }

    /// The handle the clock moves: phase `i` starts when it reads `i`, and
    /// the run ends at `phases.len()`.
    #[must_use]
    pub fn clock(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.target)
    }

    /// Each phase's length, for the clock.
    #[must_use]
    pub fn seconds(&self) -> Vec<f32> {
        self.phases.iter().map(|p| p.seconds).collect()
    }

    /// Whether the scenario has finished.
    #[must_use]
    pub const fn is_done(&self) -> bool {
        self.done
    }

    fn t(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1e3
    }

    fn say(&mut self, line: &str) {
        (self.emit)(line);
    }

    /// Close the phase that just ended: its `stats` and `proc` lines.
    fn flush(&mut self) {
        let Some(i) = self.current else { return };
        let name = self.phases[i].name;
        let (wm, w95, w99, wmax) = summary(&self.work);
        let (tm, t95, t99, tmax) = summary(&self.wait);
        let (im, i95, i99, imax) = summary(&self.interval);
        let budget = self.budget_ms;
        let jank = self
            .interval
            .iter()
            .filter(|&&v| budget > 0.0 && v > budget * 1.5)
            .count();
        // Where the time went, for whoever reads the report with no phone in
        // hand: the application's own work before each frame, and each stage
        // of putting the frame on screen, as p50 and p95.
        let (hm, h95, h99, hmax) = summary(&self.hook);
        let stages = STAGES
            .iter()
            .enumerate()
            .map(|(i, stage)| {
                let column: Vec<f64> = self.stages.iter().map(|frame| frame[i]).collect();
                let (p50, p95, _, _) = summary(&column);
                format!("\"{stage}\":[{p50:.3},{p95:.3}]")
            })
            .collect::<Vec<_>>()
            .join(",");
        let (g50, g95, _, gmax) = summary(&self.gpu_time);
        let (d50, d95, _, dmax) = summary(&self.draws);
        let (m50, m95, _, mmax) = summary(&self.mask_ms);
        let (p50, p95, _, pmax) = summary(&self.image_ms);
        let (s50, s95, _, smax) = summary(&self.shadow_ms);
        let low = self.scales.iter().copied().fold(1.0, f64::min);
        let high = self.scales.iter().copied().fold(0.0, f64::max);
        let extra = format!(
            "\"gpu_time_ms\":[{g50:.3},{g95:.3},{gmax:.3}],\"draws\":[{d50:.0},{d95:.0},{dmax:.0}],\"mask_ms\":[{m50:.2},{m95:.2},{mmax:.2}],\"image_ms\":[{p50:.2},{p95:.2},{pmax:.2}],\"shadow_ms\":[{s50:.2},{s95:.2},{smax:.2}],\"scale\":[{low:.2},{high:.2}],"
        );
        let line = format!(
            "{{\"fw\":\"vieww\",\"ev\":\"stats\",\"phase\":\"{name}\",{extra}\"frames\":{},\
\"work_ms\":[{wm:.3},{w95:.3},{w99:.3},{wmax:.3}],\"wait_ms\":[{tm:.3},{t95:.3},{t99:.3},{tmax:.3}],\
\"interval_ms\":[{im:.3},{i95:.3},{i99:.3},{imax:.3}],\"jank\":{jank},\"budget_ms\":{budget:.2},\
\"hook_ms\":[{hm:.3},{h95:.3},{h99:.3},{hmax:.3}],\"gpu_frames\":{},\"staged_frames\":{},\"stages_ms\":{{{stages}}},\"t\":{:.1}}}",
            self.work.len(),
            self.gpu_frames,
            self.stages.len(),
            self.t()
        );
        self.say(&line);
        let ticks = proc_self::cpu_ticks();
        let delta = match (self.phase_ticks, ticks) {
            (Some(a), Some(b)) => Some(b.saturating_sub(a)),
            _ => None,
        };
        let line = format!(
            "{{\"fw\":\"vieww\",\"ev\":\"proc\",\"phase\":\"{name}\",\"cpu_ticks\":{},\"rss_kb\":{},\"batt_temp_dC\":{},\"t\":{:.1}}}",
            num(delta),
            num(proc_self::rollup_kb("Rss:")),
            num(proc_self::battery_temp_dc()),
            self.t()
        );
        self.say(&line);
        self.work.clear();
        self.wait.clear();
        self.interval.clear();
        self.hook.clear();
        self.stages.clear();
        self.gpu_time.clear();
        self.draws.clear();
        self.mask_ms.clear();
        self.image_ms.clear();
        self.shadow_ms.clear();
        self.scales.clear();
        self.slow_said = 0;
        self.gpu_frames = 0;
    }

    /// Before every frame: follow the clock, then apply this frame's input.
    pub fn before(&mut self, driver: &mut FrameDriver) {
        if self.done {
            return;
        }
        let target = self.target.load(Ordering::Acquire);
        if self.current != Some(target) {
            if self.picturing.is_none() {
                self.flush();
                self.end_stroke(driver);
                if let (Some(i), false) = (self.current, self.sheet_closed) {
                    if self.phases[i].kind == PhaseKind::Sheet {
                        self.set_sheet(false);
                    }
                }
            }
            if target >= self.phases.len() {
                // **The picture is of the screen at rest**: after the ten idle
                // seconds, not during the sheet's phase, where a body still
                // turning back was photographed at its reduced size (Galaxy
                // A06, 2026-12-27). The phase's numbers are already written,
                // so the few frames this takes are in none of them: frames
                // are kept coming, the renderer hands over the frame it last
                // made, and the run ends when the file is written — or after
                // three seconds without one.
                if let Some(path) = self.shot.take() {
                    tap::arm(path);
                    self.picturing = Some(Instant::now());
                    let a = driver.animation(Tween::new(0.0_f32, 1.0), Duration::from_secs(1));
                    a.repeat(true, Duration::ZERO);
                    self.keepalive = Some(a);
                    return;
                }
                if self.picturing.is_some_and(|since| {
                    tap::result().is_none() && since.elapsed() < Duration::from_secs(3)
                }) {
                    return;
                }
                self.keepalive = None;
                self.done = true;
                let line = format!(
                    "{{\"fw\":\"vieww\",\"ev\":\"mem\",\"pss_kb\":{},\"rss_kb\":{},\"t\":{:.1}}}",
                    num(proc_self::rollup_kb("Pss:")),
                    num(proc_self::rollup_kb("Rss:")),
                    self.t()
                );
                self.say(&line);
                // Which rasteriser the framework chose, when it was left to
                // choose, and how the picture of the screen went.
                let text = |s: String| s.replace('\\', "/").replace('"', "'");
                if let Some(choice) = crate::rasterizer_choice() {
                    let line = format!(
                        "{{\"fw\":\"vieww\",\"ev\":\"choice\",\"text\":\"{}\"}}",
                        text(choice)
                    );
                    self.say(&line);
                }
                if let Some(result) = tap::result() {
                    let line = format!(
                        "{{\"fw\":\"vieww\",\"ev\":\"shot\",\"text\":\"{}\"}}",
                        text(result)
                    );
                    self.say(&line);
                }
                let line = format!("{{\"fw\":\"vieww\",\"ev\":\"done\",\"t\":{:.1}}}", self.t());
                self.say(&line);
                if let Some(finish) = self.finish.as_mut() {
                    finish();
                }
                return;
            }
            if self.current.is_none() {
                // Memory before anything has been asked of the app, beside
                // the reading at the end: what the app holds having started,
                // and what the scenario added.
                let line = format!(
                    "{{\"fw\":\"vieww\",\"ev\":\"mem_start\",\"pss_kb\":{},\"rss_kb\":{},\"t\":{:.1}}}",
                    num(proc_self::rollup_kb("Pss:")),
                    num(proc_self::rollup_kb("Rss:")),
                    self.t()
                );
                self.say(&line);
            }
            self.current = Some(target);
            self.phase_started = Some(Instant::now());
            self.phase_ticks = proc_self::cpu_ticks();
            self.last_present = None;
            self.gpu_frames = 0;
            self.sheet_closed = false;
            let phase = self.phases[target];
            let line = format!(
                "{{\"fw\":\"vieww\",\"ev\":\"phase\",\"phase\":\"{}\",\"t\":{:.1}}}",
                phase.name,
                self.t()
            );
            self.say(&line);
            // Scroll and sheet keep the loop drawing so every frame is a
            // sample; idle must be free to sleep — that is what it measures.
            self.keepalive = (phase.kind != PhaseKind::Idle).then(|| {
                let a = driver.animation(Tween::new(0.0_f32, 1.0), Duration::from_secs(1));
                a.repeat(true, Duration::ZERO);
                a
            });
            if phase.kind == PhaseKind::Sheet {
                self.set_sheet(true);
            }
        }
        let Some(i) = self.current else { return };
        let phase = self.phases[i];
        match phase.kind {
            PhaseKind::Scroll => self.stroke_step(driver),
            PhaseKind::Sheet => {
                let half = Duration::from_secs_f32(phase.seconds / 2.0);
                if !self.sheet_closed && self.phase_started.is_some_and(|t| t.elapsed() >= half) {
                    self.set_sheet(false);
                }
            }
            PhaseKind::Idle => {}
        }
    }

    fn set_sheet(&mut self, open: bool) {
        if !open {
            self.sheet_closed = true;
        }
        if let Some(sheet) = self.sheet.as_mut() {
            sheet(open);
        }
    }

    /// One frame of the synthetic finger: down, a run of moves, up, and the
    /// next stroke. Half a screen per stroke in 0.4 s or so, four strokes one
    /// way and four back, so a list of any length keeps moving and never
    /// sits against an end.
    fn stroke_step(&mut self, driver: &mut FrameDriver) {
        let r = driver.surface();
        let (w, h) = (r.width(), r.height());
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let up = (self.strokes / 4).is_multiple_of(2);
        let now = self.start.elapsed();
        let finger = PointerId(7);
        match self.stroke {
            None => {
                let y = if up { h * 0.75 } else { h * 0.25 };
                let from = Offset::new(w * 0.5, y);
                driver.handle_pointer(&PointerEvent::down(finger, from, now));
                self.stroke = Some(Stroke { from, at: from });
            }
            Some(Stroke { from, at }) => {
                let step = h * 0.045 * if up { -1.0 } else { 1.0 };
                let next = Offset::new(at.dx, at.dy + step);
                driver.handle_pointer(&PointerEvent::moved(finger, at, next, now));
                if (next.dy - from.dy).abs() >= h * 0.5 {
                    driver.handle_pointer(&PointerEvent::up(finger, next, now));
                    self.stroke = None;
                    self.strokes += 1;
                } else {
                    self.stroke = Some(Stroke { from, at: next });
                }
            }
        }
    }

    /// Lift a finger still down when a phase ends, so no gesture leaks into
    /// the next one.
    fn end_stroke(&mut self, driver: &mut FrameDriver) {
        if let Some(Stroke { at, .. }) = self.stroke.take() {
            driver.handle_pointer(&PointerEvent::up(PointerId(7), at, self.start.elapsed()));
        }
    }

    /// After every frame hook call: the first-frame line once, then one
    /// sample per newly presented frame.
    pub fn presented(&mut self, log: &FrameLog) {
        if !self.first_frame_emitted && log.frames() > 0 {
            self.first_frame_emitted = true;
            let line = format!(
                "{{\"fw\":\"vieww\",\"ev\":\"first_frame\",\"since_process_ms\":{},\"t\":{:.1}}}",
                num(proc_self::since_process_start_ms().map(|ms| format!("{ms:.1}"))),
                self.t()
            );
            self.say(&line);
            // The tier and the raster policy these frames ran with: the
            // scorecard files the run under the tier this line names.
            let line = format!(
                "{{\"fw\":\"vieww\",\"ev\":\"quality\",\"line\":\"{}\",\"t\":{:.1}}}",
                // And where the start went, by step: the total alone cannot
                // say whether a slow start is the system's or the app's.
                format!(
                    "{}; {}; text crisp {}; startup: {}",
                    crate::cache_budgets_status(),
                    // How many of the screen's pixels the GPU path fills:
                    // a reduced frame is a softer one, and a run that does
                    // not say which it was cannot be compared with another.
                    crate::gpu_scale_status()
                        .unwrap_or_else(|| "GPU path at full resolution".to_owned()),
                    if vieww_paint::native::crisp_text() {
                        "on"
                    } else {
                        "off"
                    },
                    crate::startup::report().unwrap_or_else(|| "not recorded".to_owned())
                )
                .replace('"', "\\\""),
                self.t()
            );
            self.say(&line);
        }
        if self.budget_ms == 0.0 {
            self.budget_ms = log.budget().as_secs_f64() * 1e3;
        }
        if self.done || self.current.is_none() || log.frames() <= self.seen_frames {
            return;
        }
        self.seen_frames = log.frames();
        self.gpu_frames += log.gpu_frames().saturating_sub(self.gpu_frames_at_start);
        self.gpu_frames_at_start = log.gpu_frames();
        self.hook.push(log.hooks().as_secs_f64() * 1e3);
        if let Some(st) = log.last_stages() {
            let ms = |d: Duration| d.as_secs_f64() * 1e3;
            self.stages.push([
                ms(st.scale),
                ms(st.plan),
                ms(st.cpu_raster),
                ms(st.gpu.upload),
                ms(st.gpu.record),
                ms(st.gpu.submit),
                ms(st.gpu.wait),
                ms(st.gpu.readback),
                ms(st.acquire),
                ms(st.present),
            ]);
            let gpu = st.gpu_passes;
            if let Some(gpu) = gpu {
                self.gpu_time.push(ms(gpu.total()));
            }
            let counts = st.counts;
            if counts.draws > 0 {
                self.draws.push(f64::from(counts.draws));
                self.mask_ms.push(f64::from(counts.mask_time) / 10.0);
                self.image_ms.push(f64::from(counts.image_time) / 10.0);
                self.shadow_ms.push(f64::from(counts.shadow_time) / 10.0);
                self.scales.push(f64::from(counts.scale) / 100.0);
            }
            // A frame that took three budgets says what it was made of: the
            // phase's percentiles say that some frame was slow, not why.
            let total = ms(st.total());
            if self.budget_ms > 0.0 && total > self.budget_ms * 3.0 && self.slow_said < 12 {
                self.slow_said += 1;
                let was = self.last_counts;
                let new = |now: u32, before: u32| i64::from(now) - i64::from(before);
                let passes = gpu.map_or_else(
                    || "null".to_owned(),
                    |g| {
                        format!(
                            "[{:.2},{:.2},{:.2},{:.2},{:.2}]",
                            ms(g.draw),
                            ms(g.layers),
                            ms(g.filters),
                            ms(g.shadows),
                            ms(g.blit)
                        )
                    },
                );
                let line = format!(
                    "{{\"fw\":\"vieww\",\"ev\":\"slow\",\"phase\":\"{}\",\"ms\":{total:.1},\"hook\":{:.1},\"plan\":{:.1},\"cpu_raster\":{:.1},\"upload\":{:.1},\"record\":{:.1},\"submit\":{:.1},\"wait\":{:.1},\"acquire\":{:.1},\"present\":{:.1},\"gpu_draw_layers_filters_shadows_blit\":{passes},\"draws\":{},\"offscreen\":{},\"triangles\":{},\"masks\":{},\"new_masks\":{},\"glyphs\":{},\"new_glyphs\":{},\"images\":{},\"new_images\":{},\"mask_ms\":{:.1},\"image_ms\":{:.1},\"shadow_ms\":{:.1},\"scale\":{:.2},\"t\":{:.1}}}",
                    self.current.map_or("", |i| self.phases[i].name),
                    log.hooks().as_secs_f64() * 1e3,
                    ms(st.plan),
                    ms(st.cpu_raster),
                    ms(st.gpu.upload),
                    ms(st.gpu.record),
                    ms(st.gpu.submit),
                    ms(st.gpu.wait),
                    ms(st.acquire),
                    ms(st.present),
                    counts.draws,
                    counts.offscreen,
                    counts.triangles,
                    counts.masks,
                    new(counts.masks, was.masks),
                    counts.glyphs,
                    new(counts.glyphs, was.glyphs),
                    counts.images,
                    new(counts.images, was.images),
                    f64::from(counts.mask_time) / 10.0,
                    f64::from(counts.image_time) / 10.0,
                    f64::from(counts.shadow_time) / 10.0,
                    f64::from(counts.scale) / 100.0,
                    self.t()
                );
                self.say(&line);
            }
            if counts.draws > 0 {
                self.last_counts = counts;
            }
        }
        if let Some(w) = log.work_samples().last() {
            self.work.push(w.as_secs_f64() * 1e3);
            if let Some(wait) = log.wait_samples().last() {
                self.wait.push(wait.as_secs_f64() * 1e3);
            }
        }
        let now = Instant::now();
        if let Some(prev) = self.last_present.replace(now) {
            self.interval.push((now - prev).as_secs_f64() * 1e3);
        }
    }
}

/// `/proc/self` readings: what a device runner reads over `adb` and a farm
/// app must read for itself. `None` wherever the platform has no `/proc` or
/// refuses the read.
mod proc_self {
    fn stat_fields() -> Option<Vec<u64>> {
        let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
        let rest = stat.rsplit_once(") ")?.1;
        Some(
            rest.split_whitespace()
                .map(|f| f.parse().unwrap_or(0))
                .collect(),
        )
    }

    /// utime + stime so far, in clock ticks.
    pub(super) fn cpu_ticks() -> Option<u64> {
        let f = stat_fields()?;
        Some(f.get(11)? + f.get(12)?)
    }

    /// One `kB` line of `/proc/self/smaps_rollup` (`Pss:`, `Rss:`).
    pub(super) fn rollup_kb(key: &str) -> Option<u64> {
        let text = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
        text.lines()
            .find(|l| l.starts_with(key))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    }

    /// The battery temperature in tenths of a degree, where an app may read it.
    pub(super) fn battery_temp_dc() -> Option<i64> {
        std::fs::read_to_string("/sys/class/power_supply/battery/temp")
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    /// Milliseconds since this process started (Test Lab's launch is cold,
    /// so at the first frame this is the cold start). Both clocks are the
    /// boot-time clock, read directly: `/proc/uptime` is not readable by an
    /// app on every Android release.
    #[cfg(any(target_os = "android", target_os = "linux"))]
    pub(super) fn since_process_start_ms() -> Option<f64> {
        #[repr(C)]
        struct Timespec {
            tv_sec: i64,
            tv_nsec: i64,
        }
        extern "C" {
            fn clock_gettime(clock: i32, out: *mut Timespec) -> i32;
        }
        const CLOCK_BOOTTIME: i32 = 7;
        let start_ticks = *stat_fields()?.get(19)?;
        let mut now = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `now` is a valid, writable `timespec` for the call.
        if unsafe { clock_gettime(CLOCK_BOOTTIME, &mut now) } != 0 {
            return None;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "a boot time is far below 2^52 ns"
        )]
        let up_s = now.tv_sec as f64 + now.tv_nsec as f64 / 1e9;
        #[expect(clippy::cast_precision_loss, reason = "ticks since boot are small")]
        let started = start_ticks as f64 / 100.0;
        Some(((up_s - started) * 1e3).max(0.0))
    }

    #[cfg(not(any(target_os = "android", target_os = "linux")))]
    pub(super) fn since_process_start_ms() -> Option<f64> {
        None
    }
}

/// How many scenarios each app plays: see [`Path::of`].
pub const SCENARIOS: usize = 6;

/// What a scenario asks of the rasteriser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    /// The CPU rasteriser.
    Cpu,
    /// The GPU path, at the resolution the device's tier gives it.
    Gpu,
    /// The GPU path at full resolution, whatever the tier says: what sharp
    /// text costs there.
    GpuFull,
    /// Left to the framework (`App::auto_rasterizer`), which measures over
    /// launches: this is launch 1, 2 or 3 after a new install, in the order
    /// a phone takes them. On Android the first tries the GPU; it is either
    /// the answer from then on, or the second measures the CPU and the third
    /// uses whichever won.
    Auto(u8),
    /// The answer the automatic choice kept, with other applications open
    /// behind this one ([`Beyond`]): what the phone in somebody's pocket
    /// draws with, on a phone that is not empty.
    Busy,
}

impl Path {
    /// The path of an app's own scenario number: 1 CPU, 2 GPU, 3 GPU at full
    /// resolution, 4 to 6 the three launches of the automatic choice.
    #[must_use]
    pub const fn of(scenario: i32) -> Option<Self> {
        Some(match scenario {
            1 => Self::Cpu,
            2 => Self::Gpu,
            3 => Self::GpuFull,
            4 => Self::Auto(1),
            5 => Self::Auto(2),
            6 => Self::Auto(3),
            BUSY => Self::Busy,
            _ => return None,
        })
    }

    /// The name the report files this run under.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
            Self::GpuFull => "gpu-full",
            Self::Auto(1) => "auto-1",
            Self::Auto(2) => "auto-2",
            Self::Auto(_) => "auto-3",
            Self::Busy => "busy",
        }
    }
}

/// An application's own scenario number for [`Path::Busy`]. Not one of the
/// [`SCENARIOS`] each plays in turn: it comes after all of them ([`Beyond`]).
const BUSY: i32 = SCENARIOS as i32 + 1;

/// The scenarios after every application's six, for a phone with other
/// applications open behind this one.
///
/// Test Lab hands over an empty phone, and every number before 2027-01-01
/// was measured on one. Nobody's phone is: a browser, a map, the camera and
/// a video application are behind the one in front, holding memory and
/// waking up. With `apps` applications in a bundle (1 for an application of
/// its own), scenario `apps * 6 + 1` opens a handful of the phone's own
/// applications and ends, leaving them open; the `apps` scenarios after it
/// play each application again, on the rasteriser the automatic choice kept
/// ([`Path::Busy`]), to set beside its `auto-3` launch on the empty phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(any(target_os = "android", test))]
enum Beyond {
    /// Open the others and end.
    OpenOthers,
    /// Play this application, by its index.
    Busy(usize),
}

#[cfg(any(target_os = "android", test))]
fn beyond(scenario: i32, apps: usize) -> Option<Beyond> {
    let n = usize::try_from(scenario)
        .ok()?
        .checked_sub(apps * SCENARIOS + 1)?;
    match n {
        0 => Some(Beyond::OpenOthers),
        n if n <= apps => Some(Beyond::Busy(n - 1)),
        _ => None,
    }
}

/// A bundle's scenario number as `(app index, that app's own scenario)`.
#[cfg(any(target_os = "android", test))]
fn among(scenario: i32, apps: usize) -> Option<(usize, i32)> {
    let n = usize::try_from(scenario).ok()?.checked_sub(1)?;
    (n / SCENARIOS < apps).then_some((n / SCENARIOS, (n % SCENARIOS) as i32 + 1))
}

/// A picture of the screen for a farm run: the frame the CPU rasteriser last
/// made, written as a PNG off the frame thread.
pub(crate) mod tap {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    static ARMED: AtomicBool = AtomicBool::new(false);
    static WANTED: Mutex<Option<PathBuf>> = Mutex::new(None);
    static RESULT: Mutex<Option<String>> = Mutex::new(None);

    /// Ask for the next frame offered to be saved at `path`.
    pub(crate) fn arm(path: PathBuf) {
        if let Ok(mut wanted) = WANTED.lock() {
            *wanted = Some(path);
            ARMED.store(true, Ordering::Release);
        }
    }

    /// The renderer's side: `frame` is `width` x `height` RGBA. Costs one
    /// atomic read unless a picture was asked for; then one copy of the
    /// frame, with the encoding and the write on a thread of their own.
    pub(crate) fn offer(frame: &[u8], width: u32, height: u32) {
        if !ARMED.swap(false, Ordering::AcqRel) {
            return;
        }
        let Some(path) = WANTED.lock().ok().and_then(|mut wanted| wanted.take()) else {
            return;
        };
        if frame.len() != width as usize * height as usize * 4 {
            return;
        }
        let data = frame.to_vec();
        std::thread::spawn(move || {
            let said = (|| -> Result<String, String> {
                let png = vieww_paint::native::Pixels::from_rgba8(data, width, height)
                    .encode_png()
                    .map_err(|e| format!("could not encode: {e}"))?;
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)
                        .map_err(|e| format!("could not make {}: {e}", dir.display()))?;
                }
                std::fs::write(&path, &png)
                    .map_err(|e| format!("could not write {}: {e}", path.display()))?;
                Ok(format!(
                    "saved {} ({width}x{height}, {} bytes)",
                    path.display(),
                    png.len()
                ))
            })()
            .unwrap_or_else(|e| e);
            if let Ok(mut result) = RESULT.lock() {
                *result = Some(said);
            }
        });
    }

    /// How the picture went, once it has been written (or has failed).
    pub(crate) fn result() -> Option<String> {
        RESULT.lock().ok()?.clone()
    }
}

/// A Game Loop launch, and the scenario it asked for.
#[cfg(target_os = "android")]
pub struct Farm {
    android: crate::AndroidApp,
    scenario: i32,
    app: &'static str,
    sheet: Option<Box<dyn FnMut(bool)>>,
}

#[cfg(target_os = "android")]
impl std::fmt::Debug for Farm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Farm")
            .field("app", &self.app)
            .field("scenario", &self.scenario)
            .finish_non_exhaustive()
    }
}

#[cfg(target_os = "android")]
impl Farm {
    /// `Some` when Test Lab launched this activity as a Game Loop test;
    /// `None` for every other launch.
    #[must_use]
    pub fn from_launch(android: &crate::AndroidApp, app: &'static str) -> Option<Self> {
        let number = game_loop::scenario(android)?;
        let scenario = match beyond(number, 1) {
            Some(Beyond::OpenOthers) => {
                others::open_and_end(android);
                return None;
            }
            Some(Beyond::Busy(_)) => BUSY,
            None => number,
        };
        Some(Self {
            android: android.clone(),
            scenario,
            app,
            sheet: None,
        })
    }

    /// A launch of a bundle holding `apps`: which one this scenario is for,
    /// and its run. Scenarios count in sixes ([`SCENARIOS`]) — 1 to 6 are the
    /// first app's ([`Path::of`]), 7 to 12 the second's.
    #[must_use]
    pub fn from_launch_among(
        android: &crate::AndroidApp,
        apps: &[&'static str],
    ) -> Option<(usize, Self)> {
        let number = game_loop::scenario(android)?;
        let (index, scenario) = match beyond(number, apps.len()) {
            Some(Beyond::OpenOthers) => {
                others::open_and_end(android);
                return None;
            }
            Some(Beyond::Busy(index)) => (index, BUSY),
            None => among(number, apps.len())?,
        };
        Some((
            index,
            Self {
                android: android.clone(),
                scenario,
                app: apps[index],
                sheet: None,
            },
        ))
    }

    /// The app's sheet for the `sheet` phase: `true` opens it, `false`
    /// closes it. An app without one leaves this unset and the phase
    /// measures a still screen.
    #[must_use]
    pub fn sheet(mut self, sheet: impl FnMut(bool) + 'static) -> Self {
        self.sheet = Some(Box::new(sheet));
        self
    }

    /// Install the scenario on `app`: the hooks, the clock, the path the
    /// scenario names ([`Path::of`]), and the exit once it is done.
    #[must_use]
    pub fn install(self, app: crate::App) -> crate::App {
        use std::cell::RefCell;
        use std::rc::Rc;
        use vieww_render::foundation::task::FrameWaker as _;

        fn emit(line: &str) {
            log::info!("__MW__ {line}");
        }
        let path = Path::of(self.scenario).unwrap_or(Path::Cpu);
        let prop = |name: &str| {
            std::process::Command::new("/system/bin/getprop")
                .arg(name)
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().replace('"', ""))
                .unwrap_or_default()
        };
        let soc = {
            let s = prop("ro.soc.model");
            if s.is_empty() {
                prop("ro.board.platform")
            } else {
                s
            }
        };
        emit(&format!(
            "{{\"fw\":\"vieww\",\"ev\":\"device\",\"app\":\"{}\",\"scenario\":{},\"model\":\"{}\",\"android\":\"{}\",\"soc\":\"{soc}\"}}",
            self.app,
            self.scenario,
            prop("ro.product.model"),
            prop("ro.build.version.release"),
        ));
        let phases = app_schedule();
        emit(&format!(
            "{{\"fw\":\"vieww\",\"ev\":\"start\",\"app\":\"{}\",\"path\":\"{}\",\"phases\":{}}}",
            self.app,
            path.name(),
            phases.len()
        ));
        if let Some((available, total)) = memory_mb() {
            // Beside the `busy` launches: how much the others left.
            log::info!(
                "vieww farm: {} {}: {available} MB of {total} MB of memory available",
                self.app,
                path.name()
            );
        }
        let android = self.android.clone();
        let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done = std::sync::Arc::clone(&finished);
        let mut run = FarmRun::new(phases, emit).with_finish(move || {
            done.store(true, Ordering::Release);
            game_loop::finish(&android);
        });
        // One picture of each app, from its CPU run: `farm/<app>.png` in the
        // app's own external files, which Test Lab is asked to bring back.
        if path == Path::Cpu {
            if let Some(dir) = self.android.external_data_path() {
                run = run.with_shot(dir.join("farm").join(format!("{}.png", self.app)));
            }
        }
        if let Some(sheet) = self.sheet {
            run.sheet = Some(sheet);
        }
        let clock = run.clock();
        let seconds = run.seconds();
        let run = Rc::new(RefCell::new(run));

        let waker = app.waker();
        let (stuck, name) = (self.android.clone(), self.app);
        std::thread::spawn(move || {
            // Let the first frame and start-up settle before the first phase.
            std::thread::sleep(Duration::from_millis(1500));
            waker.wake();
            for (i, s) in seconds.iter().enumerate() {
                // Wake at the half too: the sheet closes there, and an
                // otherwise idle loop would not ask for the frame that does it.
                std::thread::sleep(Duration::from_secs_f32(*s / 2.0));
                waker.wake();
                std::thread::sleep(Duration::from_secs_f32(*s / 2.0));
                clock.store(i + 1, Ordering::Release);
                waker.wake();
            }
            // The run ends on a frame. A window that is not in front draws
            // none, and the scenario then sat until Test Lab's ceiling and
            // took every scenario after it along: both runs of 2027-01-01
            // stopped for good at the first launch after the other
            // applications were opened. Say so and end it instead.
            for _ in 0..30 {
                std::thread::sleep(Duration::from_millis(500));
                if finished.load(Ordering::Acquire) {
                    return;
                }
                waker.wake();
            }
            log::info!(
                "vieww farm: {name} {}: the phases ended and no frame was drawn for 15 s \
                 to finish them; the window is not in front. Ending the scenario.",
                path.name()
            );
            game_loop::finish(&stuck);
        });
        let (before, after) = (Rc::clone(&run), run);
        let app = app
            .before_frame(move |driver: &mut FrameDriver| before.borrow_mut().before(driver))
            .on_frame(move |log: &FrameLog| after.borrow_mut().presented(log));
        match path {
            Path::Cpu => app.prefer_cpu(),
            Path::Gpu => app.prefer_gpu(),
            Path::GpuFull => {
                crate::quality::force_gpu_scale(crate::quality::ScaleRequest::Full);
                app.prefer_gpu()
            }
            Path::Auto(launch) => {
                // A bundle keeps one measurement for all the apps in it, and
                // an earlier run may have left one: each app's first
                // automatic launch starts the measurement again, so the
                // answer reported is this app's.
                if launch == 1 {
                    crate::rasterizer_choice::first_launch_again();
                }
                app.auto_rasterizer()
            }
            // What was kept, as any launch after the third uses it.
            Path::Busy => app.auto_rasterizer(),
        }
    }
}

/// `MemAvailable` and `MemTotal`, in megabytes.
#[cfg(target_os = "android")]
fn memory_mb() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let field = |name: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|kb| kb.parse::<u64>().ok())
            .map(|kb| kb / 1024)
    };
    Some((field("MemAvailable:")?, field("MemTotal:")?))
}

/// Opening the phone's own applications behind this one ([`Beyond`]).
#[cfg(target_os = "android")]
mod others {
    use jni::objects::{JObject, JValue};
    use jni::{jni_sig, jni_str};

    /// The home screen's category: added to the intent itself, where the
    /// launcher categories choose an application for it.
    const HOME: &str = "android.intent.category.HOME";

    /// `Intent.FLAG_ACTIVITY_NEW_TASK`.
    const NEW_TASK: i32 = 0x1000_0000;

    /// What to open: a name for the log, an action, and a link or a launcher
    /// category. None names a package, so none needs the phone to have one
    /// maker's applications, or this one to declare which it can see.
    const OTHERS: [(&str, &str, Option<&str>, Option<&str>); 8] = [
        (
            "a video page",
            "android.intent.action.VIEW",
            Some("https://m.youtube.com/"),
            None,
        ),
        (
            "a map",
            "android.intent.action.VIEW",
            Some("geo:12.97,77.59?q=coffee"),
            None,
        ),
        (
            "the camera",
            "android.media.action.STILL_IMAGE_CAMERA",
            None,
            None,
        ),
        (
            "a web page",
            "android.intent.action.VIEW",
            Some("https://en.wikipedia.org/wiki/Main_Page"),
            None,
        ),
        (
            "the store",
            "android.intent.action.VIEW",
            Some("market://search?q=maps"),
            None,
        ),
        (
            "the gallery",
            "android.intent.action.MAIN",
            None,
            Some("android.intent.category.APP_GALLERY"),
        ),
        (
            "mail",
            "android.intent.action.MAIN",
            None,
            Some("android.intent.category.APP_EMAIL"),
        ),
        ("settings", "android.settings.SETTINGS", None, None),
    ];

    /// Open each of [`OTHERS`] in turn and end this scenario with them open.
    ///
    /// The first is started from the front, which any application may do.
    /// The rest are started from behind it, which Android allows for ten
    /// seconds after an application's own activity was launched — so they go
    /// under a second apart and all are asked for inside that. One the phone does
    /// not have, or refuses, is logged and passed over: the `busy` launches'
    /// memory line says what the phone was left holding.
    pub(super) fn open_and_end(android: &crate::AndroidApp) {
        let android = android.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(600));
            let mut opened = 0;
            for (name, action, link, category) in OTHERS {
                match open(&android, action, link, category) {
                    Ok(()) => {
                        opened += 1;
                        log::info!("vieww farm: asked for {name}");
                    }
                    Err(error) => log::info!("vieww farm: could not open {name}: {error}"),
                }
                std::thread::sleep(std::time::Duration::from_millis(900));
            }
            // The home screen last, so the others are all behind something
            // that asks for nothing, and a while for what they put up late.
            if let Err(error) = open(&android, "android.intent.action.MAIN", None, Some(HOME)) {
                log::info!("vieww farm: could not go home: {error}");
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
            log::info!(
                "vieww farm: {opened} of {} other applications asked for",
                OTHERS.len()
            );
            super::game_loop::finish(&android);
        });
    }

    fn open(
        android: &crate::AndroidApp,
        action: &str,
        link: Option<&str>,
        category: Option<&str>,
    ) -> Result<(), String> {
        if android.vm_as_ptr().is_null() || android.activity_as_ptr().is_null() {
            return Err("no activity".to_owned());
        }
        // SAFETY: both pointers belong to the running activity, are valid for
        // its lifetime from any thread, and are not kept past this call.
        let vm = unsafe { jni::JavaVM::from_raw(android.vm_as_ptr().cast()) };
        let activity_ptr = android.activity_as_ptr();
        vm.attach_current_thread(|env| -> Result<(), jni::errors::Error> {
            let activity = unsafe { JObject::from_raw(env, activity_ptr.cast()) };
            let started = (|| {
                let action = env.new_string(action)?;
                let intent = if category == Some(HOME) {
                    let intent = env.new_object(
                        jni_str!("android/content/Intent"),
                        jni_sig!("(Ljava/lang/String;)V"),
                        &[JValue::Object(&action)],
                    )?;
                    let category = env.new_string(HOME)?;
                    env.call_method(
                        &intent,
                        jni_str!("addCategory"),
                        jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
                        &[JValue::Object(&category)],
                    )?;
                    intent
                } else if let Some(category) = category {
                    let category = env.new_string(category)?;
                    env.call_static_method(
                        jni_str!("android/content/Intent"),
                        jni_str!("makeMainSelectorActivity"),
                        jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;"),
                        &[JValue::Object(&action), JValue::Object(&category)],
                    )?
                    .l()?
                } else {
                    env.new_object(
                        jni_str!("android/content/Intent"),
                        jni_sig!("(Ljava/lang/String;)V"),
                        &[JValue::Object(&action)],
                    )?
                };
                if let Some(link) = link {
                    let link = env.new_string(link)?;
                    let uri = env
                        .call_static_method(
                            jni_str!("android/net/Uri"),
                            jni_str!("parse"),
                            jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                            &[JValue::Object(&link)],
                        )?
                        .l()?;
                    env.call_method(
                        &intent,
                        jni_str!("setData"),
                        jni_sig!("(Landroid/net/Uri;)Landroid/content/Intent;"),
                        &[JValue::Object(&uri)],
                    )?;
                }
                env.call_method(
                    &intent,
                    jni_str!("addFlags"),
                    jni_sig!("(I)Landroid/content/Intent;"),
                    &[JValue::Int(NEW_TASK)],
                )?;
                env.call_method(
                    &activity,
                    jni_str!("startActivity"),
                    jni_sig!("(Landroid/content/Intent;)V"),
                    &[JValue::Object(&intent)],
                )?;
                Ok(())
            })();
            // Nothing on the phone answers to it: not this scenario's failure.
            if started.is_err() && env.exception_check() {
                env.exception_clear();
            }
            started
        })
        .map_err(|error| error.to_string())
    }
}

#[cfg(target_os = "android")]
mod game_loop {
    use jni::objects::{JObject, JString};
    use jni::{jni_sig, jni_str};

    /// The `scenario` extra of a `TEST_LOOP` launch, or `None`.
    pub(super) fn scenario(android: &crate::AndroidApp) -> Option<i32> {
        if android.vm_as_ptr().is_null() || android.activity_as_ptr().is_null() {
            return None;
        }
        // SAFETY: both pointers belong to the running activity and are not
        // kept past this call — the contract `deep_links.rs` relies on.
        let vm = unsafe { jni::JavaVM::from_raw(android.vm_as_ptr().cast()) };
        let activity_ptr = android.activity_as_ptr();
        let found = vm.attach_current_thread(|env| -> Result<Option<i32>, jni::errors::Error> {
            let activity = unsafe { JObject::from_raw(env, activity_ptr.cast()) };
            let intent = env
                .call_method(
                    &activity,
                    jni_str!("getIntent"),
                    jni_sig!("()Landroid/content/Intent;"),
                    &[],
                )?
                .l()?;
            if intent.is_null() {
                return Ok(None);
            }
            let action = env
                .call_method(
                    &intent,
                    jni_str!("getAction"),
                    jni_sig!("()Ljava/lang/String;"),
                    &[],
                )?
                .l()?;
            if action.is_null() {
                return Ok(None);
            }
            let action = env.cast_local::<JString>(action)?.try_to_string(env)?;
            if action != "com.google.intent.action.TEST_LOOP" {
                return Ok(None);
            }
            let key = env.new_string("scenario")?;
            let n = env
                .call_method(
                    &intent,
                    jni_str!("getIntExtra"),
                    jni_sig!("(Ljava/lang/String;I)I"),
                    &[
                        jni::objects::JValue::Object(&key),
                        jni::objects::JValue::Int(0),
                    ],
                )?
                .i()?;
            Ok(Some(n))
        });
        found.ok().flatten()
    }

    /// End the test the way Test Lab expects (`Activity.finish()`), then the
    /// process a few seconds later so the next scenario starts cold.
    pub(super) fn finish(android: &crate::AndroidApp) {
        if !android.vm_as_ptr().is_null() && !android.activity_as_ptr().is_null() {
            // SAFETY: as in `scenario`.
            let vm = unsafe { jni::JavaVM::from_raw(android.vm_as_ptr().cast()) };
            let activity_ptr = android.activity_as_ptr();
            let _ = vm.attach_current_thread(|env| -> Result<(), jni::errors::Error> {
                let activity = unsafe { JObject::from_raw(env, activity_ptr.cast()) };
                env.call_method(&activity, jni_str!("finish"), jni_sig!("()V"), &[])?;
                Ok(())
            });
        }
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(3));
            std::process::exit(0);
        });
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn a_bundles_scenarios_pair_up() {
        assert_eq!(among(1, 6), Some((0, 1)));
        assert_eq!(among(6, 6), Some((0, 6)));
        assert_eq!(among(7, 6), Some((1, 1)));
        assert_eq!(among(36, 6), Some((5, 6)));
        assert_eq!(among(37, 6), None);
        assert_eq!(among(0, 6), None);
        // Every scenario an app is given names a path, and no two the same.
        let names: Vec<&str> = (1..=SCENARIOS as i32)
            .map(|n| Path::of(n).expect("a path").name())
            .collect();
        assert_eq!(
            names,
            ["cpu", "gpu", "gpu-full", "auto-1", "auto-2", "auto-3"]
        );
        assert_eq!(Path::of(7), Some(Path::Busy));
        assert_eq!(Path::of(8), None);
        // After the bundle's eight sixes: open the others, then each again.
        assert_eq!(beyond(48, 8), None);
        assert_eq!(beyond(49, 8), Some(Beyond::OpenOthers));
        assert_eq!(beyond(50, 8), Some(Beyond::Busy(0)));
        assert_eq!(beyond(57, 8), Some(Beyond::Busy(7)));
        assert_eq!(beyond(58, 8), None);
        // An application of its own: 7 opens them, 8 plays it.
        assert_eq!(beyond(7, 1), Some(Beyond::OpenOthers));
        assert_eq!(beyond(8, 1), Some(Beyond::Busy(0)));
    }

    #[test]
    fn the_summary_is_p50_p95_p99_max() {
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(summary(&v), (51.0, 95.0, 99.0, 100.0));
        assert_eq!(summary(&[]), (0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn the_app_scenario_is_scroll_sheet_idle() {
        let s = app_schedule();
        let names: Vec<_> = s.iter().map(|p| p.name).collect();
        assert_eq!(names, ["scroll", "sheet", "idle"]);
        assert!(s[2].seconds >= 10.0, "a 10 s idle (CI-01)");
    }

    /// The run against a real driver: phases in order, the sheet opened and
    /// closed, the synthetic finger delivered, and the protocol's lines.
    #[test]
    fn a_run_plays_its_phases_and_narrates_them() {
        use vieww_render::foundation::Size;
        use vieww_render::widget::prelude::*;

        let lines = Rc::new(RefCell::new(Vec::<String>::new()));
        let sheet = Rc::new(RefCell::new(Vec::<bool>::new()));
        let taps = Rc::new(std::cell::Cell::new(0_u32));
        let (l, s, t) = (lines.clone(), sheet.clone(), taps.clone());
        let phases = vec![
            Phase {
                name: "scroll",
                kind: PhaseKind::Scroll,
                seconds: 0.0,
            },
            Phase {
                name: "sheet",
                kind: PhaseKind::Sheet,
                seconds: 0.0,
            },
            Phase {
                name: "idle",
                kind: PhaseKind::Idle,
                seconds: 0.0,
            },
        ];
        let mut run = FarmRun::new(phases, move |line| l.borrow_mut().push(line.to_owned()))
            .with_sheet(move |open| s.borrow_mut().push(open));

        let mut driver = FrameDriver::new(Size::new(400.0, 800.0));
        driver.set_root(
            GestureDetector::new()
                .on_drag_update(move |_| t.set(t.get() + 1))
                .child(SizedBox::expand()),
        );
        driver.draw_frame();
        let clock = run.clock();
        for phase in 0..=3 {
            clock.store(phase, Ordering::Release);
            for _ in 0..12 {
                run.before(&mut driver);
                driver.draw_frame();
            }
        }
        assert!(run.is_done());
        assert!(taps.get() > 0, "the synthetic finger dragged");
        assert_eq!(*sheet.borrow(), [true, false], "opened, then closed");
        let all = lines.borrow().join("\n");
        for phase in ["scroll", "sheet", "idle"] {
            assert!(
                all.contains(&format!("\"ev\":\"phase\",\"phase\":\"{phase}\"")),
                "{all}"
            );
            assert!(
                all.contains(&format!("\"ev\":\"stats\",\"phase\":\"{phase}\"")),
                "{all}"
            );
        }
        assert!(
            all.contains("\"ev\":\"mem\"") && all.ends_with("}") && all.contains("\"ev\":\"done\"")
        );
        for line in lines.borrow().iter() {
            assert!(!line.contains('\n'), "one line per event");
        }
    }
}
