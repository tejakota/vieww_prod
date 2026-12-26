//! A free-running ambient clock that lives on one element.
//!
//! The library screen used to read a shared `tick` signal in its own `build`,
//! so every 140 ms the *whole screen* — header, every tile, the sheet, the
//! FAB — was rebuilt to move a halo and a few tiles. [`Ambient`] moves the
//! clock down to the thing that uses it: the element ticks itself in the
//! frame's animate phase and rebuilds only its own subtree.
//!
//! It stops asking for frames the moment it is disabled (reduce motion, a
//! low quality tier, a modal on top), so a still screen is a still screen.

use std::any::Any;
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use vieww::prelude::*;
use vieww::widget::{ElementState, WidgetKind};
use vieww::foundation::Key;

thread_local! {
    /// Whether decoration is standing still for now; see [`hold`].
    static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Stand decoration still (`true`) or let it move again (`false`).
///
/// A page that is scrolling is moved on the CPU by copying the pixels it
/// already drew, and only the strip that came into view is drawn. A tile
/// that takes a drift step in the same frame has moved by something other
/// than the scroll, so it cannot be copied: it is drawn again, whole, and
/// with every tile on its own clock some tile always is. On a Galaxy A06
/// that was 72 ms of drawing a frame and 14 frames a second while the
/// library scrolled (Firebase Test Lab, 2026-12-26). Nobody can see a tile
/// wander six points over a quarter of a minute while the wall under their
/// thumb is moving by forty a frame, so while it moves the wander waits.
///
/// Held, a decoration's clock does not run: when it is let go it carries on
/// from the step it stopped at instead of jumping to where it would have
/// been. An [`Ambient::every_frame`] reports progress and is never held.
pub fn hold(held: bool) {
    HELD.with(|slot| slot.set(held));
}

/// One ambient step. Matches the cadence the shared clock used.
pub const STEP: Duration = Duration::from_millis(140);

/// The step of [`Ambient::every_frame`]: shorter than any display's frame, so
/// every frame is a new step.
const FRAME: Duration = Duration::from_millis(1);

/// Builds a subtree from the current ambient step.
pub type AmbientBuilder = Rc<dyn Fn(u64) -> WidgetNode>;

#[derive(Clone)]
pub struct Ambient {
    enabled: bool,
    /// How long one step lasts: [`STEP`] for decoration, one frame for
    /// something that reports progress (see [`Self::every_frame`]).
    interval: Duration,
    /// Added to the element's own step count, so neighbours that mount on
    /// the same frame do not all move in lock-step.
    phase: u64,
    builder: AmbientBuilder,
    key: Option<Key>,
}

impl Ambient {
    /// `enabled == false` builds once at step `phase` and never ticks.
    #[must_use]
    pub fn new(enabled: bool, build: impl Fn(u64) -> WidgetNode + 'static) -> Self {
        Self { enabled, interval: STEP, phase: 0, builder: Rc::new(build), key: None }
    }

    /// Step on every frame rather than every [`STEP`]: for a widget that
    /// shows live progress, where 140 ms steps read as a stutter (~7 fps).
    /// Decoration keeps the slow step.
    #[must_use]
    pub const fn every_frame(mut self) -> Self {
        self.interval = FRAME;
        self
    }

    /// Identity across rebuilds. A list that adds and removes items around
    /// the ones it keeps (a virtualised grid) needs this, or an element's
    /// clock and state would be handed to a different item.
    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }

    #[must_use]
    pub const fn phase(mut self, phase: u64) -> Self {
        self.phase = phase;
        self
    }
}

impl fmt::Debug for Ambient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ambient").field("enabled", &self.enabled).finish_non_exhaustive()
    }
}

impl Widget for Ambient {
    fn debug_name(&self) -> &'static str {
        "Ambient"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        Some(Box::new(AmbientState {
            enabled: self.enabled,
            interval: self.interval,
            origin: None,
            step: 0,
            last: None,
        }))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let step = ctx.state(|s: &AmbientState| s.step).unwrap_or(0);
        (self.builder)(step.wrapping_add(self.phase))
    }
}

#[derive(Debug)]
pub struct AmbientState {
    enabled: bool,
    interval: Duration,
    origin: Option<Duration>,
    step: u64,
    /// When this was last ticked, to know how long a hold lasted.
    last: Option<Duration>,
}

impl AmbientState {
    /// The step at `now`, given where this element's clock started.
    fn step_at(origin: Duration, now: Duration, interval: Duration) -> u64 {
        (now.saturating_sub(origin).as_millis() / interval.as_millis().max(1)) as u64
    }
}

impl ElementState for AmbientState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn widget_updated(&mut self, widget: &WidgetNode) {
        if let Some(w) = widget.downcast_ref::<Ambient>() {
            self.enabled = w.enabled;
            self.interval = w.interval;
        }
    }

    fn tick(&mut self, now: Duration) -> bool {
        if !self.enabled {
            return false;
        }
        let since = now.saturating_sub(self.last.replace(now).unwrap_or(now));
        if self.interval == STEP && HELD.with(std::cell::Cell::get) {
            // The time spent held never happened, as far as this clock goes.
            if let Some(origin) = &mut self.origin {
                *origin += since;
            }
            return false;
        }
        let origin = *self.origin.get_or_insert(now);
        let step = Self::step_at(origin, now, self.interval);
        if step == self.step {
            return false;
        }
        self.step = step;
        true
    }

    fn is_animating(&self) -> bool {
        self.enabled
    }
}

widget_node_from!(Ambient);

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn state(enabled: bool) -> AmbientState {
        AmbientState { enabled, interval: STEP, origin: None, step: 0, last: None }
    }

    #[test]
    fn a_progress_ambient_steps_every_frame() {
        let mut s = AmbientState { enabled: true, interval: FRAME, origin: None, step: 0, last: None };
        assert!(!s.tick(ms(1000)));
        let rebuilds = (1..=60).filter(|f| s.tick(ms(1000 + f * 16))).count();
        assert_eq!(rebuilds, 60, "one rebuild per 16 ms frame");
    }

    #[test]
    fn it_rebuilds_once_per_step_not_once_per_frame() {
        let mut s = state(true);
        assert!(!s.tick(ms(1000)), "the first frame only sets the origin");
        let rebuilds = (1..=140).filter(|f| s.tick(ms(1000 + f * 16))).count();
        // 140 frames of 16 ms is 2.24 s: sixteen 140 ms steps, not 140 rebuilds.
        assert_eq!(rebuilds, 16);
    }

    #[test]
    fn a_disabled_ambient_neither_ticks_nor_asks_for_frames() {
        let mut s = state(false);
        assert!(!s.tick(ms(0)));
        assert!(!s.tick(ms(10_000)));
        assert!(!s.is_animating());
    }

    #[test]
    fn re_enabling_resumes_without_a_burst_of_catch_up_rebuilds() {
        let mut s = state(true);
        s.tick(ms(0));
        s.tick(ms(140));
        s.enabled = false;
        assert!(!s.tick(ms(5000)));
        s.enabled = true;
        // One rebuild to land on the current step, not one per missed step.
        assert!(s.tick(ms(5000)));
        assert!(!s.tick(ms(5010)));
    }

    #[test]
    fn a_held_decoration_stands_still_and_carries_on_where_it_stopped() {
        let mut s = state(true);
        assert!(!s.tick(ms(0)));
        assert!(s.tick(ms(300)));
        assert_eq!(s.step, 2);

        hold(true);
        // Two seconds of scrolling: not one step, not one rebuild.
        for now in (316..2300).step_by(16) {
            assert!(!s.tick(ms(now)));
        }
        hold(false);
        // No jump on release: the next step comes one interval on.
        assert!(!s.tick(ms(2310)));
        assert_eq!(s.step, 2);
        assert!(s.tick(ms(2300 + 140)));
        assert_eq!(s.step, 3);

        // Progress is never held.
        let mut progress = AmbientState { enabled: true, interval: FRAME, origin: None, step: 0, last: None };
        hold(true);
        progress.tick(ms(0));
        assert!(progress.tick(ms(16)));
        hold(false);
    }
}
