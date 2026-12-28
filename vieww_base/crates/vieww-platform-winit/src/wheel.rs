//! A wheel notch that glides instead of jumping, and a trackpad scroll that
//! carries on after the fingers lift.
//!
//! # What was wrong
//!
//! A scroll reached the tree exactly as the platform reported it, in one
//! frame. Two of those reports are not what a hand expects:
//!
//! - **A mouse wheel notch** is "one line", which this crate makes 40 pixels
//!   (`crate::input`). Delivered whole, a list jumps 40 pixels between two
//!   frames and the eye has to find its place again. Every browser and every
//!   native toolkit spreads the same notch over a few frames.
//! - **A trackpad on Linux (Wayland)** reports the pixels the fingers moved
//!   and then that they lifted. macOS and Windows go on sending momentum
//!   after the lift; a Wayland compositor does not, because there it is the
//!   toolkit's job. Nothing here did it, so a flick stopped dead.
//!
//! # What this does
//!
//! It sits between the platform's wheel event and
//! [`FrameDriver::handle_scroll`](vieww_render::FrameDriver::handle_scroll),
//! and changes *when* pixels are delivered, never how many:
//!
//! - A line delta of at least [`COARSE_LINES`] is a notch. Its pixels are
//!   owed, and each frame hands out a share of what is owed
//!   ([`NOTCH_TAU`]): most of a notch is on screen within three frames and
//!   all of it within about nine. Notches that arrive while one is still
//!   owed add to it, so spinning a wheel fast scrolls fast. Reversing
//!   direction drops what was still owed the other way.
//! - A smaller line delta is already smooth (a Windows precision touchpad, a
//!   free-spinning wheel) and passes straight through.
//! - Pixel deltas pass straight through: the fingers are never behind the
//!   content. On a platform that sends no momentum of its own, the lift
//!   starts a glide at the speed the fingers had over their last
//!   [`VELOCITY_WINDOW`], decaying by friction ([`GLIDE_TAU`]). Fingers that
//!   rested before lifting ([`REST_BEFORE_LIFT`]) start none.
//!
//! A new scroll, a press, or content that will not move any further ends a
//! glide at once.
//!
//! `VIEWW_WHEEL=raw` delivers every report as it arrives, as before.
//!
//! # What it costs
//!
//! Frames only while something is owed or gliding, which are frames the
//! scroll would have asked for anyway. At rest it holds no time and asks for
//! nothing.

use std::time::Duration;

use vieww_foundation::Offset;

use crate::input::TouchPhase;

/// A line delta at least this large on either axis is a wheel notch.
pub(crate) const COARSE_LINES: f32 = 0.5;
/// The time constant of handing a notch out, in seconds. 45 ms: 30% of a
/// notch in the first 60 Hz frame, 95% inside 135 ms.
pub(crate) const NOTCH_TAU: f32 = 0.045;
/// Handed-out notch pixels are whole eighths, so their sum is the notch
/// exactly and a list comes to rest on the pixel it would have jumped to.
const GRAIN: f32 = 8.0;
/// The time constant of a glide's friction, in seconds.
pub(crate) const GLIDE_TAU: f32 = 0.30;
/// A lift slower than this (logical pixels a second) starts no glide.
pub(crate) const GLIDE_MIN: f32 = 180.0;
/// A glide slower than this has stopped.
pub(crate) const GLIDE_STOP: f32 = 24.0;
/// No glide starts faster than this, however the last samples read.
pub(crate) const GLIDE_MAX: f32 = 6000.0;
/// The stretch of finger movement a lift's speed is measured over.
pub(crate) const VELOCITY_WINDOW: Duration = Duration::from_millis(80);
/// Fingers still for this long before lifting were placed, not flicked.
pub(crate) const REST_BEFORE_LIFT: Duration = Duration::from_millis(60);
/// The frame time assumed for the first step after rest: a whole 60 Hz
/// frame, so the first frame of a notch is its largest and it only ever
/// slows from there.
const FIRST_STEP: f32 = 1.0 / 60.0;

/// Whether this platform leaves momentum to the application: true where a
/// trackpad's lift is the last thing the OS says about a scroll.
const fn platform_leaves_momentum_to_us() -> bool {
    cfg!(all(
        unix,
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "android"
        ))
    ))
}

/// One window's wheel state.
#[derive(Debug)]
pub(crate) struct Wheel {
    /// Where the scroll that is owed or gliding happened.
    at: Offset,
    /// Notch pixels not yet delivered.
    owed: Offset,
    /// The glide's velocity, logical pixels a second.
    glide: Offset,
    last_step: Option<Duration>,
    /// The fingers' last few movements, for the lift's speed.
    recent: Vec<(Duration, Offset)>,
    smooth: bool,
    glides: bool,
}

impl Wheel {
    pub(crate) fn new() -> Self {
        let raw = std::env::var("VIEWW_WHEEL").is_ok_and(|v| v.trim().eq_ignore_ascii_case("raw"));
        Self::with(!raw, !raw && platform_leaves_momentum_to_us())
    }

    /// `smooth`: ease notches. `glides`: carry a lifted pixel scroll on.
    pub(crate) fn with(smooth: bool, glides: bool) -> Self {
        Self {
            at: Offset::ZERO,
            owed: Offset::ZERO,
            glide: Offset::ZERO,
            last_step: None,
            recent: Vec::with_capacity(8),
            smooth,
            glides,
        }
    }

    /// Whether a frame is owed: pixels are still to be delivered.
    pub(crate) fn is_active(&self) -> bool {
        self.owed != Offset::ZERO || self.glide != Offset::ZERO
    }

    /// End a glide: a press landed, or the content will not move.
    pub(crate) fn stop_glide(&mut self) {
        self.glide = Offset::ZERO;
    }

    /// Drop everything owed and gliding.
    pub(crate) fn stop(&mut self) {
        self.owed = Offset::ZERO;
        self.stop_glide();
        self.last_step = None;
    }

    /// A report in lines at `at`, worth `line` logical pixels a line. Returns
    /// the pixels to deliver now; `None` when all of it was kept to be handed
    /// out by [`step`](Self::step).
    pub(crate) fn lines(&mut self, x: f32, y: f32, line: f32, at: Offset) -> Option<Offset> {
        let pixels = Offset::new(x * line, y * line);
        let coarse = x.abs() >= COARSE_LINES || y.abs() >= COARSE_LINES;
        if !self.smooth || !coarse {
            // Already smooth, or asked to be left alone. A new scroll still
            // ends a glide.
            self.stop_glide();
            return Some(pixels);
        }
        self.stop_glide();
        self.recent.clear();
        if !self.is_active() {
            self.last_step = None;
        }
        self.at = at;
        self.owed = Offset::new(
            carry(self.owed.dx, pixels.dx),
            carry(self.owed.dy, pixels.dy),
        );
        None
    }

    /// A report in logical pixels at `at`. Returns the pixels to deliver now
    /// (always the report itself: fingers are never delayed).
    pub(crate) fn pixels(
        &mut self,
        delta: Offset,
        phase: TouchPhase,
        at: Offset,
        now: Duration,
    ) -> Option<Offset> {
        match phase {
            TouchPhase::Started => {
                self.stop();
                self.recent.clear();
            }
            TouchPhase::Moved => {
                // Fingers back on the pad end a glide and whatever a wheel
                // still owed: the hand has taken over.
                self.stop();
            }
            TouchPhase::Ended => {
                if delta != Offset::ZERO {
                    self.note(now, delta);
                }
                let velocity = self.lift_velocity(now);
                self.recent.clear();
                if self.glides && velocity.distance() >= GLIDE_MIN {
                    self.at = at;
                    self.glide = clamp_speed(velocity, GLIDE_MAX);
                    self.last_step = Some(now);
                }
            }
            TouchPhase::Cancelled => {
                self.stop();
                self.recent.clear();
            }
        }
        if matches!(phase, TouchPhase::Started | TouchPhase::Moved) && delta != Offset::ZERO {
            self.note(now, delta);
        }
        (delta != Offset::ZERO).then_some(delta)
    }

    fn note(&mut self, now: Duration, delta: Offset) {
        if self.recent.len() == self.recent.capacity() {
            self.recent.remove(0);
        }
        self.recent.push((now, delta));
    }

    /// The fingers' speed as they lifted at `now`, from their last movements.
    fn lift_velocity(&self, now: Duration) -> Offset {
        let Some(&(last, _)) = self.recent.last() else {
            return Offset::ZERO;
        };
        if now.saturating_sub(last) > REST_BEFORE_LIFT {
            return Offset::ZERO;
        }
        let from = last.saturating_sub(VELOCITY_WINDOW);
        let mut window = self.recent.iter().filter(|(at, _)| *at >= from);
        // A delta covers the time since the sample before it, so the first
        // sample in the window marks where the clock starts and its own
        // movement is not counted.
        let Some(&(first, _)) = window.next() else {
            return Offset::ZERO;
        };
        let mut moved = Offset::ZERO;
        for (_, delta) in window {
            moved = Offset::new(moved.dx + delta.dx, moved.dy + delta.dy);
        }
        let span = (last - first).as_secs_f32();
        if span <= 0.0 {
            return Offset::ZERO;
        }
        Offset::new(moved.dx / span, moved.dy / span)
    }

    /// Advance to `now`. Returns where and how far to scroll this frame.
    pub(crate) fn step(&mut self, now: Duration) -> Option<(Offset, Offset)> {
        if !self.is_active() {
            self.last_step = None;
            return None;
        }
        let dt = self
            .last_step
            .map_or(FIRST_STEP, |last| now.saturating_sub(last).as_secs_f32())
            .clamp(0.001, 0.05);
        self.last_step = Some(now);

        let mut out = Offset::ZERO;
        if self.owed != Offset::ZERO {
            let share = 1.0 - (-dt / NOTCH_TAU).exp();
            let give = Offset::new(hand_out(self.owed.dx, share), hand_out(self.owed.dy, share));
            self.owed = Offset::new(self.owed.dx - give.dx, self.owed.dy - give.dy);
            out = give;
        }
        if self.glide != Offset::ZERO {
            out = Offset::new(out.dx + self.glide.dx * dt, out.dy + self.glide.dy * dt);
            let keep = (-dt / GLIDE_TAU).exp();
            self.glide = Offset::new(self.glide.dx * keep, self.glide.dy * keep);
            if self.glide.distance() < GLIDE_STOP {
                self.glide = Offset::ZERO;
            }
        }
        if !self.is_active() {
            self.last_step = None;
        }
        (out != Offset::ZERO).then_some((self.at, out))
    }
}

/// What is owed on one axis after `more` arrives: added when it goes the same
/// way, replacing what was owed when it reverses.
fn carry(owed: f32, more: f32) -> f32 {
    if more == 0.0 {
        owed
    } else if owed * more < 0.0 {
        more
    } else {
        owed + more
    }
}

/// This frame's part of `owed` on one axis: `share` of it in whole eighths of
/// a pixel, at least one eighth, and all of it once half a pixel or less is
/// left.
fn hand_out(owed: f32, share: f32) -> f32 {
    if owed.abs() <= 0.5 {
        return owed;
    }
    let give = ((owed * share) * GRAIN).round() / GRAIN;
    if give == 0.0 {
        (1.0 / GRAIN).copysign(owed)
    } else if give.abs() > owed.abs() {
        owed
    } else {
        give
    }
}

fn clamp_speed(velocity: Offset, max: f32) -> Offset {
    let speed = velocity.distance();
    if speed <= max || speed == 0.0 {
        velocity
    } else {
        let k = max / speed;
        Offset::new(velocity.dx * k, velocity.dy * k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: f32 = 40.0;
    const AT: Offset = Offset::new(300.0, 200.0);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Step at 60 Hz from `from` until nothing is owed; the pixels each frame
    /// delivered.
    fn run(wheel: &mut Wheel, from: u64) -> Vec<f32> {
        let mut frames = Vec::new();
        let mut now = from;
        while wheel.is_active() {
            now += 16;
            if let Some((at, delta)) = wheel.step(ms(now)) {
                assert_eq!(at, AT);
                frames.push(delta.dy);
            }
            assert!(frames.len() < 2000, "never came to rest");
        }
        frames
    }

    #[test]
    fn a_notch_is_spread_over_frames_and_adds_up_exactly() {
        let mut wheel = Wheel::with(true, false);
        assert_eq!(
            wheel.lines(0.0, -1.0, LINE, AT),
            None,
            "kept, not delivered"
        );
        assert!(wheel.is_active());
        let frames = run(&mut wheel, 0);
        assert!(
            (5..=14).contains(&frames.len()),
            "a notch takes a handful of frames, not {}",
            frames.len()
        );
        // Exactly the notch: a list rests on the pixel it used to jump to.
        assert_eq!(frames.iter().sum::<f32>(), -LINE);
        // It starts at once and eases out: each frame moves less than the
        // one before, give or take the last half pixel going out whole.
        assert!(frames[0].abs() >= 4.0, "the first frame moves: {frames:?}");
        assert!(
            frames.windows(2).all(|w| w[1].abs() <= w[0].abs() + 0.5),
            "{frames:?}"
        );
        // Most of it is on screen within three frames.
        assert!(frames[..3].iter().sum::<f32>().abs() >= LINE * 0.6);
        assert!(!wheel.is_active());
        assert_eq!(wheel.step(ms(10_000)), None, "at rest it asks for nothing");
    }

    #[test]
    fn notches_while_one_is_owed_add_up() {
        let mut wheel = Wheel::with(true, false);
        wheel.lines(0.0, -1.0, LINE, AT);
        let (_, first) = wheel.step(ms(16)).unwrap();
        wheel.lines(0.0, -1.0, LINE, AT);
        wheel.lines(0.0, -1.0, LINE, AT);
        let (_, second) = wheel.step(ms(32)).unwrap();
        assert!(second.dy.abs() > first.dy.abs(), "more owed moves faster");
        let rest: f32 = run(&mut wheel, 32).iter().sum();
        assert_eq!(first.dy + second.dy + rest, -3.0 * LINE);
    }

    #[test]
    fn reversing_drops_what_was_owed_the_other_way() {
        let mut wheel = Wheel::with(true, false);
        wheel.lines(0.0, -3.0, LINE, AT);
        let (_, down) = wheel.step(ms(16)).unwrap();
        assert!(down.dy < 0.0);
        wheel.lines(0.0, 1.0, LINE, AT);
        let frames = run(&mut wheel, 16);
        assert!(frames.iter().all(|dy| *dy > 0.0), "no more the old way");
        assert_eq!(frames.iter().sum::<f32>(), LINE);
    }

    #[test]
    fn a_small_line_delta_is_already_smooth() {
        let mut wheel = Wheel::with(true, false);
        // A precision touchpad on Windows: a twentieth of a line at a time.
        assert_eq!(
            wheel.lines(0.0, -0.05, LINE, AT),
            Some(Offset::new(0.0, -2.0))
        );
        assert!(!wheel.is_active());
    }

    #[test]
    fn raw_delivers_a_notch_whole() {
        let mut wheel = Wheel::with(false, false);
        assert_eq!(
            wheel.lines(0.0, -1.0, LINE, AT),
            Some(Offset::new(0.0, -LINE))
        );
        assert!(!wheel.is_active());
    }

    /// A two-finger flick: steady movement, then the lift.
    fn flick(wheel: &mut Wheel, per_event: f32) -> u64 {
        assert_eq!(
            wheel.pixels(Offset::ZERO, TouchPhase::Started, AT, ms(0)),
            None
        );
        let mut now = 0;
        for _ in 0..10 {
            now += 8;
            let delta = Offset::new(0.0, per_event);
            // The fingers are never delayed.
            assert_eq!(
                wheel.pixels(delta, TouchPhase::Moved, AT, ms(now)),
                Some(delta)
            );
        }
        now
    }

    #[test]
    fn a_flick_glides_on_after_the_lift_and_slows_to_a_stop() {
        let mut wheel = Wheel::with(true, true);
        // 6 px every 8 ms: 750 px/s.
        let lifted = flick(&mut wheel, -6.0);
        assert!(!wheel.is_active(), "nothing glides while fingers are down");
        wheel.pixels(Offset::ZERO, TouchPhase::Ended, AT, ms(lifted + 4));
        assert!(wheel.is_active());

        let frames = run(&mut wheel, lifted + 4);
        assert!(
            frames.iter().all(|dy| *dy < 0.0),
            "the way the fingers went"
        );
        assert!(frames.windows(2).all(|w| w[1].abs() <= w[0].abs()));
        let distance: f32 = frames.iter().sum::<f32>().abs();
        // 750 px/s against 0.3 s of friction is about 225 px.
        assert!(
            (150.0..=260.0).contains(&distance),
            "glided {distance} px in {} frames",
            frames.len()
        );
        // Under two seconds, however it was thrown.
        assert!(frames.len() < 120);
    }

    #[test]
    fn fingers_that_rest_before_lifting_do_not_glide() {
        let mut wheel = Wheel::with(true, true);
        let moved = flick(&mut wheel, -6.0);
        wheel.pixels(Offset::ZERO, TouchPhase::Ended, AT, ms(moved + 200));
        assert!(!wheel.is_active());
    }

    #[test]
    fn a_slow_drag_does_not_glide() {
        let mut wheel = Wheel::with(true, true);
        // 1 px every 8 ms: 125 px/s, under the threshold.
        let lifted = flick(&mut wheel, -1.0);
        wheel.pixels(Offset::ZERO, TouchPhase::Ended, AT, ms(lifted + 4));
        assert!(!wheel.is_active());
    }

    #[test]
    fn a_platform_with_its_own_momentum_gets_no_second_one() {
        let mut wheel = Wheel::with(true, false);
        let lifted = flick(&mut wheel, -6.0);
        wheel.pixels(Offset::ZERO, TouchPhase::Ended, AT, ms(lifted + 4));
        assert!(!wheel.is_active());
    }

    #[test]
    fn a_press_or_new_fingers_end_a_glide() {
        let mut wheel = Wheel::with(true, true);
        let lifted = flick(&mut wheel, -6.0);
        wheel.pixels(Offset::ZERO, TouchPhase::Ended, AT, ms(lifted + 4));
        assert!(wheel.is_active());
        wheel.stop_glide();
        assert!(!wheel.is_active());

        let lifted = flick(&mut wheel, -6.0);
        wheel.pixels(Offset::ZERO, TouchPhase::Ended, AT, ms(lifted + 4));
        assert!(wheel.is_active());
        wheel.pixels(
            Offset::new(0.0, 1.0),
            TouchPhase::Moved,
            AT,
            ms(lifted + 40),
        );
        assert!(!wheel.is_active(), "the hand has taken over");
    }

    #[test]
    fn a_wild_last_sample_cannot_throw_the_list_across_the_room() {
        let mut wheel = Wheel::with(true, true);
        wheel.pixels(Offset::ZERO, TouchPhase::Started, AT, ms(0));
        wheel.pixels(Offset::new(0.0, -1.0), TouchPhase::Moved, AT, ms(8));
        wheel.pixels(Offset::new(0.0, -900.0), TouchPhase::Moved, AT, ms(9));
        wheel.pixels(Offset::ZERO, TouchPhase::Ended, AT, ms(10));
        let (_, first) = wheel.step(ms(26)).unwrap();
        assert!(first.dy.abs() <= GLIDE_MAX * 0.017);
    }

    #[test]
    fn handing_out_never_overshoots_and_always_finishes() {
        for owed in [40.0_f32, -40.0, 0.4, 21.2, -1.0, 400.0] {
            let mut left = owed;
            let mut steps = 0;
            while left != 0.0 {
                let give = hand_out(left, 0.3);
                assert!(give != 0.0 && give.signum() == left.signum());
                assert!(give.abs() <= left.abs());
                left -= give;
                steps += 1;
                assert!(steps < 500);
            }
        }
    }
}
