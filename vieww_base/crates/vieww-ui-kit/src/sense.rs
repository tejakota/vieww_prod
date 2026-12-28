//! Haptics and the motion sensors, for the apps (UX-03).
//!
//! * [`buzz`] plays a haptic from any handler, through whatever the host
//!   registered with [`set_haptics`]: nothing on a desktop, the phone's own
//!   engine on Android and iOS.
//! * [`Tilt`] turns the accelerometer into a smooth `(x, y)` in `-1..=1` that
//!   a screen can lean with: parallax, a 3D view that turns as the phone does.
//! * [`ShakeDetector`] says when the phone was shaken.
//!
//! # What tilt costs
//!
//! Every tilt value that reaches the screen is a frame. So a new reading only
//! moves the target when it differs by more than [`Tilt::DEADBAND`] (about
//! half a degree): a phone held in a hand does not redraw for the hand's
//! tremor, and one lying on a table does not redraw at all. Under reduced
//! motion the value stays at zero.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use vieww_animation::{Ticker, Tickers};
use vieww_element::{Runtime, Signal};
use vieww_foundation::capability::{
    MotionReading, Sensor, SensorRate, SensorSubscription, Sensors,
};
use vieww_foundation::mobile::{HapticPattern, Haptics};
use vieww_foundation::Offset;
use vieww_widget::prelude::*;
use vieww_widget::widget_node_from;

use crate::flow::{Feel, UnitSpring};
use crate::layer::on_pixel;

thread_local! {
    static HAPTICS: RefCell<Option<Rc<dyn Haptics>>> = const { RefCell::new(None) };
}

/// The haptic engine [`buzz`] plays through. Set once, by the host, at start.
pub fn set_haptics(haptics: Rc<dyn Haptics>) {
    HAPTICS.with(|slot| *slot.borrow_mut() = Some(haptics));
}

/// Play `pattern`, if this device can. A refusal is not an error worth a
/// caller's attention: a control still works without its tick.
pub fn buzz(pattern: HapticPattern) {
    let haptics = HAPTICS.with(|slot| slot.borrow().clone());
    if let Some(haptics) = haptics {
        let _ = haptics.play(pattern);
    }
}

/// Standard gravity, m/s².
const GRAVITY: f32 = 9.806_65;

/// How the phone is leaning, as a smooth pair in `-1..=1`.
///
/// `x` grows as the right edge drops, `y` as the top edge drops, both measured
/// from the pose the phone was first held in. That neutral pose follows the
/// phone slowly while it moves, so someone lying on a sofa gets the same
/// parallax as someone at a desk.
///
/// Cheap to clone; every clone is the same tilt.
#[derive(Clone)]
pub struct Tilt {
    inner: Rc<RefCell<TiltInner>>,
    signal: Signal<(f32, f32)>,
}

struct TiltInner {
    x: UnitSpring,
    y: UnitSpring,
    /// The neutral pose, in g, and the time of the reading that last moved it.
    base: Option<(f32, f32, u64)>,
    signal: Signal<(f32, f32)>,
    subscription: Option<SensorSubscription>,
}

impl std::fmt::Debug for Tilt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tilt")
            .field("value", &self.signal.peek())
            .field("listening", &self.is_listening())
            .finish()
    }
}

impl Tilt {
    /// A lean of this many g (about 23°) is the full `1.0`.
    pub const FULL: f32 = 0.4;
    /// A reading must move the target this far to count.
    pub const DEADBAND: f32 = 0.02;
    /// How fast the neutral pose follows the phone, in seconds.
    pub const RECENTRE: f32 = 2.5;

    /// A tilt at rest, on `runtime`: the runtime of the tree that will read it.
    #[must_use]
    pub fn new(runtime: &Runtime) -> Self {
        let signal = runtime.signal((0.0, 0.0));
        Self {
            inner: Rc::new(RefCell::new(TiltInner {
                x: UnitSpring::new(0.0, Feel::Gentle),
                y: UnitSpring::new(0.0, Feel::Gentle),
                base: None,
                signal: signal.clone(),
                subscription: None,
            })),
            signal,
        }
    }

    /// Have the frame loop smooth the value. Without this it never moves.
    pub fn attach(&self, tickers: &mut Tickers) {
        tickers.add(&self.inner);
    }

    /// Start listening to the accelerometer. `false` where there is none, and
    /// the tilt then stays at zero.
    pub fn listen(&self, sensors: &dyn Sensors) -> bool {
        if self.is_listening() {
            return true;
        }
        let weak: Weak<RefCell<TiltInner>> = Rc::downgrade(&self.inner);
        let each = Rc::new(move |reading: MotionReading| {
            if let Some(inner) = weak.upgrade() {
                inner.borrow_mut().feed(reading);
            }
        });
        match sensors.subscribe(Sensor::Accelerometer, SensorRate::Game, each) {
            Ok(subscription) => {
                self.inner.borrow_mut().subscription = Some(subscription);
                true
            }
            Err(_) => false,
        }
    }

    /// Stop the sensor and ease back to level.
    pub fn stop(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.subscription = None;
        inner.base = None;
        inner.x.retarget(0.0);
        inner.y.retarget(0.0);
    }

    #[must_use]
    pub fn is_listening(&self) -> bool {
        self.inner.borrow().subscription.is_some()
    }

    /// Hand it a reading directly: what the sensor callback does, and what a
    /// test or a desktop host can do in its place.
    pub fn feed(&self, reading: MotionReading) {
        self.inner.borrow_mut().feed(reading);
    }

    /// The lean, subscribing the element that is building.
    #[must_use]
    pub fn value(&self) -> (f32, f32) {
        self.signal.get()
    }

    /// The lean, without subscribing.
    #[must_use]
    pub fn peek(&self) -> (f32, f32) {
        self.signal.peek()
    }

    #[must_use]
    pub fn signal(&self) -> Signal<(f32, f32)> {
        self.signal.clone()
    }
}

impl TiltInner {
    fn feed(&mut self, reading: MotionReading) {
        if reading.sensor != Sensor::Accelerometer {
            return;
        }
        // The accelerometer reports the push back against gravity, so the
        // right edge dropping reads as a negative x.
        let gx = (-reading.values.x / GRAVITY).clamp(-1.0, 1.0);
        let gy = (-reading.values.y / GRAVITY).clamp(-1.0, 1.0);
        let (bx, by) = match self.base {
            None => (gx, gy),
            Some((bx, by, then)) => {
                #[allow(clippy::cast_precision_loss)]
                let dt = (reading.timestamp_ns.saturating_sub(then) as f32 / 1e9).min(0.25);
                let follow = 1.0 - (-dt / Tilt::RECENTRE).exp();
                (bx + (gx - bx) * follow, by + (gy - by) * follow)
            }
        };
        self.base = Some((bx, by, reading.timestamp_ns));
        let x = ((gx - bx) / Tilt::FULL).clamp(-1.0, 1.0);
        let y = ((gy - by) / Tilt::FULL).clamp(-1.0, 1.0);
        if (x - self.x.target()).abs() > Tilt::DEADBAND
            || (y - self.y.target()).abs() > Tilt::DEADBAND
        {
            self.x.retarget(x);
            self.y.retarget(y);
        }
    }

    fn publish(&self) -> bool {
        let next = (self.x.value(), self.y.value());
        let last = self.signal.peek();
        if (next.0 - last.0).abs() > 1e-4 || (next.1 - last.1).abs() > 1e-4 {
            self.signal.set(next);
            return true;
        }
        false
    }
}

impl Ticker for TiltInner {
    fn tick(&mut self, now: Duration) -> bool {
        self.x.step(now, false);
        self.y.step(now, false);
        self.publish()
    }

    fn is_animating(&self) -> bool {
        self.x.is_animating() || self.y.is_animating()
    }

    /// Reduced motion: the screen does not lean at all.
    fn settle(&mut self, _now: Duration) -> bool {
        self.x.jump(0.0);
        self.y.jump(0.0);
        self.publish()
    }
}

/// A child that leans with the phone: shifted by up to `depth` logical pixels
/// along each axis as the [`Tilt`] goes to its ends.
///
/// Layers at different depths (a negative one for the background) slide past
/// each other, which is all parallax is. Only this element rebuilds as the
/// phone moves; its child arrives built.
#[derive(Debug)]
pub struct Lean {
    tilt: Tilt,
    depth: f32,
    child: WidgetNode,
}

impl Lean {
    #[must_use]
    pub fn new(tilt: &Tilt, depth: f32, child: impl Into<WidgetNode>) -> Self {
        Self {
            tilt: tilt.clone(),
            depth,
            child: child.into(),
        }
    }
}

impl Widget for Lean {
    fn debug_name(&self) -> &'static str {
        "Lean"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let (x, y) = self.tilt.value();
        // On whole pixels: what leans is a picture, and a picture moved by a
        // fraction of a pixel is drawn afresh on every frame it leans.
        Transformed::translate(Offset::new(
            on_pixel(ctx, x * self.depth),
            on_pixel(ctx, y * self.depth),
        ))
        .child(self.child.clone())
        .into()
    }
}

widget_node_from!(Lean);

/// Says when the phone was shaken: three hard jolts inside a second.
///
/// Feed it [`Sensor::LinearAcceleration`] readings (gravity already removed).
#[derive(Debug, Clone, Default)]
pub struct ShakeDetector {
    jolts: Vec<u64>,
    quiet_until: u64,
}

impl ShakeDetector {
    /// A jolt is at least this hard, m/s²: a firm shake, not a walk.
    pub const JOLT: f32 = 13.0;
    const WINDOW_NS: u64 = 1_000_000_000;
    const APART_NS: u64 = 80_000_000;
    const REST_NS: u64 = 1_200_000_000;

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `true` on the reading that completes a shake.
    pub fn feed(&mut self, reading: MotionReading) -> bool {
        let now = reading.timestamp_ns;
        if now < self.quiet_until || reading.values.magnitude() < Self::JOLT {
            return false;
        }
        if self
            .jolts
            .last()
            .is_some_and(|last| now.saturating_sub(*last) < Self::APART_NS)
        {
            return false;
        }
        self.jolts.push(now);
        self.jolts
            .retain(|at| now.saturating_sub(*at) <= Self::WINDOW_NS);
        if self.jolts.len() >= 3 {
            self.jolts.clear();
            self.quiet_until = now + Self::REST_NS;
            return true;
        }
        false
    }

    /// Call `on_shake` whenever the phone is shaken. `None` where the device
    /// has no such sensor. Dropping the subscription stops it.
    pub fn listen(
        sensors: &dyn Sensors,
        on_shake: impl Fn() + 'static,
    ) -> Option<SensorSubscription> {
        let detector = RefCell::new(Self::new());
        let each = Rc::new(move |reading: MotionReading| {
            if detector.borrow_mut().feed(reading) {
                buzz(HapticPattern::Medium);
                on_shake();
            }
        });
        sensors
            .subscribe(Sensor::LinearAcceleration, SensorRate::Game, each)
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use vieww_foundation::capability::Vector3;
    use vieww_foundation::mobile::HeadlessHaptics;

    use super::*;

    fn accel(x: f32, y: f32, ms: u64) -> MotionReading {
        MotionReading {
            sensor: Sensor::Accelerometer,
            values: Vector3::new(x, y, 9.8),
            timestamp_ns: ms * 1_000_000,
        }
    }

    fn jolt(strength: f32, ms: u64) -> MotionReading {
        MotionReading {
            sensor: Sensor::LinearAcceleration,
            values: Vector3::new(strength, 0.0, 0.0),
            timestamp_ns: ms * 1_000_000,
        }
    }

    /// A tilt and the tickers that smooth it.
    fn tilt() -> (Tilt, Tickers) {
        let runtime = Runtime::new();
        let tilt = Tilt::new(&runtime);
        let mut tickers = Tickers::new();
        tilt.attach(&mut tickers);
        (tilt, tickers)
    }

    fn settle(tickers: &mut Tickers, from_ms: u64) -> u64 {
        let mut frames = 0;
        while tickers.is_animating() && frames < 900 {
            frames += 1;
            tickers.advance(Duration::from_millis(from_ms + frames * 16));
        }
        frames
    }

    #[test]
    fn the_first_pose_is_level_however_the_phone_is_held() {
        let (tilt, mut tickers) = tilt();
        tilt.feed(accel(0.0, -6.9, 0));
        settle(&mut tickers, 0);
        assert_eq!(tilt.peek(), (0.0, 0.0));
        assert!(!tickers.is_animating(), "level costs no frames");
    }

    #[test]
    fn dropping_the_right_edge_leans_right_smoothly() {
        let (tilt, mut tickers) = tilt();
        tilt.feed(accel(0.0, 0.0, 0));
        tilt.feed(accel(-2.0, 0.0, 20));
        tickers.advance(Duration::from_millis(0));
        tickers.advance(Duration::from_millis(16));
        let (early, _) = tilt.peek();
        settle(&mut tickers, 16);
        let (x, y) = tilt.peek();
        assert!(x > 0.4, "leans right: {x}");
        assert!(early < x * 0.5, "it eased there, it did not jump: {early}");
        assert!(y.abs() < 1e-3);
    }

    #[test]
    fn a_trembling_hand_asks_for_no_frames() {
        let (tilt, tickers) = tilt();
        tilt.feed(accel(0.0, 0.0, 0));
        for step in 1..200_u16 {
            // About a quarter of a degree either way.
            let wobble = if step % 2 == 0 { 0.04 } else { -0.04 };
            tilt.feed(accel(wobble, -wobble, u64::from(step) * 20));
        }
        assert!(!tickers.is_animating());
        assert_eq!(tilt.peek(), (0.0, 0.0));
    }

    #[test]
    fn a_pose_that_is_held_becomes_the_new_level() {
        let (tilt, mut tickers) = tilt();
        tilt.feed(accel(0.0, 0.0, 0));
        let mut last = 0;
        // Ten seconds leaning, with the small movement a hand always has.
        for step in 1..500_u16 {
            last = u64::from(step) * 20;
            let wobble = if step % 2 == 0 { 0.2 } else { -0.2 };
            tilt.feed(accel(-2.0 + wobble, 0.0, last));
            tickers.advance(Duration::from_millis(last));
        }
        settle(&mut tickers, last);
        assert!(
            tilt.peek().0.abs() < 0.2,
            "still leaning: {:?}",
            tilt.peek()
        );
    }

    #[test]
    fn reduced_motion_keeps_the_screen_level() {
        let (tilt, mut tickers) = tilt();
        tickers.set_reduce_motion(true);
        tilt.feed(accel(0.0, 0.0, 0));
        tilt.feed(accel(-3.0, 1.0, 20));
        tickers.advance(Duration::from_millis(16));
        tickers.advance(Duration::from_millis(32));
        assert_eq!(tilt.peek(), (0.0, 0.0));
        assert!(!tickers.is_animating());
    }

    #[test]
    fn three_jolts_in_a_second_are_a_shake_and_a_walk_is_not() {
        let mut shake = ShakeDetector::new();
        assert!(!shake.feed(jolt(18.0, 0)));
        assert!(!shake.feed(jolt(18.0, 200)));
        assert!(shake.feed(jolt(18.0, 400)));
        // Still shaking: it does not fire again straight away.
        assert!(!shake.feed(jolt(18.0, 600)));
        assert!(!shake.feed(jolt(18.0, 800)));

        let mut walk = ShakeDetector::new();
        for step in 0..40_u64 {
            assert!(
                !walk.feed(jolt(6.0, step * 500)),
                "a footstep is not a shake"
            );
        }
        let mut slow = ShakeDetector::new();
        for step in 0..6_u64 {
            assert!(!slow.feed(jolt(18.0, step * 700)), "too far apart");
        }
    }

    #[test]
    fn buzz_plays_through_whatever_the_host_registered() {
        buzz(HapticPattern::Light); // nothing registered: no panic.
        let felt = Rc::new(HeadlessHaptics::new());
        set_haptics(felt.clone());
        buzz(HapticPattern::Selection);
        assert_eq!(felt.played(), vec![HapticPattern::Selection]);
    }
}
