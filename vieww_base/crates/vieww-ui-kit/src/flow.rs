//! Motion and gesture pieces shared by the apps (UX-03).
//!
//! Every app used to cut between screens and dim a control on press. These are
//! the pieces that make an interface move with the hand instead:
//!
//! | piece | what it does |
//! |---|---|
//! | [`Sprung`] | a value that follows its target on a spring |
//! | [`Press`] | a control that sinks under the finger and springs back |
//! | [`Swipe`] | a layer that slides in, follows a drag and is thrown away |
//! | [`Pager`] | pages side by side, swiped between, snapping on release |
//! | [`Enter`] | a child that rises into place, staggered by its index |
//!
//! # The three rules they all keep
//!
//! * **The finger is never behind a spring.** While a drag is down the layer
//!   tracks it exactly; the spring starts at release, from the release
//!   velocity.
//! * **Reduced motion is honoured here, not by the caller.** Each piece reads
//!   [`vieww_foundation::Accessibility`] and lands where it is
//!   going with no journey.
//! * **A piece at rest costs no frames.** Nothing here animates unless a
//!   target moved or a finger did.

use std::any::Any;
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use vieww_animation::{SpringAnimation, SpringPreset, SpringSpec, Ticker};
use vieww_foundation::mobile::HapticPattern;
use vieww_foundation::{
    Axis, Color, DragDetails, Key, Offset, QualityProfile, Rect, Size, Transform, ViewMetrics,
};
use vieww_widget::prelude::*;
use vieww_widget::{widget_node_from, AccessibilityOf, ElementState, Semantics};

use crate::layer::{on_pixel, to_pixel};

/// How a spring feels. Three, so that motion across the apps reads as one hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Feel {
    /// Arrives fast and does not overshoot: controls, indicators.
    Snappy,
    /// One small overshoot: pages, sheets, anything that travels.
    #[default]
    Flowy,
    /// Slow and soft: ambient drift, parallax.
    Gentle,
}

impl Feel {
    /// The spring this feel is.
    #[must_use]
    pub const fn spec(self) -> SpringSpec {
        match self {
            Self::Snappy => SpringSpec::new(520.0),
            Self::Flowy => SpringSpec::new(300.0).damping_ratio(0.8),
            Self::Gentle => SpringSpec::new(90.0),
        }
    }
}

/// A spring over a small range (0 to 1, a fraction of a page).
///
/// The framework's spring decides it has arrived by thresholds sized for
/// pixels: within 0.01 and slower than 10 a second. On a 0-to-1 value that is
/// "always slow enough", so the spring would stop dead the first time it
/// crossed its target and an overshoot could never happen. This keeps the
/// value a thousand times larger inside and hands it back divided.
#[derive(Debug, Clone)]
pub struct UnitSpring(SpringAnimation);

const UNIT: f32 = 1000.0;

impl UnitSpring {
    /// At rest at `value`.
    #[must_use]
    pub fn new(value: f32, feel: Feel) -> Self {
        Self(SpringAnimation::with_spec(value * UNIT, feel.spec()))
    }

    #[must_use]
    pub fn value(&self) -> f32 {
        self.0.value() / UNIT
    }

    #[must_use]
    pub fn target(&self) -> f32 {
        self.0.target() / UNIT
    }

    pub fn retarget(&mut self, target: f32) {
        self.0.retarget(target * UNIT);
    }

    /// How fast it is moving, in units a second.
    #[must_use]
    pub fn velocity(&self) -> f32 {
        self.0.velocity() / UNIT
    }

    /// Be at `value`, stopped.
    pub fn jump(&mut self, value: f32) {
        self.0.jump(value * UNIT);
    }

    /// Leave `from` at `velocity` (units a second) for `target`.
    pub fn throw(&mut self, from: f32, velocity: f32, target: f32, feel: Feel) {
        self.0 =
            SpringAnimation::with_spec(from * UNIT, feel.spec().initial_velocity(velocity * UNIT));
        self.0.retarget(target * UNIT);
    }

    pub fn retune(&mut self, feel: Feel) {
        self.0.retune(SpringPreset::Custom(feel.spec()));
    }

    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.0.is_animating()
    }

    /// Advance to `now`, or land at once when `reduce` (reduced motion) is set.
    /// `true` if the value changed.
    pub fn step(&mut self, now: Duration, reduce: bool) -> bool {
        let before = self.0.value();
        if reduce {
            let target = self.0.target();
            self.0.jump(target);
        } else {
            self.0.tick(now);
        }
        (self.0.value() - before).abs() > f32::EPSILON
    }
}

/// Run `change` on this element's state, if it is a `S`.
fn with_state<S: ElementState + 'static>(
    handle: Option<&Rc<std::cell::RefCell<dyn ElementState>>>,
    change: impl FnOnce(&mut S),
) {
    let Some(handle) = handle else { return };
    // `try_`: a handler that fires while the tree is ticking this state must
    // lose the update rather than panic.
    let Ok(mut state) = handle.try_borrow_mut() else {
        return;
    };
    if let Some(state) = state.as_any_mut().downcast_mut::<S>() {
        change(state);
    }
}

// ─── Sprung ──────────────────────────────────────────────────────────────

/// What [`Sprung`] rebuilds with.
pub type ValueBuilder = Rc<dyn Fn(f32) -> WidgetNode>;

/// A value that follows its target on a spring.
///
/// The spring twin of the framework's `Animated`: give it where the value
/// should be, and the builder is called with where it is. Change the target
/// mid-flight and it bends toward the new one with no restart.
///
/// ```ignore
/// Sprung::new(if open { 1.0 } else { 0.0 })
///     .build(move |t| Transformed::translate(Offset::new(0.0, 40.0 * (1.0 - t))).child(card.clone()).into())
/// ```
#[derive(Clone)]
pub struct Sprung {
    target: f32,
    from: Option<f32>,
    feel: Feel,
    delay: Duration,
    builder: ValueBuilder,
    key: Option<Key>,
}

impl Sprung {
    #[must_use]
    pub fn new(target: f32) -> Self {
        Self {
            target,
            from: None,
            feel: Feel::default(),
            delay: Duration::ZERO,
            builder: Rc::new(|_| SizedBox::shrink().into()),
            key: None,
        }
    }

    /// Start here on mount and travel to the target. Without it a fresh
    /// element rests at its target.
    #[must_use]
    pub const fn from(mut self, start: f32) -> Self {
        self.from = Some(start);
        self
    }

    #[must_use]
    pub const fn feel(mut self, feel: Feel) -> Self {
        self.feel = feel;
        self
    }

    /// Wait this long after mounting before the first journey.
    #[must_use]
    pub const fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    #[must_use]
    pub fn build(mut self, builder: impl Fn(f32) -> WidgetNode + 'static) -> Self {
        self.builder = Rc::new(builder);
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl fmt::Debug for Sprung {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sprung")
            .field("target", &self.target)
            .field("feel", &self.feel)
            .finish_non_exhaustive()
    }
}

impl Widget for Sprung {
    fn debug_name(&self) -> &'static str {
        "Sprung"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        Some(Box::new(SprungState::new(self)))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let reduce = AccessibilityOf::of(ctx).reduce_motion;
        with_state(ctx.state_handle().as_ref(), |s: &mut SprungState| {
            s.reduce = reduce;
        });
        let value = if reduce {
            self.target
        } else {
            ctx.state(|s: &SprungState| s.spring.value())
                .unwrap_or(self.target)
        };
        (self.builder)(value)
    }
}

widget_node_from!(Sprung);

/// When a delayed [`Sprung`] may start.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wait {
    No,
    /// The delay, not yet counted from a frame.
    For(Duration),
    Until(Duration),
}

/// [`Sprung`]'s spring.
#[derive(Debug)]
pub struct SprungState {
    spring: UnitSpring,
    wait: Wait,
    reduce: bool,
}

impl SprungState {
    fn new(widget: &Sprung) -> Self {
        let start = widget.from.unwrap_or(widget.target);
        let mut spring = UnitSpring::new(start, widget.feel);
        spring.retarget(widget.target);
        let travels = (start - widget.target).abs() > f32::EPSILON;
        Self {
            spring,
            wait: if travels && !widget.delay.is_zero() {
                Wait::For(widget.delay)
            } else {
                Wait::No
            },
            reduce: false,
        }
    }

    /// Where the value is.
    #[must_use]
    pub fn value(&self) -> f32 {
        self.spring.value()
    }
}

impl ElementState for SprungState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn widget_updated(&mut self, widget: &WidgetNode) {
        let Some(widget) = widget.downcast_ref::<Sprung>() else {
            return;
        };
        self.spring.retune(widget.feel);
        if (widget.target - self.spring.target()).abs() > f32::EPSILON {
            self.spring.retarget(widget.target);
        }
    }

    fn tick(&mut self, now: Duration) -> bool {
        if self.reduce {
            self.wait = Wait::No;
        }
        match self.wait {
            Wait::No => {}
            Wait::For(delay) => {
                self.wait = Wait::Until(now + delay);
                return false;
            }
            Wait::Until(at) if now < at => return false,
            Wait::Until(_) => self.wait = Wait::No,
        }
        self.spring.step(now, self.reduce)
    }

    fn is_animating(&self) -> bool {
        self.wait != Wait::No || self.spring.is_animating()
    }
}

// ─── Timed ───────────────────────────────────────────────────────────────

/// Time passing, as a value: it runs from `0.0` to `1.0` over
/// the duration given to it while it is `running`, and falls back when it is not.
///
/// For a thing that *is* a duration: a button that has to be held for half a
/// second, a countdown before an action. It is not motion to be reduced — it
/// is the clock, drawn — so unlike a spring or an `Animated` it keeps running
/// under reduced motion, where a fill that jumped to full the moment it was
/// pressed would say "done" for the half second in which it is not. Only the
/// falling back, which measures nothing, is dropped there.
///
/// ```ignore
/// // Fills while held, and is full exactly when the hold is recognised.
/// Timed::new(pressed, HOLD).build(move |held| fill_bar(held))
/// ```
#[derive(Clone)]
pub struct Timed {
    running: bool,
    over: Duration,
    fall: Duration,
    builder: ValueBuilder,
    key: Option<Key>,
}

impl Timed {
    #[must_use]
    pub fn new(running: bool, over: Duration) -> Self {
        Self {
            running,
            over,
            fall: Duration::from_millis(120),
            builder: Rc::new(|_| SizedBox::shrink().into()),
            key: None,
        }
    }

    /// How long it takes to fall back to nothing once it stops running.
    #[must_use]
    pub const fn fall(mut self, fall: Duration) -> Self {
        self.fall = fall;
        self
    }

    #[must_use]
    pub fn build(mut self, builder: impl Fn(f32) -> WidgetNode + 'static) -> Self {
        self.builder = Rc::new(builder);
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl fmt::Debug for Timed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Timed")
            .field("running", &self.running)
            .field("over", &self.over)
            .finish_non_exhaustive()
    }
}

impl Widget for Timed {
    fn debug_name(&self) -> &'static str {
        "Timed"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        Some(Box::new(TimedState {
            running: self.running,
            over: self.over,
            fall: self.fall,
            at: 0.0,
            stamp: None,
            reduce: false,
        }))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let reduce = AccessibilityOf::of(ctx).reduce_motion;
        with_state(ctx.state_handle().as_ref(), |s: &mut TimedState| {
            s.reduce = reduce;
        });
        let at = ctx.state(|s: &TimedState| s.at).unwrap_or(0.0);
        (self.builder)(at)
    }
}

widget_node_from!(Timed);

/// How far a [`Timed`] has run.
#[derive(Debug)]
pub struct TimedState {
    running: bool,
    over: Duration,
    fall: Duration,
    at: f32,
    stamp: Option<Duration>,
    reduce: bool,
}

impl TimedState {
    /// How far it has run, `0.0 ..= 1.0`.
    #[must_use]
    pub const fn value(&self) -> f32 {
        self.at
    }
}

impl ElementState for TimedState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn widget_updated(&mut self, widget: &WidgetNode) {
        let Some(widget) = widget.downcast_ref::<Timed>() else {
            return;
        };
        if widget.running != self.running {
            // The clock starts from the frame that hears of it.
            self.stamp = None;
        }
        self.running = widget.running;
        self.over = widget.over;
        self.fall = widget.fall;
    }

    fn tick(&mut self, now: Duration) -> bool {
        let dt = self
            .stamp
            .map_or(0.0, |last| now.saturating_sub(last).as_secs_f32());
        self.stamp = Some(now);
        let before = self.at;
        if self.running {
            let over = self.over.as_secs_f32();
            self.at = if over <= 0.0 {
                1.0
            } else {
                (self.at + dt / over).min(1.0)
            };
        } else {
            let fall = self.fall.as_secs_f32();
            self.at = if self.reduce || fall <= 0.0 {
                0.0
            } else {
                (self.at - dt / fall).max(0.0)
            };
        }
        (self.at - before).abs() > f32::EPSILON
    }

    fn is_animating(&self) -> bool {
        if self.running {
            self.at < 1.0
        } else {
            self.at > 0.0
        }
    }
}

// ─── Enter ───────────────────────────────────────────────────────────────

/// A child that rises into place when it mounts, later the higher its index.
///
/// A list of these arrives as a wave rather than a cut. On a device whose tier
/// has no blurred shadows (the low tier) the fade is dropped and only the rise
/// is kept: a fade is an offscreen layer per child, a rise is a translation.
#[derive(Debug, Clone)]
pub struct Enter {
    index: usize,
    rise: f32,
    child: WidgetNode,
    key: Option<Key>,
}

impl Enter {
    /// The step between one child and the next.
    pub const STAGGER: Duration = Duration::from_millis(45);
    /// Later children all arrive together: a long list must not take seconds.
    pub const MAX_STEPS: usize = 8;

    #[must_use]
    pub fn new(index: usize, child: impl Into<WidgetNode>) -> Self {
        Self {
            index,
            rise: 18.0,
            child: child.into(),
            key: None,
        }
    }

    /// How far below its place the child starts, in logical pixels.
    #[must_use]
    pub const fn rise(mut self, rise: f32) -> Self {
        self.rise = rise;
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl Widget for Enter {
    fn debug_name(&self) -> &'static str {
        "Enter"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let fade = ctx.inherit_or(QualityProfile::HIGH).shadow_blur;
        let (child, rise) = (self.child.clone(), self.rise);
        #[allow(clippy::cast_possible_truncation)]
        let steps = self.index.min(Self::MAX_STEPS) as u32;
        // On whole pixels, as every pane in flight is (`on_pixel`): at a
        // fraction of one, everything on the child is drawn afresh each frame.
        let pixels = ctx.inherit_or(ViewMetrics::default()).device_pixel_ratio;
        Sprung::new(1.0)
            .from(0.0)
            .feel(Feel::Flowy)
            .delay(Self::STAGGER * steps)
            .build(move |t| {
                let below = to_pixel(pixels, rise * (1.0 - t));
                let moved: WidgetNode = Transformed::translate(Offset::new(0.0, below))
                    .child(child.clone())
                    .into();
                if fade {
                    Opacity::new(t.clamp(0.0, 1.0)).child(moved).into()
                } else {
                    moved
                }
            })
            .into()
    }
}

widget_node_from!(Enter);

// ─── Press ───────────────────────────────────────────────────────────────

/// A control that sinks under the finger and springs back.
///
/// The child is scaled about its own centre while pressed, a tap fires
/// `on_tap` and (when one was asked for) a haptic tick through
/// [`sense::buzz`](crate::sense::buzz). It is a tab stop with the theme's
/// focus ring, like the framework's `Pressable`.
#[derive(Clone)]
pub struct Press {
    child: WidgetNode,
    on_tap: Option<Rc<dyn Fn()>>,
    on_long_press: Option<Rc<dyn Fn()>>,
    depth: f32,
    dim: f32,
    haptic: Option<HapticPattern>,
    label: Option<String>,
    key: Option<Key>,
}

impl Press {
    #[must_use]
    pub fn new(child: impl Into<WidgetNode>) -> Self {
        Self {
            child: child.into(),
            on_tap: None,
            on_long_press: None,
            depth: 0.05,
            dim: 0.0,
            haptic: Some(HapticPattern::Selection),
            label: None,
            key: None,
        }
    }

    #[must_use]
    pub fn on_tap(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_tap = Some(Rc::new(handler));
        self
    }

    /// A held press: fires once, with a heavier haptic.
    #[must_use]
    pub fn on_long_press(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_long_press = Some(Rc::new(handler));
        self
    }

    /// How much smaller the child is while pressed: 0.05 is five percent.
    #[must_use]
    pub const fn depth(mut self, depth: f32) -> Self {
        self.depth = depth;
        self
    }

    /// How much the child also fades while pressed (0 = not at all).
    #[must_use]
    pub const fn dim(mut self, dim: f32) -> Self {
        self.dim = dim;
        self
    }

    /// The haptic a tap plays; `None` for a silent control.
    #[must_use]
    pub const fn haptic(mut self, haptic: Option<HapticPattern>) -> Self {
        self.haptic = haptic;
        self
    }

    /// What a screen reader calls it. Without one the child speaks for itself.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl fmt::Debug for Press {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Press")
            .field("tappable", &self.on_tap.is_some())
            .finish_non_exhaustive()
    }
}

impl Widget for Press {
    fn debug_name(&self) -> &'static str {
        "Press"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        Some(Box::new(PressState {
            spring: UnitSpring::new(0.0, Feel::Snappy),
            size: Size::ZERO,
            pending: false,
            reduce: false,
        }))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let reduce = AccessibilityOf::of(ctx).reduce_motion;
        let handle = ctx.state_handle();
        with_state(handle.as_ref(), |s: &mut PressState| s.reduce = reduce);
        let (pressed, size) = ctx
            .state(|s: &PressState| (s.spring.value(), s.size))
            .unwrap_or((0.0, Size::ZERO));

        let set = |down: bool| {
            let handle = handle.clone();
            move || {
                with_state(handle.as_ref(), |s: &mut PressState| {
                    // Down is quick; the way back up is allowed its overshoot.
                    s.spring
                        .retune(if down { Feel::Snappy } else { Feel::Flowy });
                    s.spring.retarget(if down { 1.0 } else { 0.0 });
                    s.pending = true;
                });
            }
        };
        let (hold, cancel, release) = (set(true), set(false), set(false));
        let measured = handle.clone();

        // Under reduced motion nothing moves: the press is a dim alone.
        let scale = if reduce {
            1.0
        } else {
            1.0 - self.depth * pressed
        };
        let dim = if reduce { self.dim.max(0.25) } else { self.dim };
        let centre = Offset::new(size.width / 2.0, size.height / 2.0);
        let mut child: WidgetNode = Transformed::new(Transform::scale_around(centre, scale, scale))
            .child(self.child.clone())
            .into();
        // One shape whatever the press: a layer that came and went would
        // remount the child. At full alpha an `Opacity` paints straight through.
        if dim > 0.0 {
            child = Opacity::new(1.0 - dim * pressed.clamp(0.0, 1.0))
                .child(child)
                .into();
        }

        let (on_tap, haptic) = (self.on_tap.clone(), self.haptic);
        let mut detector = GestureDetector::new()
            .focusable(self.on_tap.is_some())
            .focus_ring(
                self.on_tap
                    .is_some()
                    .then(|| ThemeData::of(ctx).colors.focus_ring()),
            )
            .on_tap_down(move |_| hold())
            .on_tap_cancel(cancel)
            .on_tap(move |_| {
                release();
                if let Some(pattern) = haptic {
                    crate::sense::buzz(pattern);
                }
                if let Some(handler) = &on_tap {
                    handler();
                }
            });
        if let Some(held) = self.on_long_press.clone() {
            detector = detector.on_long_press(move |_| {
                crate::sense::buzz(HapticPattern::Medium);
                held();
            });
        }
        let pressable: WidgetNode = detector
            .child(
                Measured::new()
                    .on_measured(Rc::new(move |rect: Rect| {
                        with_state(measured.as_ref(), |s: &mut PressState| s.size = rect.size());
                    }))
                    .child(child),
            )
            .into();
        match &self.label {
            Some(label) => Semantics::button(label.clone()).child(pressable).into(),
            None => pressable,
        }
    }
}

widget_node_from!(Press);

/// [`Press`]'s spring and the child's measured size.
#[derive(Debug)]
pub struct PressState {
    spring: UnitSpring,
    size: Size,
    pending: bool,
    reduce: bool,
}

impl ElementState for PressState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn tick(&mut self, now: Duration) -> bool {
        self.spring.step(now, self.reduce)
    }

    fn is_animating(&self) -> bool {
        self.spring.is_animating()
    }

    fn take_pending(&mut self) -> bool {
        std::mem::take(&mut self.pending)
    }
}

// ─── Scrolling ───────────────────────────────────────────────────────────

/// A scrolling viewport that subscribes to its own offset.
///
/// Reading a `ScrollController`'s offset is a signal read, charged to
/// whichever element is building. Read from a screen's own `build`, it
/// rebuilds the whole screen on every frame of a scroll. Here the read is this
/// element's alone, and the child arrives already built, so a scroll frame
/// rebuilds one element.
///
/// The controller must be attached to the frame's tickers
/// (`scroll.attach(driver.tickers())`) or a fling stops when the finger lifts.
#[derive(Debug)]
struct Scrolling {
    scroll: vieww_element::ScrollController,
    child: WidgetNode,
}

impl Widget for Scrolling {
    fn debug_name(&self) -> &'static str {
        "Scrolling"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        Scrollable::vertical(self.scroll.offset())
            .on_drag(self.scroll.on_drag())
            .on_drag_end(self.scroll.on_drag_end())
            .on_extents(self.scroll.on_extents())
            .child(self.child.clone())
            .into()
    }
}

widget_node_from!(Scrolling);

/// Wrap an already-built body in a vertical scrolling viewport.
#[must_use]
pub fn scrolling(
    scroll: &vieww_element::ScrollController,
    child: impl Into<WidgetNode>,
) -> WidgetNode {
    Scrolling {
        scroll: scroll.clone(),
        child: child.into(),
    }
    .into()
}

// ─── Swipe ───────────────────────────────────────────────────────────────

/// Which way a [`Swipe`] layer leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toward {
    /// A sheet: it rises from the bottom edge and is dragged back down.
    Down,
    /// A pushed screen: it arrives from the right edge and is swiped back.
    Right,
}

/// A release faster than this many layer-lengths a second dismisses, however
/// short the drag.
const THROW: f32 = 1.4;
/// A release past this much of the layer's length dismisses, however slow.
const PAST: f32 = 0.33;

/// What a release does, given where the layer is (`0` in place, `1` gone) and
/// how fast it left the finger, in layer-lengths a second.
#[must_use]
pub fn release_dismisses(at: f32, velocity: f32) -> bool {
    if velocity < -0.2 {
        // Flicked back toward its place: it stays, wherever it was let go.
        return false;
    }
    velocity > THROW || at > PAST
}

/// A layer that slides in, follows a drag, and is thrown away.
///
/// Wrap a pushed screen or a sheet in one. It arrives from its edge on a
/// spring; a drag toward that edge moves it with the finger; letting go past a
/// third of the way, or with a flick, sends it out and calls `on_dismiss`.
/// Setting [`closing`](Self::closing) plays the same exit for a back button.
///
/// The drag is on the layer's own axis only, so a vertical list inside a
/// screen that swipes back sideways still scrolls, and a scroller inside a
/// sheet keeps its own drags.
#[derive(Clone)]
pub struct Swipe {
    child: WidgetNode,
    toward: Toward,
    on_dismiss: Rc<dyn Fn()>,
    closing: bool,
    enter: bool,
    draggable: bool,
    scrim: Option<Color>,
    key: Option<Key>,
}

impl Swipe {
    #[must_use]
    pub fn new(toward: Toward, child: impl Into<WidgetNode>) -> Self {
        Self {
            child: child.into(),
            toward,
            on_dismiss: Rc::new(|| {}),
            closing: false,
            enter: true,
            draggable: true,
            scrim: None,
            key: None,
        }
    }

    /// Called once, when the layer has left: remove it from the tree here.
    #[must_use]
    pub fn on_dismiss(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_dismiss = Rc::new(handler);
        self
    }

    /// `true` plays the exit and then calls `on_dismiss`.
    #[must_use]
    pub const fn closing(mut self, closing: bool) -> Self {
        self.closing = closing;
        self
    }

    /// `false` mounts the layer in place rather than sliding it in.
    #[must_use]
    pub const fn enter(mut self, enter: bool) -> Self {
        self.enter = enter;
        self
    }

    /// `false` keeps the slide in and out but ignores drags: for a screen
    /// whose own content takes every drag (a 3D view that orbits).
    #[must_use]
    pub const fn draggable(mut self, draggable: bool) -> Self {
        self.draggable = draggable;
        self
    }

    /// Dim what is behind with this colour, fading as the layer leaves. The
    /// layer then fills its parent, which must give it a bounded size.
    #[must_use]
    pub const fn scrim(mut self, scrim: Color) -> Self {
        self.scrim = Some(scrim);
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl fmt::Debug for Swipe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Swipe")
            .field("toward", &self.toward)
            .field("closing", &self.closing)
            .finish_non_exhaustive()
    }
}

impl Widget for Swipe {
    fn debug_name(&self) -> &'static str {
        "Swipe"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        let start = if self.enter { 1.0 } else { 0.0 };
        let mut at = UnitSpring::new(start, Feel::Flowy);
        at.retarget(0.0);
        let mut state = SwipeState {
            at,
            dragging: false,
            leaving: false,
            dismissed: false,
            extent: 0.0,
            pending: false,
            reduce: false,
            on_dismiss: Rc::clone(&self.on_dismiss),
        };
        if self.closing {
            state.leave(0.0);
        }
        Some(Box::new(state))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let reduce = AccessibilityOf::of(ctx).reduce_motion;
        let handle = ctx.state_handle();
        let view = ctx.inherit_or(ViewMetrics::default()).size;
        let fallback = match self.toward {
            Toward::Down => view.height,
            Toward::Right => view.width,
        };
        with_state(handle.as_ref(), |s: &mut SwipeState| {
            s.reduce = reduce;
            if s.extent <= 0.0 {
                s.extent = fallback;
            }
        });
        let (at, extent) = ctx
            .state(|s: &SwipeState| (s.at.value(), s.extent))
            .unwrap_or((0.0, fallback));
        let offset = match self.toward {
            Toward::Down => Offset::new(0.0, on_pixel(ctx, at * extent)),
            Toward::Right => Offset::new(on_pixel(ctx, at * extent), 0.0),
        };

        let toward = self.toward;
        let along = move |o: Offset| match toward {
            Toward::Down => o.dy,
            Toward::Right => o.dx,
        };
        let measured = handle.clone();
        let moved: WidgetNode = Measured::new()
            .on_measured(Rc::new(move |rect: Rect| {
                let length = match toward {
                    Toward::Down => rect.size().height,
                    Toward::Right => rect.size().width,
                };
                if length > 0.0 {
                    with_state(measured.as_ref(), |s: &mut SwipeState| s.extent = length);
                }
            }))
            .child(Transformed::translate(offset).child(self.child.clone()))
            .into();

        let layer: WidgetNode = if self.draggable {
            let (start, update, end) = (handle.clone(), handle.clone(), handle);
            GestureDetector::new()
                .drag_axis(match toward {
                    Toward::Down => Axis::Vertical,
                    Toward::Right => Axis::Horizontal,
                })
                .on_drag_start(move |_: DragDetails| {
                    with_state(start.as_ref(), |s: &mut SwipeState| s.grab());
                })
                .on_drag_update(move |d: DragDetails| {
                    with_state(update.as_ref(), |s: &mut SwipeState| s.drag(along(d.delta)));
                })
                .on_drag_end(move |d: DragDetails| {
                    with_state(end.as_ref(), |s: &mut SwipeState| {
                        s.let_go(along(d.velocity));
                    });
                })
                .child(moved)
                .into()
        } else {
            moved
        };

        match self.scrim {
            None => layer,
            Some(color) => {
                let shown = (1.0 - at).clamp(0.0, 1.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let alpha = (f32::from(color.a) * shown) as u8;
                Stack::new()
                    .fit(StackFit::Expand)
                    .children([
                        IgnorePointer::new()
                            .child(Container::new().color(color.with_alpha(alpha)))
                            .into(),
                        layer,
                    ])
                    .into()
            }
        }
    }
}

widget_node_from!(Swipe);

/// Where a [`Swipe`] layer is: `0` in place, `1` gone.
pub struct SwipeState {
    at: UnitSpring,
    dragging: bool,
    leaving: bool,
    dismissed: bool,
    /// The layer's length along its axis, in logical pixels.
    extent: f32,
    pending: bool,
    reduce: bool,
    on_dismiss: Rc<dyn Fn()>,
}

impl fmt::Debug for SwipeState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SwipeState")
            .field("at", &self.at.value())
            .field("dragging", &self.dragging)
            .field("leaving", &self.leaving)
            .finish_non_exhaustive()
    }
}

impl SwipeState {
    fn grab(&mut self) {
        if self.leaving {
            return;
        }
        self.dragging = true;
        let here = self.at.value();
        self.at.jump(here);
        self.pending = true;
    }

    fn drag(&mut self, delta: f32) {
        if !self.dragging || self.extent <= 0.0 {
            return;
        }
        let mut next = self.at.value() + delta / self.extent;
        if next < 0.0 {
            // Past its place the layer resists: a fifth of the finger.
            next = (self.at.value() + delta / self.extent * 0.2).max(-0.04);
        }
        self.at.jump(next.min(1.0));
        self.pending = true;
    }

    fn let_go(&mut self, velocity: f32) {
        if !self.dragging {
            return;
        }
        self.dragging = false;
        let speed = if self.extent > 0.0 {
            velocity / self.extent
        } else {
            0.0
        };
        if release_dismisses(self.at.value(), speed) {
            self.leave(speed);
        } else {
            let here = self.at.value();
            self.at.throw(here, speed, 0.0, Feel::Flowy);
        }
        self.pending = true;
    }

    fn leave(&mut self, speed: f32) {
        self.leaving = true;
        self.dragging = false;
        let here = self.at.value();
        // No overshoot on the way out: there is nothing to settle against.
        self.at.throw(here, speed.max(0.0), 1.0, Feel::Snappy);
        self.pending = true;
    }
}

impl ElementState for SwipeState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn widget_updated(&mut self, widget: &WidgetNode) {
        let Some(widget) = widget.downcast_ref::<Swipe>() else {
            return;
        };
        self.on_dismiss = Rc::clone(&widget.on_dismiss);
        if widget.closing && !self.leaving {
            self.leave(0.0);
        }
    }

    fn tick(&mut self, now: Duration) -> bool {
        if self.dragging {
            return false;
        }
        let changed = self.at.step(now, self.reduce);
        if self.leaving && !self.dismissed && (self.at.value() >= 0.985 || !self.at.is_animating())
        {
            self.dismissed = true;
            self.at.jump(1.0);
            (self.on_dismiss)();
            return true;
        }
        changed
    }

    fn is_animating(&self) -> bool {
        !self.dragging && !self.dismissed && self.at.is_animating()
    }

    fn take_pending(&mut self) -> bool {
        std::mem::take(&mut self.pending)
    }
}

// ─── Pager ───────────────────────────────────────────────────────────────

/// How far past the first or last page a drag may pull, in pages.
const EDGE_GIVE: f32 = 0.18;

/// The page a release settles on: the one under the finger, or its neighbour
/// in the direction of a flick. `velocity` is in pages a second, positive
/// toward later pages; never more than one page from where the drag began.
#[must_use]
pub fn page_after_release(at: f32, velocity: f32, began: usize, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let projected = (at + velocity * 0.18).round();
    #[allow(clippy::cast_precision_loss)]
    let (low, high) = (
        began.saturating_sub(1) as f32,
        (began + 1).min(count - 1) as f32,
    );
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let page = projected.clamp(low, high).max(0.0) as usize;
    page
}

/// Builds page `index`.
pub type PageBuilder = Rc<dyn Fn(usize) -> WidgetNode>;

/// Pages side by side, swiped between.
///
/// Controlled: `page` is the page to show and `on_page` says when a swipe
/// chose another, so a tab bar and the pager stay one piece of state. Changing
/// `page` from outside (a tab tapped) slides there.
///
/// Only the pages on screen are built: one at rest, two while moving. A page
/// that scrolled out is unmounted, so its own scroll position should live in
/// the app's state rather than in the page.
///
/// It fills its parent, which must give it a bounded size.
#[derive(Clone)]
pub struct Pager {
    page: usize,
    count: usize,
    builder: PageBuilder,
    on_page: Rc<dyn Fn(usize)>,
    key: Option<Key>,
}

impl Pager {
    #[must_use]
    pub fn new(count: usize, page: usize, builder: impl Fn(usize) -> WidgetNode + 'static) -> Self {
        Self {
            page: page.min(count.saturating_sub(1)),
            count,
            builder: Rc::new(builder),
            on_page: Rc::new(|_| {}),
            key: None,
        }
    }

    /// Called when a swipe settles on another page.
    #[must_use]
    pub fn on_page(mut self, handler: impl Fn(usize) + 'static) -> Self {
        self.on_page = Rc::new(handler);
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl fmt::Debug for Pager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pager")
            .field("page", &self.page)
            .field("count", &self.count)
            .finish_non_exhaustive()
    }
}

impl Widget for Pager {
    fn debug_name(&self) -> &'static str {
        "Pager"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        #[allow(clippy::cast_precision_loss)]
        let at = UnitSpring::new(self.page as f32, Feel::Flowy);
        Some(Box::new(PagerState {
            at,
            page: self.page,
            began: self.page,
            count: self.count,
            dragging: false,
            width: 0.0,
            pending: false,
            reduce: false,
            on_page: Rc::clone(&self.on_page),
        }))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let reduce = AccessibilityOf::of(ctx).reduce_motion;
        let handle = ctx.state_handle();
        let fallback = ctx.inherit_or(ViewMetrics::default()).size.width;
        with_state(handle.as_ref(), |s: &mut PagerState| {
            s.reduce = reduce;
            if s.width <= 0.0 {
                s.width = fallback;
            }
        });
        #[allow(clippy::cast_precision_loss)]
        let (at, width) = ctx
            .state(|s: &PagerState| (s.at.value(), s.width))
            .unwrap_or((self.page as f32, fallback));

        let mut layers: Vec<WidgetNode> = Vec::with_capacity(2);
        for index in 0..self.count {
            #[allow(clippy::cast_precision_loss)]
            let from_here = index as f32 - at;
            if from_here.abs() >= 0.999 {
                continue;
            }
            #[allow(clippy::cast_possible_wrap)]
            let key = Key::from(index as i64);
            layers.push(
                Positioned::fill()
                    .key(key)
                    .child(
                        Transformed::translate(Offset::new(on_pixel(ctx, from_here * width), 0.0))
                            .child((self.builder)(index)),
                    )
                    .into(),
            );
        }

        let (measured, start, update, end) =
            (handle.clone(), handle.clone(), handle.clone(), handle);
        GestureDetector::new()
            .drag_axis(Axis::Horizontal)
            .on_drag_start(move |_: DragDetails| {
                with_state(start.as_ref(), |s: &mut PagerState| s.grab());
            })
            .on_drag_update(move |d: DragDetails| {
                with_state(update.as_ref(), |s: &mut PagerState| s.drag(d.delta.dx));
            })
            .on_drag_end(move |d: DragDetails| {
                with_state(end.as_ref(), |s: &mut PagerState| s.let_go(d.velocity.dx));
            })
            .child(
                Measured::new()
                    .on_measured(Rc::new(move |rect: Rect| {
                        let width = rect.size().width;
                        if width > 0.0 {
                            with_state(measured.as_ref(), |s: &mut PagerState| s.width = width);
                        }
                    }))
                    .child(Clip::rect().child(Stack::new().fit(StackFit::Expand).children(layers))),
            )
            .into()
    }
}

widget_node_from!(Pager);

/// Where a [`Pager`] is, in pages.
pub struct PagerState {
    at: UnitSpring,
    /// The page last settled on or told to show.
    page: usize,
    /// The page the current drag started from.
    began: usize,
    count: usize,
    dragging: bool,
    width: f32,
    pending: bool,
    reduce: bool,
    on_page: Rc<dyn Fn(usize)>,
}

impl fmt::Debug for PagerState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PagerState")
            .field("at", &self.at.value())
            .field("page", &self.page)
            .field("dragging", &self.dragging)
            .finish_non_exhaustive()
    }
}

impl PagerState {
    #[allow(clippy::cast_precision_loss)]
    fn last(&self) -> f32 {
        self.count.saturating_sub(1) as f32
    }

    fn grab(&mut self) {
        self.dragging = true;
        self.began = self.page;
        let here = self.at.value();
        self.at.jump(here);
        self.pending = true;
    }

    fn drag(&mut self, dx: f32) {
        if !self.dragging || self.width <= 0.0 {
            return;
        }
        let step = -dx / self.width;
        let here = self.at.value();
        let outside = here < 0.0 || here > self.last();
        // Past either end the strip resists, and gives only so far.
        let next = here + if outside { step * 0.3 } else { step };
        self.at
            .jump(next.clamp(-EDGE_GIVE, self.last() + EDGE_GIVE));
        self.pending = true;
    }

    fn let_go(&mut self, velocity_px: f32) {
        if !self.dragging {
            return;
        }
        self.dragging = false;
        let speed = if self.width > 0.0 {
            -velocity_px / self.width
        } else {
            0.0
        };
        let here = self.at.value();
        let page = page_after_release(here, speed, self.began, self.count);
        #[allow(clippy::cast_precision_loss)]
        self.at.throw(here, speed, page as f32, Feel::Flowy);
        self.pending = true;
        if page != self.page {
            self.page = page;
            crate::sense::buzz(HapticPattern::Selection);
            (self.on_page)(page);
        }
    }
}

impl ElementState for PagerState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn widget_updated(&mut self, widget: &WidgetNode) {
        let Some(widget) = widget.downcast_ref::<Pager>() else {
            return;
        };
        self.on_page = Rc::clone(&widget.on_page);
        self.count = widget.count;
        if widget.page != self.page && !self.dragging {
            self.page = widget.page;
            #[allow(clippy::cast_precision_loss)]
            self.at.retarget(widget.page as f32);
        }
    }

    fn tick(&mut self, now: Duration) -> bool {
        if self.dragging {
            return false;
        }
        self.at.step(now, self.reduce)
    }

    fn is_animating(&self) -> bool {
        !self.dragging && self.at.is_animating()
    }

    fn take_pending(&mut self) -> bool {
        std::mem::take(&mut self.pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// Tick `state` at 60 fps until it stops, returning the frames it took.
    fn run(state: &mut dyn ElementState, from: u64) -> u64 {
        let mut frames = 0;
        while state.is_animating() && frames < 600 {
            frames += 1;
            state.tick(ms(from + frames * 16));
        }
        frames
    }

    #[test]
    fn a_timed_value_is_full_exactly_when_its_time_is_up_reduced_motion_or_not() {
        for reduce in [false, true] {
            let mut state = TimedState {
                running: false,
                over: Duration::from_millis(400),
                fall: Duration::from_millis(120),
                at: 0.0,
                stamp: None,
                reduce,
            };
            assert!(!state.is_animating(), "idle, it costs no frames");
            let held = Timed::new(true, Duration::from_millis(400));
            state.widget_updated(&WidgetNode::from(held.clone()));
            assert!(state.is_animating());
            state.tick(ms(1000));
            assert_eq!(state.value(), 0.0, "the clock starts at the first frame");
            state.tick(ms(1200));
            assert!(
                (state.value() - 0.5).abs() < 1e-4,
                "half the time, half full (reduce {reduce}): {}",
                state.value()
            );
            state.tick(ms(1390));
            assert!(state.value() < 1.0, "not full before its time");
            state.tick(ms(1400));
            assert!((state.value() - 1.0).abs() < 1e-5);
            assert!(!state.is_animating(), "full: nothing more is owed");

            // Let go early: it falls back (at once under reduced motion).
            let mut state = TimedState {
                running: true,
                over: Duration::from_millis(400),
                fall: Duration::from_millis(120),
                at: 0.6,
                stamp: Some(ms(2000)),
                reduce,
            };
            state.widget_updated(&WidgetNode::from(Timed::new(
                false,
                Duration::from_millis(400),
            )));
            state.tick(ms(2016));
            state.tick(ms(2076));
            if reduce {
                assert_eq!(state.value(), 0.0);
            } else {
                // Sixty of its hundred and twenty milliseconds: half a
                // whole fill has drained.
                assert!((state.value() - 0.1).abs() < 1e-3, "{}", state.value());
                run(&mut state, 2076);
                assert_eq!(state.value(), 0.0);
            }
            assert!(!state.is_animating());
        }
    }

    #[test]
    fn a_unit_spring_overshoots_and_then_rests_exactly_on_its_target() {
        let mut spring = UnitSpring::new(0.0, Feel::Flowy);
        spring.retarget(1.0);
        let (mut peak, mut frames) = (0.0_f32, 0_u64);
        while spring.is_animating() && frames < 600 {
            frames += 1;
            spring.step(ms(frames * 16), false);
            peak = peak.max(spring.value());
        }
        assert!(peak > 1.005, "no overshoot: peaked at {peak}");
        assert!((spring.value() - 1.0).abs() < 1e-6, "rests on the target");
        assert!(frames < 120, "took {frames} frames");
    }

    #[test]
    fn reduced_motion_lands_in_one_step() {
        let mut spring = UnitSpring::new(0.0, Feel::Flowy);
        spring.retarget(1.0);
        assert!(spring.step(ms(16), true));
        assert!((spring.value() - 1.0).abs() < 1e-6);
        assert!(!spring.is_animating());
    }

    #[test]
    fn a_fresh_sprung_rests_and_a_new_target_is_travelled_to() {
        let mut state = SprungState::new(&Sprung::new(1.0));
        assert!(!state.is_animating(), "nothing slides in uninvited");

        state.widget_updated(&WidgetNode::from(Sprung::new(0.0)));
        assert!(state.is_animating());
        state.tick(ms(0));
        state.tick(ms(80));
        let midway = state.value();
        assert!(midway > 0.0 && midway < 1.0, "midway: {midway}");
        run(&mut state, 80);
        assert!(state.value().abs() < 1e-6);
    }

    #[test]
    fn a_delayed_sprung_holds_still_until_its_turn() {
        let widget = Sprung::new(1.0).from(0.0).delay(ms(90));
        let mut state = SprungState::new(&widget);
        assert!(state.is_animating(), "it has a journey booked");
        state.tick(ms(1000));
        state.tick(ms(1060));
        assert!(state.value().abs() < 1e-6, "moved before its delay");
        state.tick(ms(1100));
        state.tick(ms(1200));
        assert!(state.value() > 0.1, "never started: {}", state.value());
    }

    fn swipe() -> (SwipeState, Rc<std::cell::Cell<u32>>) {
        let gone = Rc::new(std::cell::Cell::new(0));
        let count = Rc::clone(&gone);
        let state = SwipeState {
            at: UnitSpring::new(0.0, Feel::Flowy),
            dragging: false,
            leaving: false,
            dismissed: false,
            extent: 400.0,
            pending: false,
            reduce: false,
            on_dismiss: Rc::new(move || count.set(count.get() + 1)),
        };
        (state, gone)
    }

    #[test]
    fn the_layer_tracks_the_finger_exactly_while_it_is_down() {
        let (mut state, _) = swipe();
        state.grab();
        state.drag(100.0);
        assert!((state.at.value() - 0.25).abs() < 1e-5);
        assert!(!state.is_animating(), "no spring between finger and layer");
    }

    #[test]
    fn a_short_slow_drag_springs_back_and_dismisses_nothing() {
        let (mut state, gone) = swipe();
        state.grab();
        state.drag(80.0);
        state.let_go(40.0);
        run(&mut state, 0);
        assert!(state.at.value().abs() < 1e-5);
        assert_eq!(gone.get(), 0);
    }

    #[test]
    fn a_drag_past_a_third_leaves_and_dismisses_exactly_once() {
        let (mut state, gone) = swipe();
        state.grab();
        state.drag(180.0);
        state.let_go(0.0);
        let frames = run(&mut state, 0);
        assert_eq!(gone.get(), 1, "after {frames} frames");
        state.tick(ms(5000));
        state.tick(ms(5016));
        assert_eq!(gone.get(), 1, "dismissed twice");
    }

    #[test]
    fn a_flick_dismisses_from_anywhere_and_a_flick_back_never_does() {
        assert!(release_dismisses(0.05, 2.0));
        assert!(!release_dismisses(0.05, 0.3));
        assert!(
            !release_dismisses(0.6, -1.0),
            "thrown back toward its place"
        );
        assert!(release_dismisses(0.5, 0.0));
    }

    #[test]
    fn dragging_past_its_place_resists() {
        let (mut state, _) = swipe();
        state.grab();
        state.drag(-200.0);
        assert!(state.at.value() >= -0.04 - 1e-6, "{}", state.at.value());
    }

    #[test]
    fn closing_plays_the_exit_then_dismisses() {
        let (mut state, gone) = swipe();
        let keep = Rc::clone(&state.on_dismiss);
        let closing = Swipe::new(Toward::Down, SizedBox::shrink())
            .closing(true)
            .on_dismiss(move || keep());
        state.widget_updated(&WidgetNode::from(closing));
        assert!(state.is_animating());
        run(&mut state, 0);
        assert_eq!(gone.get(), 1);
    }

    fn pager(page: usize) -> (PagerState, Rc<std::cell::Cell<usize>>) {
        let told = Rc::new(std::cell::Cell::new(usize::MAX));
        let tell = Rc::clone(&told);
        #[allow(clippy::cast_precision_loss)]
        let state = PagerState {
            at: UnitSpring::new(page as f32, Feel::Flowy),
            page,
            began: page,
            count: 4,
            dragging: false,
            width: 400.0,
            pending: false,
            reduce: false,
            on_page: Rc::new(move |p| tell.set(p)),
        };
        (state, told)
    }

    #[test]
    fn a_swipe_left_goes_to_the_next_page_and_says_so_once() {
        let (mut state, told) = pager(1);
        state.grab();
        state.drag(-260.0);
        assert!((state.at.value() - 1.65).abs() < 1e-4, "tracks the finger");
        state.let_go(-50.0);
        assert_eq!(told.get(), 2);
        run(&mut state, 0);
        assert!((state.at.value() - 2.0).abs() < 1e-5);
    }

    #[test]
    fn the_first_page_gives_a_little_and_comes_back() {
        let (mut state, told) = pager(0);
        state.grab();
        state.drag(900.0);
        assert!(state.at.value() >= -EDGE_GIVE - 1e-6);
        assert!(state.at.value() < 0.0, "it should give a little");
        state.let_go(0.0);
        run(&mut state, 0);
        assert!(state.at.value().abs() < 1e-5);
        assert_eq!(told.get(), usize::MAX, "no page change was announced");
    }

    #[test]
    fn a_tab_tapped_elsewhere_slides_the_pager_there() {
        let (mut state, told) = pager(0);
        state.widget_updated(&WidgetNode::from(Pager::new(4, 3, |_| {
            SizedBox::shrink().into()
        })));
        assert!(state.is_animating());
        run(&mut state, 0);
        assert!((state.at.value() - 3.0).abs() < 1e-5);
        assert_eq!(told.get(), usize::MAX, "the caller already knows");
    }

    #[test]
    fn a_release_settles_on_the_nearest_page_or_the_flicked_one() {
        // A small drag with no speed stays.
        assert_eq!(page_after_release(1.2, 0.0, 1, 4), 1);
        // Past half way goes on.
        assert_eq!(page_after_release(1.6, 0.0, 1, 4), 2);
        // A flick goes on from a short drag, and back the other way.
        assert_eq!(page_after_release(1.1, 3.0, 1, 4), 2);
        assert_eq!(page_after_release(0.9, -3.0, 1, 4), 0);
        // Never more than one page, never off either end.
        assert_eq!(page_after_release(1.4, 40.0, 1, 4), 2);
        assert_eq!(page_after_release(3.1, 9.0, 3, 4), 3);
        assert_eq!(page_after_release(-0.1, -9.0, 0, 4), 0);
        assert_eq!(page_after_release(0.0, 0.0, 0, 0), 0);
    }
}
