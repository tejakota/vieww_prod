//! Full resolution until this phone shows it cannot draw it.
//!
//! # Why this exists
//!
//! A mid-range phone's GPU path used to draw at 0.75 of the screen from its
//! first frame, on its tier's say-so: RAM and cores, nothing measured. On a
//! Galaxy A35 (Exynos 1380, 120 Hz; Test Lab, 2026-12-29) that cost the frames
//! it was meant to save. A reduced frame
//!
//! - cannot take the direct route (one pass into the swapchain image): it
//!   draws into the `RGBA16F` intermediate and pays an enlarging copy of the
//!   whole screen, 3.7 ms of every frame;
//! - cannot carry a scroll, so the whole list redraws;
//! - lands a list's rows at fractions of a pixel, which more than doubled the
//!   planner's work for a scroll (0.64 ms to 1.73, `gpu_plan` at that size);
//!
//! and its text is soft. Scrolling showed 89 frames a second where Flutter,
//! at full resolution, showed 119.
//!
//! # How
//!
//! The tier's scale is now what a phone may **step down to**. Frames start at
//! full resolution. Every [`WINDOW`] frames the median GPU time is compared
//! with the panel's interval:
//!
//! 1. Under it, nothing happens: a phone that makes its frames is never shown
//!    a soft one.
//! 2. Over it [`STRIKES`] windows running, the reduced scale is **tried** for
//!    a window. It stays only if it is much faster, or faster and enough to
//!    hold the panel's rate: a softer picture has to buy something.
//! 3. A reduced phone goes back up when its frames would fit at full size —
//!    the content got lighter — and each return trip doubles the time before
//!    the next, so a screen on the edge does not alternate.
//!
//! Flat frames and frames with layers are judged apart ([`Lane`]): only a flat
//! frame can take the direct route, so their costs are not each other's.
//!
//! The answer is kept between launches beside the route's
//! ([`crate::gpu_route`]), under the same key.
//!
//! A **low** phone still starts, and stays, at its scale: that one was
//! measured (Stylo 5: 19.1 ms at full resolution, 8.2 at half).

use std::path::PathBuf;
use std::time::Duration;

use crate::quality::Resolution;

/// GPU frames in a measurement.
const WINDOW: usize = 30;
/// Frames after a change of scale or lane that are not measured: GPU times
/// arrive a frame or two late.
const SETTLE: u32 = 4;
/// Windows in a row over the panel's interval before the reduced scale is
/// tried. One heavy half second (a page arriving) is not a phone's limit.
const STRIKES: u32 = 3;
/// A reduced frame under this share of the full one's time is worth its
/// softness whether or not it holds the rate.
const MUCH_FASTER: f64 = 0.75;
/// And under this share, if it does hold the rate.
const FASTER: f64 = 0.9;
/// A reduced lane returns to full size when its time, scaled up by the pixels
/// it left out, is under this share of the panel's interval. The copy out is
/// the same size either way, so this overestimates, on the safe side.
const FITS_AGAIN: f64 = 0.7;
/// Frames a settled answer stands before it is looked at again, at first.
const HOLD: u32 = 600;
/// And at most.
const HOLD_MAX: u32 = 38_400;

/// The two kinds of frame, judged apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lane {
    /// No layers: may go direct at full resolution.
    Flat,
    /// Layers, so always through the intermediate.
    Layered,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Measure,
    /// The reduced scale is on trial against full resolution's median.
    Trial {
        full: Duration,
    },
    Hold {
        left: u32,
    },
}

#[derive(Debug, Clone)]
struct LaneState {
    reduced: bool,
    phase: Phase,
    samples: Vec<Duration>,
    strikes: u32,
    hold: u32,
}

impl LaneState {
    fn new() -> Self {
        Self {
            reduced: false,
            phase: Phase::Measure,
            samples: Vec::with_capacity(WINDOW),
            strikes: 0,
            hold: HOLD,
        }
    }

    fn begin(&mut self, phase: Phase) {
        self.phase = phase;
        self.samples.clear();
    }

    /// One frame's GPU time. Returns whether a settled answer changed.
    fn observe(&mut self, gpu: Duration, interval: Duration, scale: f32, whole: bool) -> bool {
        if let Phase::Hold { left } = &mut self.phase {
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.begin(Phase::Measure);
            }
            return false;
        }
        // Small frames say when full size is too slow; they cannot say that a
        // whole frame would fit it.
        if self.phase == Phase::Measure && self.reduced && !whole {
            return false;
        }
        self.samples.push(gpu);
        if self.samples.len() < WINDOW {
            return false;
        }
        self.samples.sort_unstable();
        let median = self.samples[WINDOW / 2];
        let (now, limit) = (median.as_secs_f64(), interval.as_secs_f64());
        match self.phase {
            Phase::Measure if self.reduced => {
                let pixels = f64::from(scale) * f64::from(scale);
                if now / pixels < limit * FITS_AGAIN {
                    self.reduced = false;
                    self.strikes = 0;
                    self.longer();
                    self.begin(Phase::Measure);
                    return true;
                }
                self.begin(Phase::Hold { left: self.hold });
                false
            }
            Phase::Measure => {
                self.strikes = if now > limit { self.strikes + 1 } else { 0 };
                if self.strikes >= STRIKES {
                    self.strikes = 0;
                    self.reduced = true;
                    self.begin(Phase::Trial { full: median });
                } else {
                    self.samples.clear();
                }
                false
            }
            Phase::Trial { full } => {
                let was = full.as_secs_f64();
                let wins = now < was * MUCH_FASTER || (now <= limit && now < was * FASTER);
                if !wins {
                    self.reduced = false;
                    self.longer();
                }
                self.begin(Phase::Hold { left: self.hold });
                wins
            }
            Phase::Hold { .. } => false,
        }
    }

    fn longer(&mut self) {
        self.hold = self.hold.saturating_mul(2).min(HOLD_MAX);
    }
}

/// See the module docs.
#[derive(Debug, Clone)]
pub(crate) struct ResolutionChooser {
    resolution: Resolution,
    interval: Duration,
    flat: LaneState,
    layered: LaneState,
    /// The lane and scale of the last measured frame.
    last: Option<(Lane, u32)>,
    settle: u32,
    memory: Option<(PathBuf, String)>,
}

impl ResolutionChooser {
    pub(crate) fn new(resolution: Resolution) -> Self {
        Self {
            resolution,
            interval: Duration::from_nanos(16_666_667),
            flat: LaneState::new(),
            layered: LaneState::new(),
            last: None,
            settle: SETTLE,
            memory: None,
        }
    }

    /// The panel's own frame interval — not the rate the window has fallen to.
    pub(crate) fn set_interval(&mut self, interval: Duration) {
        if !interval.is_zero() {
            self.interval = interval;
        }
    }

    fn lane(&mut self, lane: Lane) -> &mut LaneState {
        match lane {
            Lane::Flat => &mut self.flat,
            Lane::Layered => &mut self.layered,
        }
    }

    /// The scale a frame of `lane` draws at now.
    pub(crate) fn scale(&self, lane: Lane) -> f32 {
        match self.resolution {
            Resolution::Full => 1.0,
            Resolution::Fixed(scale) => scale,
            Resolution::UpTo(reduced) => {
                let state = match lane {
                    Lane::Flat => &self.flat,
                    Lane::Layered => &self.layered,
                };
                if state.reduced {
                    reduced
                } else {
                    1.0
                }
            }
        }
    }

    /// A frame of `lane` was drawn at `scale` and the renderer's latest GPU
    /// time is `gpu` (zero when it has none). `whole` is false for a frame
    /// that redrew only a little of the screen.
    pub(crate) fn observe(&mut self, lane: Lane, scale: f32, gpu: Duration, whole: bool) {
        let Resolution::UpTo(reduced) = self.resolution else {
            return;
        };
        let drew = (lane, scale.to_bits());
        if self.last != Some(drew) {
            self.last = Some(drew);
            self.settle = SETTLE;
        }
        // A frame drawn at a scale the lane has since left (the lane of a
        // frame is only known once it is planned) says nothing about it.
        if scale.to_bits() != self.scale(lane).to_bits() {
            return;
        }
        if self.settle > 0 {
            self.settle -= 1;
            return;
        }
        if gpu.is_zero() {
            return;
        }
        let interval = self.interval;
        if self.lane(lane).observe(gpu, interval, reduced, whole) {
            self.save();
        }
    }

    /// Start from what an earlier launch found on this device. `file` is the
    /// route's; this answer goes in one beside it.
    pub(crate) fn remember(&mut self, file: Option<PathBuf>, key: String) {
        if !matches!(self.resolution, Resolution::UpTo(_)) {
            return;
        }
        let Some(file) = file.map(|f| f.with_extension("resolution.txt")) else {
            return;
        };
        if let Ok(text) = std::fs::read_to_string(&file) {
            let is = |line: &str| text.lines().any(|l| l == line);
            if is(&format!("key={key}")) {
                self.flat.reduced = is("flat=reduced");
                self.layered.reduced = is("layered=reduced");
            }
        }
        self.memory = Some((file, key));
    }

    fn save(&self) {
        let Some((file, key)) = &self.memory else {
            return;
        };
        let word = |lane: &LaneState| if lane.reduced { "reduced" } else { "full" };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Losing it costs the next launch its head start, no more.
        let _ = std::fs::write(
            file,
            format!(
                "key={key}\nflat={}\nlayered={}\n",
                word(&self.flat),
                word(&self.layered)
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn us(v: u64) -> Duration {
        Duration::from_micros(v)
    }

    fn at(hz: f64, resolution: Resolution) -> ResolutionChooser {
        let mut c = ResolutionChooser::new(resolution);
        c.set_interval(Duration::from_secs_f64(1.0 / hz));
        c
    }

    /// Draw `frames` of `lane` on a GPU that takes `full` or `reduced`;
    /// returns how many were drawn reduced.
    fn draw(
        c: &mut ResolutionChooser,
        lane: Lane,
        frames: usize,
        full: Duration,
        reduced: Duration,
    ) -> usize {
        let mut soft = 0;
        for _ in 0..frames {
            let scale = c.scale(lane);
            soft += usize::from(scale < 1.0);
            c.observe(lane, scale, if scale < 1.0 { reduced } else { full }, true);
        }
        soft
    }

    #[test]
    fn a_phone_that_makes_its_frames_is_never_shown_a_soft_one() {
        let mut c = at(120.0, Resolution::UpTo(0.75));
        assert_eq!(
            draw(&mut c, Lane::Flat, 50_000, us(8_000), us(5_000)),
            0,
            "8.0 ms is inside 120 Hz"
        );
    }

    #[test]
    fn one_that_cannot_steps_down_and_stays() {
        let mut c = at(60.0, Resolution::UpTo(0.75));
        draw(&mut c, Lane::Flat, 300, us(29_000), us(15_000));
        assert_eq!(c.scale(Lane::Flat), 0.75);
        assert_eq!(
            draw(&mut c, Lane::Flat, 20_000, us(29_000), us(15_000)),
            20_000
        );
        // The other kind of frame was never slow.
        assert_eq!(c.scale(Lane::Layered), 1.0);
    }

    /// The Galaxy A35 as it was: the reduced frame, with its enlarging copy,
    /// is no faster than the direct one it replaces.
    #[test]
    fn a_softer_picture_that_buys_nothing_is_put_back() {
        let mut c = at(120.0, Resolution::UpTo(0.75));
        let soft = draw(&mut c, Lane::Flat, 60_000, us(9_300), us(8_900));
        assert_eq!(c.scale(Lane::Flat), 1.0);
        // A trial is about a third of a second; they thin out.
        assert!(soft > 0 && soft < 60_000 / 100, "{soft} soft frames");
    }

    #[test]
    fn a_heavy_moment_is_not_a_limit() {
        let mut c = at(60.0, Resolution::UpTo(0.75));
        for _ in 0..50 {
            assert_eq!(draw(&mut c, Lane::Flat, 40, us(25_000), us(12_000)), 0);
            assert_eq!(draw(&mut c, Lane::Flat, 80, us(9_000), us(6_000)), 0);
        }
    }

    #[test]
    fn lighter_content_goes_back_up_and_a_screen_on_the_edge_does_not_alternate() {
        let mut c = at(60.0, Resolution::UpTo(0.75));
        draw(&mut c, Lane::Layered, 300, us(29_000), us(15_000));
        assert_eq!(c.scale(Lane::Layered), 0.75);
        draw(&mut c, Lane::Layered, 2_000, us(8_000), us(6_000));
        assert_eq!(c.scale(Lane::Layered), 1.0);
        // On the edge: too slow at full size, and light enough reduced to
        // look as if it would fit.
        let mut changes = 0;
        let mut was = c.scale(Lane::Layered);
        for _ in 0..100_000 {
            draw(&mut c, Lane::Layered, 1, us(18_000), us(6_000));
            let now = c.scale(Lane::Layered);
            changes += usize::from(now.to_bits() != was.to_bits());
            was = now;
        }
        assert!(changes <= 20, "{changes} changes in 100,000 frames");
    }

    #[test]
    fn a_fixed_scale_and_full_resolution_listen_to_nothing() {
        for (resolution, scale) in [(Resolution::Fixed(0.5), 0.5), (Resolution::Full, 1.0)] {
            let mut c = at(60.0, resolution);
            for gpu in [us(40_000), us(1_000)] {
                for _ in 0..5_000 {
                    c.observe(Lane::Flat, scale, gpu, true);
                }
                assert_eq!(c.scale(Lane::Flat), scale);
                assert_eq!(c.scale(Lane::Layered), scale);
            }
        }
    }

    /// The Redmi Note 7's live list: a twelfth of the screen a frame, and the
    /// GPU over its time all the same. Those frames must be able to step it
    /// down, and however cheap they get, never back up.
    #[test]
    fn small_frames_can_step_down_and_never_up() {
        let mut c = at(60.0, Resolution::UpTo(0.75));
        let small = |c: &mut ResolutionChooser, frames: usize, full, reduced| {
            for _ in 0..frames {
                let scale = c.scale(Lane::Flat);
                let gpu = if scale < 1.0 { reduced } else { full };
                c.observe(Lane::Flat, scale, gpu, false);
            }
        };
        small(&mut c, 300, us(19_200), us(13_000));
        assert_eq!(c.scale(Lane::Flat), 0.75);
        small(&mut c, 50_000, us(1_000), us(500));
        assert_eq!(c.scale(Lane::Flat), 0.75);
        draw(&mut c, Lane::Flat, 2_000, us(8_000), us(6_000));
        assert_eq!(c.scale(Lane::Flat), 1.0);
    }

    #[test]
    fn no_gpu_clock_no_change() {
        let mut c = at(120.0, Resolution::UpTo(0.75));
        assert_eq!(
            draw(&mut c, Lane::Flat, 5_000, Duration::ZERO, Duration::ZERO),
            0
        );
    }

    #[test]
    fn the_answer_is_kept_for_the_next_launch_on_the_same_gpu() {
        let dir = std::env::temp_dir().join(format!("vieww-gpu-resolution-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("gpu-route-test.txt");
        let mut first = at(60.0, Resolution::UpTo(0.75));
        first.remember(Some(file.clone()), "redmi".into());
        draw(&mut first, Lane::Flat, 300, us(29_000), us(15_000));
        let mut second = at(60.0, Resolution::UpTo(0.75));
        second.remember(Some(file.clone()), "redmi".into());
        assert_eq!(second.scale(Lane::Flat), 0.75);
        assert_eq!(second.scale(Lane::Layered), 1.0);
        let mut other = at(60.0, Resolution::UpTo(0.75));
        other.remember(Some(file), "another-gpu".into());
        assert_eq!(other.scale(Lane::Flat), 1.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
