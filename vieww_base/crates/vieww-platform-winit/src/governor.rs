//! Quality that follows the frames this device actually draws.
//!
//! # Why
//!
//! A tier (`crate::device_tier`) is a guess made from RAM and cores before the
//! first frame, and it says so itself: "the GPU is *not* probed". A desktop
//! with 16 GB and a software rasterizer reads High. The reference laptop (an
//! i5-7200U) reads whatever its RAM says and misses 16.7 ms on a glass
//! fixture. The cadence (`crate::cadence`) already trades the frame *rate* on
//! evidence; nothing traded what a frame is asked to *draw*. This does, so an
//! interface keeps its pace on graphics nobody measured in advance.
//!
//! # The levels
//!
//! Each level names what it gives up, cheapest loss first:
//!
//! | level | gives up |
//! |---|---|
//! | [`Full`](QualityLevel::Full) | nothing: the tier's own profile |
//! | [`Lean`](QualityLevel::Lean) | blur, blurred shadows, fade layers, idle motion |
//! | [`Still`](QualityLevel::Still) | also travel: panes and pages arrive in place |
//!
//! Resolution is never traded here. On a desktop it never is
//! (`vieww_foundation::quality`), and on a phone it is the tier's own decision.
//!
//! # The evidence
//!
//! Only **continuous** frames count: ones the loop owed while it never slept,
//! which is an animation or a scroll. A frame drawn after an idle second says
//! nothing about pace. They are judged [`WINDOW`] at a time, on the frame's
//! own work with the display's waits taken out (the number
//! [`FrameLog::work_samples`](crate::FrameLog::work_samples) reports).
//!
//! - **Down** when more than [`LATE_SHARE`] of a window's frames ran past the
//!   budget, [`DOWN_WINDOWS`] windows in a row; or at once when more than
//!   [`STALL_SHARE`] of one window did.
//! - **Straight to still** after [`HOPELESS_RUN`] frames in a row that each
//!   took more than [`HOPELESS`] times the budget. Dropping effects buys back
//!   about a fifth of a frame (measured: a pane sliding in the studio, 51.6 ms
//!   with them and 41.5 without, on two cores at 1440x900). A device three
//!   times over is not a fifth away from on time, and should stop travelling
//!   after one bad slide, not five.
//! - **Up** when the 90th-percentile frame of [`UP_WINDOWS`] windows in a row
//!   fits in [`UP_HEADROOM`] of the budget. The step lands on the next quiet
//!   frame, not mid-animation: a shadow that softens while a pane is moving
//!   is a flicker, and one that is soft when the next gesture begins is not.
//! - A step up that is undone within [`PROBE_FAILED_WITHIN`] windows was a
//!   failed probe, and doubles how long the next one waits, up to
//!   [`UP_WINDOWS_MAX`]. The same rule `crate::cadence` uses for its rate, and
//!   for the same reason: a device at its limit should not oscillate.
//!
//! The first [`WARM_UP`] continuous frames of a run are not judged. They lay
//! out, shape and cache for the first time, and say nothing about the second
//! minute. (The same count `crate::rasterizer_choice` skips.)
//!
//! # What else it listens to
//!
//! [`Conditions`], read from `crate::power` and `crate::thermal` every
//! [`POLL`](crate::power::POLL) on a frame that is being drawn anyway:
//!
//! | condition | effect |
//! |---|---|
//! | on battery | idle (ambient) motion stops |
//! | saving power, or running hot | never above [`Lean`](QualityLevel::Lean) |
//!
//! # A person's choice wins
//!
//! [`QualityChoice::Pinned`] holds one level whatever is measured, for a
//! settings screen and for an A/B run (`VIEWW_QUALITY=full|lean|still`).
//!
//! # Use
//!
//! ```no_run
//! # use vieww_platform_winit::{App, QualityGovernor};
//! let quality = QualityGovernor::new();
//! App::new()
//!     .govern_quality(&quality)
//!     .run(move |_driver| { /* widgets read `QualityProfile` as before */ })
//!     .unwrap();
//! ```

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::time::{Duration, Instant};

use vieww_foundation::QualityProfile;
use vieww_render::WindowKey;

use crate::power::{power_reading, POLL};
use crate::stats::FrameLog;
use crate::App;

/// Continuous frames judged together: half a second at 60 Hz.
pub const WINDOW: usize = 30;
/// More than this share of a window past the budget makes it a late window.
pub const LATE_SHARE: f32 = 0.25;
/// Late windows in a row before a step down: a second of it, not a hiccup.
pub const DOWN_WINDOWS: u32 = 2;
/// More than this share of one window past the budget steps down at once.
pub const STALL_SHARE: f32 = 0.6;
/// A window is easy when its 90th-percentile frame fits in this share of the
/// budget: half, so what was given up has room to come back.
pub const UP_HEADROOM: f32 = 0.5;
/// Easy windows in a row before a step up.
pub const UP_WINDOWS: u32 = 8;
/// The longest a step up is ever made to wait, in easy windows.
pub const UP_WINDOWS_MAX: u32 = 256;
/// A step up undone within this many windows was a failed probe.
pub const PROBE_FAILED_WITHIN: u32 = 6;
/// Continuous frames at the start of a run that are not judged.
pub const WARM_UP: u32 = 20;
/// A frame that took more than this many budgets is hopeless: no effect
/// given up would have put it on time.
pub const HOPELESS: f32 = 2.5;
/// Hopeless frames in a row before travel stops outright.
pub const HOPELESS_RUN: u32 = 10;

/// How much of its profile a device is being asked to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QualityLevel {
    /// Effects off, and panes and pages arrive in place.
    Still,
    /// Effects off: no blur, hard shadows, no fade layers, no idle motion.
    Lean,
    /// The tier's own profile.
    Full,
}

impl QualityLevel {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Still => "still",
            Self::Lean => "lean",
            Self::Full => "full",
        }
    }

    /// The level a name means, as `VIEWW_QUALITY` and a settings file spell it.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "still" => Some(Self::Still),
            "lean" => Some(Self::Lean),
            "full" => Some(Self::Full),
            _ => None,
        }
    }
}

impl fmt::Display for QualityLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What the machine says about itself, beyond its frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Conditions {
    /// Drawing from a battery.
    pub on_battery: bool,
    /// The OS is saving power, or the battery is nearly empty.
    pub saving_power: bool,
    /// The OS reports serious thermal pressure.
    pub hot: bool,
}

/// Who decides the level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum QualityChoice {
    /// The governor, from the frames and the conditions.
    #[default]
    Automatic,
    /// A person (or a measurement) chose this level; nothing moves it.
    Pinned(QualityLevel),
}

impl QualityChoice {
    /// `auto`, `full`, `lean` or `still`. Anything else is `None`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim();
        if name.eq_ignore_ascii_case("auto") || name.eq_ignore_ascii_case("automatic") {
            return Some(Self::Automatic);
        }
        QualityLevel::from_name(name).map(Self::Pinned)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Automatic => "auto",
            Self::Pinned(level) => level.name(),
        }
    }
}

/// Why the level is what it is, for a settings screen to say in a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityReason {
    /// Nothing is holding it down.
    Unconstrained,
    /// A person pinned it.
    Chosen,
    /// Frames were running past their budget.
    LateFrames,
    /// The OS is saving power or the battery is nearly empty.
    SavingPower,
    /// The machine is running hot.
    Hot,
}

/// The policy alone: frames and conditions in, a level out. No clock, no
/// window, nothing platform-shaped, so every rule above is a unit test.
#[derive(Debug, Clone)]
pub struct Governor {
    base: QualityProfile,
    choice: QualityChoice,
    conditions: Conditions,
    /// What the frames have settled on.
    measured: QualityLevel,
    /// Each judged frame's work as a share of its budget.
    shares: [f32; WINDOW],
    filled: usize,
    warm_up: u32,
    late_run: u32,
    easy_run: u32,
    need_easy: u32,
    /// Judged frames in a row that were each [`HOPELESS`].
    hopeless_run: u32,
    /// Windows closed since the last step up, while it is still on probation.
    since_up: Option<u32>,
    /// A step up is earned and waiting for a quiet frame to land on.
    pending_up: bool,
}

impl Governor {
    /// A governor over `base`: the tier's profile on this class of device,
    /// which is also the most it will ever publish.
    #[must_use]
    pub const fn new(base: QualityProfile) -> Self {
        Self {
            base,
            choice: QualityChoice::Automatic,
            conditions: Conditions {
                on_battery: false,
                saving_power: false,
                hot: false,
            },
            measured: QualityLevel::Full,
            shares: [0.0; WINDOW],
            filled: 0,
            warm_up: WARM_UP,
            late_run: 0,
            easy_run: 0,
            need_easy: UP_WINDOWS,
            hopeless_run: 0,
            since_up: None,
            pending_up: false,
        }
    }

    /// The level in force: the choice if one is pinned, otherwise what the
    /// frames settled on, capped by the conditions.
    #[must_use]
    pub fn level(&self) -> QualityLevel {
        match self.choice {
            QualityChoice::Pinned(level) => level,
            QualityChoice::Automatic => self.measured.min(self.cap()),
        }
    }

    const fn cap(&self) -> QualityLevel {
        if self.conditions.saving_power || self.conditions.hot {
            QualityLevel::Lean
        } else {
            QualityLevel::Full
        }
    }

    /// Why [`level`](Self::level) is what it is.
    #[must_use]
    pub fn reason(&self) -> QualityReason {
        if matches!(self.choice, QualityChoice::Pinned(_)) {
            return QualityReason::Chosen;
        }
        if self.measured <= self.cap() {
            return if self.measured == QualityLevel::Full {
                QualityReason::Unconstrained
            } else {
                QualityReason::LateFrames
            };
        }
        if self.conditions.saving_power {
            QualityReason::SavingPower
        } else {
            QualityReason::Hot
        }
    }

    /// The profile to publish.
    #[must_use]
    pub fn profile(&self) -> QualityProfile {
        let level = self.level();
        let mut profile = self.base;
        if level <= QualityLevel::Lean {
            profile = profile.without_effects();
        }
        if level == QualityLevel::Still {
            profile.layer_motion = false;
        }
        // Idle motion is the one thing a battery pays for with nobody
        // watching. A pinned level is a person's word and is left alone.
        if self.choice == QualityChoice::Automatic && self.conditions.on_battery {
            profile.ambient_motion = false;
        }
        profile
    }

    #[must_use]
    pub const fn choice(&self) -> QualityChoice {
        self.choice
    }

    #[must_use]
    pub const fn conditions(&self) -> Conditions {
        self.conditions
    }

    /// Pin a level, or hand the decision back. `true` if the profile changed.
    pub fn choose(&mut self, choice: QualityChoice) -> bool {
        let before = self.profile();
        self.choice = choice;
        self.profile() != before
    }

    /// Tell it what the machine says. `true` if the profile changed.
    pub fn set_conditions(&mut self, conditions: Conditions) -> bool {
        let before = self.profile();
        self.conditions = conditions;
        self.profile() != before
    }

    /// One presented frame: its own `work` (waits taken out), the `budget` it
    /// was drawn against, and whether the loop owed it the whole time.
    /// `true` if the profile changed.
    pub fn observe(&mut self, work: Duration, budget: Duration, continuous: bool) -> bool {
        if matches!(self.choice, QualityChoice::Pinned(_)) {
            return false;
        }
        if !continuous {
            // A quiet frame: the first of whatever happens next. This is
            // where an earned step up lands.
            return self.pending_up && self.step_up();
        }
        if self.warm_up > 0 {
            self.warm_up -= 1;
            return false;
        }
        if budget.is_zero() {
            return false;
        }
        let share = work.as_secs_f32() / budget.as_secs_f32();
        if share > HOPELESS {
            self.hopeless_run += 1;
            if self.hopeless_run >= HOPELESS_RUN && self.measured > QualityLevel::Still {
                return self.stop_travelling();
            }
        } else {
            self.hopeless_run = 0;
        }
        self.shares[self.filled] = share;
        self.filled += 1;
        if self.filled < WINDOW {
            return false;
        }
        self.close_window()
    }

    fn close_window(&mut self) -> bool {
        self.filled = 0;
        let late = self.shares.iter().filter(|share| **share > 1.0).count();
        #[expect(
            clippy::cast_precision_loss,
            reason = "a count out of thirty, as a share"
        )]
        let late = late as f32 / WINDOW as f32;
        let mut sorted = self.shares;
        sorted.sort_by(f32::total_cmp);
        let p90 = sorted[(WINDOW * 9).div_ceil(10) - 1];

        // A step up that has survived its probation was right.
        if let Some(windows) = &mut self.since_up {
            *windows += 1;
            if *windows > PROBE_FAILED_WITHIN {
                self.since_up = None;
                self.need_easy = UP_WINDOWS;
            }
        }

        if late > STALL_SHARE {
            return self.step_down();
        }
        if late > LATE_SHARE {
            self.easy_run = 0;
            self.pending_up = false;
            self.late_run += 1;
            return self.late_run >= DOWN_WINDOWS && self.step_down();
        }
        self.late_run = 0;
        if p90 <= UP_HEADROOM {
            self.easy_run += 1;
            if self.easy_run >= self.need_easy && self.measured < QualityLevel::Full {
                self.pending_up = true;
            }
        } else {
            self.easy_run = 0;
            self.pending_up = false;
        }
        false
    }

    /// Straight to [`QualityLevel::Still`]: the frames are too far over for
    /// the step in between to matter.
    fn stop_travelling(&mut self) -> bool {
        self.filled = 0;
        self.hopeless_run = 0;
        self.late_run = 0;
        self.easy_run = 0;
        self.pending_up = false;
        if self.since_up.take().is_some() {
            self.need_easy = (self.need_easy * 2).min(UP_WINDOWS_MAX);
        }
        let before = self.profile();
        self.measured = QualityLevel::Still;
        self.profile() != before
    }

    fn step_down(&mut self) -> bool {
        self.late_run = 0;
        self.easy_run = 0;
        self.pending_up = false;
        if self.since_up.take().is_some() {
            // The probe failed: wait twice as long before the next.
            self.need_easy = (self.need_easy * 2).min(UP_WINDOWS_MAX);
        }
        let next = match self.measured {
            // A profile with no effects has nothing to give up but travel.
            QualityLevel::Full if self.base.has_effects() => QualityLevel::Lean,
            QualityLevel::Full | QualityLevel::Lean => QualityLevel::Still,
            QualityLevel::Still => return false,
        };
        let before = self.profile();
        self.measured = next;
        self.profile() != before
    }

    fn step_up(&mut self) -> bool {
        self.pending_up = false;
        self.easy_run = 0;
        let next = match self.measured {
            QualityLevel::Still if self.base.has_effects() => QualityLevel::Lean,
            QualityLevel::Still | QualityLevel::Lean => QualityLevel::Full,
            QualityLevel::Full => return false,
        };
        self.since_up = Some(0);
        let before = self.profile();
        self.measured = next;
        self.profile() != before
    }

    /// The level and why, in one line, for a diagnostic.
    #[must_use]
    pub fn status_line(&self) -> String {
        let why = match self.reason() {
            QualityReason::Unconstrained => "frames are on time",
            QualityReason::Chosen => "chosen",
            QualityReason::LateFrames => "frames were late",
            QualityReason::SavingPower => "saving power",
            QualityReason::Hot => "running hot",
        };
        let mut line = format!("quality {} ({why})", self.level());
        if self.choice == QualityChoice::Automatic && self.conditions.on_battery {
            line += ", on battery: idle motion off";
        }
        line
    }
}

struct Installed {
    governor: Governor,
    /// [`FrameLog::frames`] when the last frame was observed, so a frame is
    /// fed once however often the hook runs.
    seen: u64,
    asked: Option<Instant>,
}

/// A governor an application installs with [`App::govern_quality`] and keeps
/// a handle on, to show the level in its settings and to let a person pin it.
///
/// Cheap to clone; every clone is the same governor.
#[derive(Clone)]
pub struct QualityGovernor {
    inner: Rc<RefCell<Installed>>,
}

impl fmt::Debug for QualityGovernor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QualityGovernor")
            .field("status", &self.status_line())
            .finish()
    }
}

impl Default for QualityGovernor {
    fn default() -> Self {
        Self::new()
    }
}

impl QualityGovernor {
    /// A governor over this device's own profile. `VIEWW_QUALITY`
    /// (`auto`, `full`, `lean`, `still`) pins a level for a measurement.
    #[must_use]
    pub fn new() -> Self {
        let governor = Self::over(crate::device_tier::default_quality_profile());
        if let Some(choice) = std::env::var("VIEWW_QUALITY")
            .ok()
            .as_deref()
            .and_then(QualityChoice::from_name)
        {
            governor.choose(choice);
        }
        governor
    }

    /// A governor over `base`, for a test or an app with a profile of its own.
    #[must_use]
    pub fn over(base: QualityProfile) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Installed {
                governor: Governor::new(base),
                seen: 0,
                asked: None,
            })),
        }
    }

    #[must_use]
    pub fn level(&self) -> QualityLevel {
        self.inner.borrow().governor.level()
    }

    #[must_use]
    pub fn reason(&self) -> QualityReason {
        self.inner.borrow().governor.reason()
    }

    #[must_use]
    pub fn profile(&self) -> QualityProfile {
        self.inner.borrow().governor.profile()
    }

    #[must_use]
    pub fn choice(&self) -> QualityChoice {
        self.inner.borrow().governor.choice()
    }

    #[must_use]
    pub fn conditions(&self) -> Conditions {
        self.inner.borrow().governor.conditions()
    }

    /// Pin a level, or hand the decision back. The next frame draws under it.
    pub fn choose(&self, choice: QualityChoice) {
        self.inner.borrow_mut().governor.choose(choice);
    }

    #[must_use]
    pub fn status_line(&self) -> String {
        self.inner.borrow().governor.status_line()
    }

    /// The per-frame half: feed the newest frame, and ask the machine about
    /// itself when it is due.
    fn watch(&self, log: &FrameLog) {
        // One window's pace decides. A second window (an inspector) shares
        // the device and the answer.
        if log.window() != WindowKey::PRIMARY {
            return;
        }
        let Ok(mut inner) = self.inner.try_borrow_mut() else {
            return;
        };
        let now = Instant::now();
        if inner
            .asked
            .is_none_or(|asked| now.duration_since(asked) >= POLL)
        {
            inner.asked = Some(now);
            let power = power_reading();
            let conditions = Conditions {
                on_battery: power.on_battery == Some(true),
                saving_power: power.saving(),
                hot: running_hot(),
            };
            inner.governor.set_conditions(conditions);
        }
        if log.frames() == inner.seen {
            return;
        }
        inner.seen = log.frames();
        if let Some(frame) = log.last_frame() {
            inner.governor.observe(
                frame.work.saturating_sub(frame.wait),
                log.budget(),
                frame.continuous,
            );
        }
    }
}

/// Whether the OS reports serious thermal pressure. Android's status from
/// "severe" up; elsewhere nothing is claimed.
fn running_hot() -> bool {
    crate::thermal::thermal_reading()
        .status
        .is_some_and(|status| status >= 3)
}

impl App {
    /// Let `governor` set the quality profile from the frames this device
    /// draws, the power it is on and what a person chose.
    ///
    /// Widgets need no change: they read
    /// [`QualityProfile`](vieww_foundation::QualityProfile) from the tree as
    /// before, and only the ones that read it rebuild when a level changes.
    /// See [`crate::governor`](mod@crate::governor) for the rules.
    ///
    /// It adds no frames. The governor watches the frames the application
    /// draws anyway and publishes before the next one is built; an idle
    /// window stays idle.
    #[must_use]
    pub fn govern_quality(self, governor: &QualityGovernor) -> Self {
        let (watch, apply) = (governor.clone(), governor.clone());
        self.on_frame(move |log| watch.watch(log))
            .before_frame(move |driver| {
                driver.set_quality(apply.profile());
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUDGET: Duration = Duration::from_micros(16_667);

    fn warmed(base: QualityProfile) -> Governor {
        let mut governor = Governor::new(base);
        for _ in 0..WARM_UP {
            governor.observe(BUDGET * 3, BUDGET, true);
        }
        governor
    }

    /// Feed `windows` whole windows in which `late` of every [`WINDOW`]
    /// frames take twice the budget and the rest take `share` of it.
    fn feed(governor: &mut Governor, windows: u32, late: usize, share: f32) -> bool {
        let mut changed = false;
        for _ in 0..windows {
            for i in 0..WINDOW {
                let work = if i < late {
                    BUDGET * 2
                } else {
                    BUDGET.mul_f32(share)
                };
                changed |= governor.observe(work, BUDGET, true);
            }
        }
        changed
    }

    fn quiet(governor: &mut Governor) -> bool {
        governor.observe(Duration::from_millis(2), BUDGET, false)
    }

    #[test]
    fn frames_on_time_keep_everything() {
        let mut governor = warmed(QualityProfile::HIGH);
        assert!(!feed(&mut governor, 40, 0, 0.7));
        assert_eq!(governor.level(), QualityLevel::Full);
        assert_eq!(governor.profile(), QualityProfile::HIGH);
        assert_eq!(governor.reason(), QualityReason::Unconstrained);
    }

    #[test]
    fn the_first_frames_of_a_run_are_not_judged() {
        // `warmed` feeds WARM_UP frames at three times the budget.
        let governor = warmed(QualityProfile::HIGH);
        assert_eq!(governor.level(), QualityLevel::Full);
    }

    #[test]
    fn a_hiccup_changes_nothing() {
        let mut governor = warmed(QualityProfile::HIGH);
        // One late window among good ones, and a few late frames in each.
        assert!(!feed(&mut governor, 1, 12, 0.7));
        assert!(!feed(&mut governor, 3, 3, 0.7));
        assert!(!feed(&mut governor, 1, 12, 0.7));
        assert_eq!(governor.level(), QualityLevel::Full);
    }

    #[test]
    fn a_second_of_late_frames_drops_the_effects_then_the_travel() {
        let mut governor = warmed(QualityProfile::HIGH);
        assert!(!feed(&mut governor, 1, 10, 0.9));
        assert!(feed(&mut governor, 1, 10, 0.9), "the second late window");
        assert_eq!(governor.level(), QualityLevel::Lean);
        assert_eq!(governor.reason(), QualityReason::LateFrames);
        let lean = governor.profile();
        assert!(!lean.has_effects());
        assert!(lean.layer_motion, "travel is the last thing to go");
        assert_eq!(lean.resolution_scale, QualityProfile::HIGH.resolution_scale);

        assert!(feed(&mut governor, 2, 10, 0.9));
        assert_eq!(governor.level(), QualityLevel::Still);
        assert!(!governor.profile().layer_motion);

        // There is nothing below Still.
        assert!(!feed(&mut governor, 6, 30, 0.9));
        assert_eq!(governor.level(), QualityLevel::Still);
    }

    #[test]
    fn a_run_of_hopeless_frames_stops_travel_after_one_bad_slide() {
        let mut governor = warmed(QualityProfile::HIGH);
        // Three times the budget, as a pane slide costs on two slow cores.
        for i in 0..HOPELESS_RUN {
            let changed = governor.observe(BUDGET * 3, BUDGET, true);
            assert_eq!(changed, i + 1 == HOPELESS_RUN, "frame {i}");
        }
        assert_eq!(governor.level(), QualityLevel::Still);
        assert!(!governor.profile().layer_motion);
        assert!(!governor.profile().has_effects());
        assert_eq!(governor.reason(), QualityReason::LateFrames);

        // A slow frame here and there is not a run.
        let mut governor = warmed(QualityProfile::HIGH);
        for _ in 0..(HOPELESS_RUN * 3) {
            governor.observe(BUDGET * 3, BUDGET, true);
            governor.observe(BUDGET / 2, BUDGET, true);
            governor.observe(BUDGET / 2, BUDGET, true);
            governor.observe(BUDGET / 2, BUDGET, true);
        }
        assert!(governor.level() > QualityLevel::Still);
    }

    #[test]
    fn a_stall_steps_down_at_once() {
        let mut governor = warmed(QualityProfile::HIGH);
        assert!(feed(&mut governor, 1, 20, 0.9));
        assert_eq!(governor.level(), QualityLevel::Lean);
    }

    #[test]
    fn a_profile_with_no_effects_goes_straight_to_still() {
        let mut governor = warmed(QualityProfile::LOW);
        assert!(feed(&mut governor, 2, 10, 0.9));
        assert_eq!(governor.level(), QualityLevel::Still);
        // And comes straight back.
        feed(&mut governor, UP_WINDOWS, 0, 0.3);
        assert!(quiet(&mut governor));
        assert_eq!(governor.level(), QualityLevel::Full);
    }

    #[test]
    fn room_to_spare_brings_it_back_on_a_quiet_frame() {
        let mut governor = warmed(QualityProfile::HIGH);
        feed(&mut governor, 2, 10, 0.9);
        assert_eq!(governor.level(), QualityLevel::Lean);

        // On time but with no room: stays.
        assert!(!feed(&mut governor, 20, 0, 0.8));
        assert!(!quiet(&mut governor));
        assert_eq!(governor.level(), QualityLevel::Lean);

        // Half the budget free for long enough: earned, but not mid-motion.
        assert!(!feed(&mut governor, UP_WINDOWS, 0, 0.4));
        assert_eq!(governor.level(), QualityLevel::Lean);
        assert!(quiet(&mut governor), "lands on the quiet frame");
        assert_eq!(governor.level(), QualityLevel::Full);
        assert_eq!(governor.profile(), QualityProfile::HIGH);
    }

    #[test]
    fn a_failed_probe_waits_twice_as_long_next_time() {
        let mut governor = warmed(QualityProfile::HIGH);
        feed(&mut governor, 2, 10, 0.9);
        feed(&mut governor, UP_WINDOWS, 0, 0.4);
        assert!(quiet(&mut governor));
        assert_eq!(governor.level(), QualityLevel::Full);

        // Full was too much after all.
        assert!(feed(&mut governor, 2, 10, 0.9));
        assert_eq!(governor.level(), QualityLevel::Lean);

        // The old wait is no longer enough…
        feed(&mut governor, UP_WINDOWS, 0, 0.4);
        assert!(!quiet(&mut governor));
        assert_eq!(governor.level(), QualityLevel::Lean);
        // …twice it is.
        feed(&mut governor, UP_WINDOWS, 0, 0.4);
        assert!(quiet(&mut governor));
        assert_eq!(governor.level(), QualityLevel::Full);

        // A probe that holds forgives the doubling.
        feed(&mut governor, PROBE_FAILED_WITHIN + 1, 0, 0.7);
        feed(&mut governor, 2, 10, 0.9);
        feed(&mut governor, UP_WINDOWS, 0, 0.4);
        assert!(quiet(&mut governor));
        assert_eq!(governor.level(), QualityLevel::Full);
    }

    #[test]
    fn idle_frames_are_not_evidence() {
        let mut governor = warmed(QualityProfile::HIGH);
        for _ in 0..(WINDOW * 4) {
            assert!(!governor.observe(BUDGET * 5, BUDGET, false));
        }
        assert_eq!(governor.level(), QualityLevel::Full);
    }

    #[test]
    fn saving_power_caps_at_lean_and_a_battery_stops_idle_motion() {
        let mut governor = Governor::new(QualityProfile::HIGH);
        assert!(governor.set_conditions(Conditions {
            on_battery: true,
            ..Conditions::default()
        }));
        let on_battery = governor.profile();
        assert!(!on_battery.ambient_motion);
        assert!(on_battery.shadow_blur, "a battery alone keeps the effects");
        assert_eq!(governor.level(), QualityLevel::Full);

        assert!(governor.set_conditions(Conditions {
            on_battery: true,
            saving_power: true,
            hot: false,
        }));
        assert_eq!(governor.level(), QualityLevel::Lean);
        assert_eq!(governor.reason(), QualityReason::SavingPower);
        assert!(!governor.profile().has_effects());

        // Plugged back in: everything returns, with no probe to wait for.
        assert!(governor.set_conditions(Conditions::default()));
        assert_eq!(governor.profile(), QualityProfile::HIGH);

        assert!(governor.set_conditions(Conditions {
            hot: true,
            ..Conditions::default()
        }));
        assert_eq!(governor.reason(), QualityReason::Hot);
    }

    #[test]
    fn a_pinned_level_ignores_the_frames_and_the_battery() {
        let mut governor = warmed(QualityProfile::HIGH);
        assert!(!governor.choose(QualityChoice::Pinned(QualityLevel::Full)));
        governor.set_conditions(Conditions {
            on_battery: true,
            saving_power: true,
            hot: true,
        });
        assert!(!feed(&mut governor, 10, 30, 2.0));
        assert_eq!(governor.level(), QualityLevel::Full);
        assert_eq!(governor.profile(), QualityProfile::HIGH);
        assert_eq!(governor.reason(), QualityReason::Chosen);

        assert!(governor.choose(QualityChoice::Pinned(QualityLevel::Still)));
        assert!(!governor.profile().layer_motion);

        // Handing it back returns to what the conditions allow.
        assert!(governor.choose(QualityChoice::Automatic));
        assert_eq!(governor.level(), QualityLevel::Lean);
    }

    #[test]
    fn names_round_trip() {
        for level in [QualityLevel::Still, QualityLevel::Lean, QualityLevel::Full] {
            assert_eq!(QualityLevel::from_name(level.name()), Some(level));
            assert_eq!(
                QualityChoice::from_name(level.name()),
                Some(QualityChoice::Pinned(level))
            );
        }
        assert_eq!(
            QualityChoice::from_name(" AUTO "),
            Some(QualityChoice::Automatic)
        );
        assert_eq!(QualityChoice::from_name("ultra"), None);
    }

    #[test]
    fn the_status_line_says_the_level_and_why() {
        let mut governor = warmed(QualityProfile::HIGH);
        assert_eq!(governor.status_line(), "quality full (frames are on time)");
        feed(&mut governor, 2, 10, 0.9);
        assert_eq!(governor.status_line(), "quality lean (frames were late)");
        governor.set_conditions(Conditions {
            on_battery: true,
            ..Conditions::default()
        });
        assert_eq!(
            governor.status_line(),
            "quality lean (frames were late), on battery: idle motion off"
        );
    }

    /// The handle, driven the way the frame loop drives it.
    #[test]
    fn the_handle_feeds_each_frame_once() {
        let quality = QualityGovernor::over(QualityProfile::HIGH);
        let mut log = FrameLog::new(BUDGET, 1920 * 1080);
        // One window of frames at twice the budget is a stall: one step
        // down. Fed twice each, the same frames would be two windows and two
        // steps.
        let frames = WARM_UP as usize + WINDOW;
        let start = Instant::now();
        for i in 0..frames {
            #[expect(clippy::cast_possible_truncation, reason = "a few hundred frames")]
            let at = start + BUDGET * 2 * i as u32;
            log.record(None, BUDGET * 2, 1000, at, false);
            // The hook can run more than once before the next frame.
            quality.watch(&log);
            quality.watch(&log);
        }
        assert_eq!(quality.level(), QualityLevel::Lean);
        quality.choose(QualityChoice::Pinned(QualityLevel::Full));
        assert_eq!(quality.profile(), QualityProfile::HIGH);
    }
}
