//! Controls that notice the pointer coming (UX-05).
//!
//! A phone has an accelerometer; a desktop's sensor for where the hand is, is
//! the pointer. Hover says "the pointer is on me" and nothing before that.
//! These two say how *near* it is, so a thin seam can fatten before the arrow
//! reaches it and a list can carry a soft light under the hand:
//!
//! | piece | for | what it does |
//! |---|---|---|
//! | [`Near`] | anything that should wake as the pointer approaches | rebuilds its child with a [`Proximity`]: `0` out of reach, `1` on it |
//! | [`Spotlight`] | a list, a bar, a card | a soft light under the pointer, clipped to the child |
//!
//! # The rules they keep
//!
//! * **The hand is never behind a spring.** While the pointer is in reach the
//!   answer is where it is *now*. Only the letting go is eased — a pointer
//!   that leaves the window mid-glow fades out rather than cutting.
//! * **Nothing near, nothing spent.** A zone the pointer is nowhere near is
//!   not told about it moving, so it does not rebuild. With no pointer at all
//!   (a phone, a headless render) a `Near` is its child and nothing else.
//! * **Decoration is the device's to refuse.** [`Spotlight`] is a gradient
//!   repainted on every pointer move; where the quality profile has no soft
//!   effects ([`glows`]) it is exactly its child. [`Near`] always answers,
//!   because what it drives is usually an affordance, not an ornament.

use std::any::Any;
use std::cell::Cell;
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use vieww_foundation::{Color, Gradient, Key, Offset, QualityProfile, Rect};
use vieww_widget::prelude::*;
use vieww_widget::{widget_node_from, ElementState, PointerSense, Proximity, ZoneId};

/// Whether a soft light under the pointer is worth drawing here. The gate
/// [`Spotlight`] uses, named so an app's own glows can ask.
#[must_use]
pub fn glows(ctx: &BuildContext) -> bool {
    ctx.inherit_or(QualityProfile::HIGH).shadow_blur
}

/// How long a let-go takes to fade, as a time constant.
const RELEASE_TAU: f32 = 0.09;
/// Below this a fading nearness is nothing.
const RESTED: f32 = 0.004;

/// Builds a [`Near`]'s child from how near the pointer is.
pub type NearBuilder = Rc<dyn Fn(Proximity) -> WidgetNode>;

/// Rebuilds its child as the pointer approaches.
///
/// `reach` is how far out, in logical pixels, the child starts to notice.
/// The builder gets a [`Proximity`]: `nearness` runs from `0.0` at the reach
/// to `1.0` on the child itself, and `at` is the pointer relative to the
/// child's top-left corner.
///
/// ```ignore
/// // A seam that fattens before the pointer arrives.
/// Near::new(18.0, |near| seam(2.0 + 2.0 * near.nearness))
/// ```
///
/// The child must keep its *size* whatever the nearness: its rectangle is
/// what the nearness is measured against, and a child that grows as the
/// pointer approaches moves the thing being approached.
#[derive(Clone)]
pub struct Near {
    reach: f32,
    builder: NearBuilder,
    key: Option<Key>,
}

impl Near {
    #[must_use]
    pub fn new(reach: f32, builder: impl Fn(Proximity) -> WidgetNode + 'static) -> Self {
        Self {
            reach: reach.max(0.0),
            builder: Rc::new(builder),
            key: None,
        }
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl fmt::Debug for Near {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Near")
            .field("reach", &self.reach)
            .finish_non_exhaustive()
    }
}

/// What the zone's notification and the element's state share.
#[derive(Default)]
struct Heard {
    /// The latest answer from the sense.
    now: Cell<Proximity>,
    /// It changed since the state last looked.
    fresh: Cell<bool>,
    /// Where the child was last painted, for a reach that changes.
    rect: Cell<Option<Rect>>,
}

impl Widget for Near {
    fn debug_name(&self) -> &'static str {
        "Near"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        Some(Box::new(NearState::default()))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        // No pointer published: a phone, a headless render. The child, as if
        // this were not here.
        let Some(sense) = ctx.inherit::<PointerSense>() else {
            return (self.builder)(Proximity::default());
        };
        let reduce = AccessibilityOf::of(ctx).reduce_motion;
        if let Some(handle) = ctx.state_handle() {
            if let Ok(mut state) = handle.try_borrow_mut() {
                if let Some(state) = state.as_any_mut().downcast_mut::<NearState>() {
                    state.reduce = reduce;
                    state.attach(&sense, self.reach);
                }
            }
        }
        let Some((shown, zone, heard)) =
            ctx.state(|s: &NearState| (s.shown(), s.zone, Rc::clone(&s.heard)))
        else {
            return (self.builder)(Proximity::default());
        };
        let child = (self.builder)(shown);
        let Some(zone) = zone else { return child };
        let (sense, reach) = ((*sense).clone(), self.reach);
        Measured::new()
            .on_measured(Rc::new(move |rect: Rect| {
                heard.rect.set(Some(rect));
                sense.place(zone, rect, reach);
            }))
            .child(child)
            .into()
    }
}

widget_node_from!(Near);

/// A [`Near`]'s zone and the answer it is showing.
#[derive(Default)]
pub struct NearState {
    sense: Option<PointerSense>,
    zone: Option<ZoneId>,
    reach: f32,
    heard: Rc<Heard>,
    /// The nearness on screen: the sense's own while the pointer is in
    /// reach, fading after it lets go.
    nearness: f32,
    /// Where the pointer last was while in reach, kept through the fade so
    /// the light goes out where it was.
    at: Option<Offset>,
    inside: bool,
    stamp: Option<Duration>,
    reduce: bool,
}

impl fmt::Debug for NearState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NearState")
            .field("zone", &self.zone)
            .field("nearness", &self.nearness)
            .finish_non_exhaustive()
    }
}

impl NearState {
    /// Watch `sense` (once), with this reach.
    fn attach(&mut self, sense: &PointerSense, reach: f32) {
        if self.sense.as_ref() != Some(sense) {
            self.detach();
            let heard = Rc::clone(&self.heard);
            self.zone = Some(sense.watch(reach, move |near| {
                heard.now.set(near);
                heard.fresh.set(true);
            }));
            self.sense = Some(sense.clone());
            self.reach = reach;
            return;
        }
        if (reach - self.reach).abs() > f32::EPSILON {
            self.reach = reach;
            if let (Some(zone), Some(rect)) = (self.zone, self.heard.rect.get()) {
                sense.place(zone, rect, reach);
            }
        }
    }

    fn detach(&mut self) {
        if let (Some(sense), Some(zone)) = (self.sense.take(), self.zone.take()) {
            sense.forget(zone);
        }
    }

    /// What the child is built from.
    fn shown(&self) -> Proximity {
        Proximity {
            nearness: self.nearness,
            at: if self.nearness > 0.0 { self.at } else { None },
            inside: self.inside,
        }
    }

    /// The nearness on screen.
    #[must_use]
    pub const fn nearness(&self) -> f32 {
        self.nearness
    }
}

impl Drop for NearState {
    fn drop(&mut self) {
        // A zone that outlives its widget is a handler called for nothing.
        self.detach();
    }
}

impl ElementState for NearState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn tick(&mut self, now: Duration) -> bool {
        let dt = self
            .stamp
            .map_or(0.0, |last| now.saturating_sub(last).as_secs_f32());
        self.stamp = Some(now);
        let heard = self.heard.now.get();
        let fresh = self.heard.fresh.replace(false);
        let before = self.shown();

        if heard.at.is_some() {
            // In reach: where the hand is, now.
            self.nearness = heard.nearness;
            self.at = heard.at;
            self.inside = heard.inside;
        } else {
            self.inside = false;
            if self.reduce || self.nearness <= RESTED {
                self.nearness = 0.0;
            } else if !fresh {
                // Let go: fade from where it was. The frame that hears of it
                // only starts the clock.
                self.nearness *= (-dt / RELEASE_TAU).exp();
                if self.nearness <= RESTED {
                    self.nearness = 0.0;
                }
            }
        }
        self.shown() != before
    }

    fn is_animating(&self) -> bool {
        // Something heard and not yet shown, or a fade still running.
        self.heard.fresh.get() || (self.heard.now.get().at.is_none() && self.nearness > 0.0)
    }
}

// ─── Spotlight ───────────────────────────────────────────────────────────

/// A soft light under the pointer, clipped to its child.
///
/// The light is brightest where the pointer is and gone by `radius`; it
/// rises as the pointer comes within `reach` of the child and follows it
/// across. It sits *over* the child and takes no input, so keep `color`
/// faint — a tenth of the ink colour reads as light, more reads as fog.
///
/// ```ignore
/// Spotlight::new(file_list).color(Color::rgba(255, 255, 255, 22)).radius(140.0)
/// ```
///
/// Where the device's quality profile has no soft effects this is exactly
/// its child: no zone is watched and nothing is repainted as the pointer
/// moves.
#[derive(Clone)]
pub struct Spotlight {
    child: WidgetNode,
    color: Color,
    radius: f32,
    reach: f32,
    corner: f32,
    key: Option<Key>,
}

impl Spotlight {
    #[must_use]
    pub fn new(child: impl Into<WidgetNode>) -> Self {
        Self {
            child: child.into(),
            color: Color::rgba(255, 255, 255, 20),
            radius: 120.0,
            reach: 0.0,
            corner: 0.0,
            key: None,
        }
    }

    /// The light at its centre, alpha included.
    #[must_use]
    pub const fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// How far the light spreads, in logical pixels.
    #[must_use]
    pub const fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// How far outside the child the light starts to rise. `0` (the default)
    /// lights only under the pointer.
    #[must_use]
    pub const fn reach(mut self, reach: f32) -> Self {
        self.reach = reach;
        self
    }

    /// The child's corner radius, so the light is clipped to its shape.
    #[must_use]
    pub const fn corner(mut self, corner: f32) -> Self {
        self.corner = corner;
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl fmt::Debug for Spotlight {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Spotlight")
            .field("radius", &self.radius)
            .field("reach", &self.reach)
            .finish_non_exhaustive()
    }
}

/// `color` with its alpha scaled by `k`.
fn faded(color: Color, k: f32) -> Color {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a fraction of a u8 is a u8"
    )]
    let a = (f32::from(color.a) * k.clamp(0.0, 1.0)).round() as u8;
    Color::rgba(color.r, color.g, color.b, a)
}

impl Widget for Spotlight {
    fn debug_name(&self) -> &'static str {
        "Spotlight"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        if !glows(ctx) || self.radius <= 0.0 || self.color.a == 0 {
            return self.child.clone();
        }
        let (child, color, radius, corner) =
            (self.child.clone(), self.color, self.radius, self.corner);
        Near::new(self.reach, move |near| {
            let (Some(at), true) = (near.at, near.nearness > 0.0) else {
                // Same shape lit or not, so the child keeps its element.
                return Stack::new().children([child.clone()]).into();
            };
            let lit = faded(color, near.nearness);
            let light = Container::new().gradient(
                Gradient::radial_fill()
                    .with_stops(&[(0.0, lit), (1.0, faded(color, 0.0))])
                    .with_dither(),
            );
            let placed = Positioned::new()
                .left(at.dx - radius)
                .top(at.dy - radius)
                .width(radius * 2.0)
                .height(radius * 2.0)
                .child(light);
            let over = Positioned::new()
                .left(0.0)
                .top(0.0)
                .right(0.0)
                .bottom(0.0)
                .child(
                    IgnorePointer::new().child(
                        Clip::rounded(corner)
                            .child(Stack::new().fit(StackFit::Expand).children([placed.into()])),
                    ),
                );
            Stack::new()
                .children([child.clone(), WidgetNode::from(over)])
                .into()
        })
        .into()
    }
}

widget_node_from!(Spotlight);

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    const BOX: Rect = Rect::new(100.0, 100.0, 200.0, 140.0);

    /// A state watching `sense` with its child painted at [`BOX`].
    fn placed(sense: &PointerSense, reach: f32) -> NearState {
        let mut state = NearState::default();
        state.attach(sense, reach);
        sense.place(state.zone.unwrap(), BOX, reach);
        state.heard.rect.set(Some(BOX));
        state
    }

    #[test]
    fn in_reach_the_answer_is_where_the_hand_is_now() {
        let sense = PointerSense::new();
        let mut state = placed(&sense, 40.0);
        assert!(!state.is_animating(), "nothing near, nothing owed");

        sense.moved(Some(Offset::new(80.0, 120.0)));
        assert!(state.is_animating(), "heard, not yet shown");
        assert!(state.tick(ms(16)));
        assert!((state.nearness() - 0.5).abs() < 1e-6, "no spring between");
        assert_eq!(state.shown().at, Some(Offset::new(-20.0, 20.0)));
        assert!(!state.is_animating(), "shown: at rest until it moves again");

        sense.moved(Some(Offset::new(150.0, 120.0)));
        assert!(state.tick(ms(32)));
        assert_eq!(state.nearness(), 1.0);
        assert!(state.shown().inside);
        // A frame with nothing new changes nothing.
        assert!(!state.tick(ms(48)));
    }

    #[test]
    fn letting_go_fades_where_it_was_and_then_costs_nothing() {
        let sense = PointerSense::new();
        let mut state = placed(&sense, 40.0);
        sense.moved(Some(Offset::new(150.0, 120.0)));
        state.tick(ms(16));

        // The pointer leaves the window from on top of it.
        sense.moved(None);
        state.tick(ms(32));
        assert_eq!(state.nearness(), 1.0, "the frame that hears only starts");
        let mut frames = 0_u64;
        let mut last = state.nearness();
        while state.is_animating() && frames < 200 {
            frames += 1;
            state.tick(ms(32 + frames * 16));
            assert!(state.nearness() <= last, "it only fades");
            last = state.nearness();
            if state.nearness() > 0.0 {
                assert_eq!(
                    state.shown().at,
                    Some(Offset::new(50.0, 20.0)),
                    "the light goes out where the pointer was"
                );
            }
        }
        assert_eq!(state.nearness(), 0.0);
        assert!((15..=45).contains(&frames), "about half a second: {frames}");
        assert_eq!(state.shown(), Proximity::default());
    }

    #[test]
    fn reduced_motion_lets_go_at_once() {
        let sense = PointerSense::new();
        let mut state = placed(&sense, 40.0);
        state.reduce = true;
        sense.moved(Some(Offset::new(150.0, 120.0)));
        state.tick(ms(16));
        sense.moved(None);
        state.tick(ms(32));
        assert_eq!(state.nearness(), 0.0);
        assert!(!state.is_animating());
    }

    #[test]
    fn a_dropped_state_stops_watching() {
        let sense = PointerSense::new();
        let state = placed(&sense, 40.0);
        assert_eq!(sense.zones(), 1);
        drop(state);
        assert_eq!(sense.zones(), 0);
    }

    #[test]
    fn a_new_reach_is_asked_against_where_the_pointer_already_is() {
        let sense = PointerSense::new();
        let mut state = placed(&sense, 10.0);
        sense.moved(Some(Offset::new(70.0, 120.0)));
        state.tick(ms(16));
        assert_eq!(state.nearness(), 0.0, "30 px away, 10 px of reach");
        state.attach(&sense, 60.0);
        state.tick(ms(32));
        assert!((state.nearness() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_faded_colour_keeps_its_hue() {
        let c = Color::rgba(10, 20, 30, 200);
        assert_eq!(faded(c, 0.5), Color::rgba(10, 20, 30, 100));
        assert_eq!(faded(c, 0.0).a, 0);
        assert_eq!(faded(c, 2.0), c);
    }
}
