//! Sliding pages: the studio's multi-item surfaces move the way Wright's
//! sessions do.
//!
//! # What this replaces
//!
//! A sidebar view, a panel tab or any other "one of several" surface used to
//! swap its content in a single frame. Only the three-point marker under the
//! tab moved; the thing the marker points at did not. Recorded with
//! `examples/motion`, a view switch was one frame of change and then nothing.
//!
//! # The model
//!
//! The pages sit on one horizontal track in their own order. Choosing another
//! one moves the track: the page being left slides out on one side while the
//! one chosen slides in from the other, joined edge to edge. Going right in
//! the list slides left, and back again.
//!
//! # It is a spring, and it can be held
//!
//! The first version eased over a fixed 420 ms, which had two faults a hand
//! finds at once. Choosing a third page while the track was still moving
//! *jumped* — the curve restarted from a page that was not where the picture
//! was — and nothing could be done to the track except wait for it. Now the
//! track's place is one spring ([`TrackState`]):
//!
//! * **A change mid-flight bends.** The page most on screen stays where it
//!   is and the new one joins it; the spring keeps the speed it had.
//! * **Two fingers move it** (a trackpad swipe, a sideways wheel) on the
//!   tracks that ask for it ([`track_swiped`]). The page follows the fingers
//!   with nothing between them and it, the neighbour comes in beside it, and
//!   past a third of the way — or on a flick — letting go settles on the
//!   neighbour; short of it, the page springs back. The first and the last
//!   page give a little and resist.
//!
//! # What it costs
//!
//! Only two pages are ever on the track: the one at home and one beside it
//! (the one being left, or the neighbour a swipe is pulling in). Both are
//! built in the *caller's* build, and the per-frame work is two translations
//! — a paint-time transform, no relayout — which is what keeps the motion
//! light. A settled track is one page in a one-child stack and asks for no
//! frames.
//!
//! Each page is keyed by its index, so the page being left keeps its element
//! (and its scroll, and its state) while it moves, rather than being remounted
//! into a new position.
//!
//! Reduce Motion, a shell built headless and a device that may not travel
//! (`vieww_ui_kit::layer::travels`) jump; a swipe there still changes the
//! page, in one frame.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use vieww_foundation::{Axis, Color, Offset, ScrollEvent};
use vieww_ui_kit::flow::{Feel, UnitSpring};
use vieww_widget::prelude::*;
use vieww_widget::{
    widget_node_from, Clip, Container, ElementState, LayoutBuilder, Positioned, SizedBox, Stack,
    StackFit, Transformed,
};

/// How far a swipe has to carry the page, in widths, for letting go to
/// settle on the neighbour.
pub const COMMIT: f32 = 0.33;
/// A swipe let go faster than this, in widths a second, is a flick: it
/// settles on the neighbour however short it was.
pub const FLICK: f32 = 1.4;
/// How long without a wheel event before the fingers are taken to have
/// lifted. A trackpad reports every 8 to 16 ms while they are down.
pub const LIFT: Duration = Duration::from_millis(90);
/// After a swipe has chosen a page, the rest of that gesture (and the glide
/// a trackpad adds after it) is not a second swipe. Each further event
/// within this long of the last renews it.
pub const SPENT: Duration = Duration::from_millis(220);
/// How far past the first or the last page the track gives, in widths.
pub const EDGE_GIVE: f32 = 0.12;

thread_local! {
    /// Per track: which pages are on it, for the caller's next build. Written
    /// by the track's state; removed when the track leaves the tree.
    static TRACKS: RefCell<HashMap<&'static str, OnTrack>> = RefCell::new(HashMap::new());
}

/// The pages a track has on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OnTrack {
    home: usize,
    other: Option<usize>,
}

/// Two fingers on a track: how many pages there are, what to tell the app
/// when a swipe chooses one, and how to have the caller build the neighbour
/// a swipe starts pulling in.
#[derive(Clone)]
pub struct Swipe {
    /// How many pages the track has.
    pub count: usize,
    /// A swipe settled on this page: set the state the track's index comes
    /// from.
    pub on_page: Rc<dyn Fn(usize)>,
    /// Rebuild the widget that calls [`track_swiped`], so it builds the page
    /// the track now needs. In the studio: [`Studio::poke_tracks`].
    ///
    /// [`Studio::poke_tracks`]: crate::Studio::poke_tracks
    pub poke: Rc<dyn Fn()>,
}

impl std::fmt::Debug for Swipe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Swipe")
            .field("count", &self.count)
            .finish_non_exhaustive()
    }
}

/// Whether pages may travel here.
fn travels(ctx: &BuildContext) -> bool {
    vieww_ui_kit::layer::travels(ctx) && !ThemeData::of(ctx).motion.duration_short.is_zero()
}

/// A track of pages showing page `index`, sliding when `index` changes.
///
/// `key` names the track (one per surface, `'static` so it can be a map key
/// for the life of the process). `fade_to` is the pane's background, which a
/// sliding page fades toward. `page` builds page `i`; it is called for the
/// page shown and, while the track moves, for the one page beside it — never
/// for any other.
#[must_use]
pub fn track(
    ctx: &BuildContext,
    key: &'static str,
    index: usize,
    fade_to: Color,
    page: impl FnMut(usize) -> WidgetNode,
) -> WidgetNode {
    build(ctx, key, index, fade_to, None, page)
}

/// [`track`], with two fingers: a sideways swipe over it drags the page and
/// settles on a neighbour. See the module docs.
#[must_use]
pub fn track_swiped(
    ctx: &BuildContext,
    key: &'static str,
    index: usize,
    fade_to: Color,
    swipe: Swipe,
    page: impl FnMut(usize) -> WidgetNode,
) -> WidgetNode {
    build(ctx, key, index, fade_to, Some(swipe), page)
}

fn build(
    ctx: &BuildContext,
    key: &'static str,
    index: usize,
    fade_to: Color,
    swipe: Option<Swipe>,
    mut page: impl FnMut(usize) -> WidgetNode,
) -> WidgetNode {
    let travels = travels(ctx);
    // The page asked for, and whatever the track already has on it: on a
    // change of page that is the one being left (and, mid-flight, the one
    // beside it — the state keeps whichever is more on screen).
    let mut wanted = vec![index];
    if travels {
        if let Some(on) = TRACKS.with(|tracks| tracks.borrow().get(key).copied()) {
            for extra in [Some(on.home), on.other].into_iter().flatten() {
                let known = swipe.as_ref().is_none_or(|swipe| extra < swipe.count);
                if known && !wanted.contains(&extra) {
                    wanted.push(extra);
                }
            }
        }
    }
    let pages = wanted.into_iter().map(|i| (i, page(i))).collect();
    Track {
        key,
        index,
        fade_to,
        swipe,
        travels,
        pages,
    }
    .into()
}

/// The track itself: the pages its caller built, placed by [`TrackState`].
#[derive(Debug, Clone)]
struct Track {
    key: &'static str,
    index: usize,
    fade_to: Color,
    swipe: Option<Swipe>,
    travels: bool,
    pages: Vec<(usize, WidgetNode)>,
}

impl Track {
    fn page(&self, index: usize) -> Option<WidgetNode> {
        self.pages
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, page)| page.clone())
    }
}

impl Widget for Track {
    fn debug_name(&self) -> &'static str {
        "Track"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        let mut state = TrackState::new(self.index);
        state.adopt(self);
        Some(Box::new(state))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let (key, fade_to) = (self.key, self.fade_to);
        let Some((home, other, at, width)) =
            ctx.state(|s: &TrackState| (s.home, s.other, s.shown(), Rc::clone(&s.width)))
        else {
            return self
                .page(self.index)
                .unwrap_or_else(|| SizedBox::shrink().into());
        };
        let Some(home_page) = self.page(home) else {
            // The app has moved on and this build predates the state hearing
            // of it: the page asked for, in place.
            return one(
                key,
                self.index,
                fade_to,
                self.page(self.index)
                    .unwrap_or_else(|| SizedBox::shrink().into()),
            );
        };
        // The page beside home, if the caller has built it (a swipe's
        // neighbour arrives one build after the swipe starts).
        let beside = other.and_then(|(index, side)| Some((index, side, self.page(index)?)));

        // Whole pixels, or every glyph of a moving page is drawn afresh.
        let one_pixel = 1.0
            / ctx
                .inherit_or(vieww_foundation::ViewMetrics::default())
                .device_pixel_ratio
                .max(f32::EPSILON);
        let pages = Clip::rect().child(LayoutBuilder::new(move |constraints: Constraints| {
            let place = |dx: f32| (dx / one_pixel).round() * one_pixel;
            let w = constraints.max_width;
            if w.is_finite() {
                width.set(w);
            }
            let Some((index, side, page)) = beside.clone() else {
                if at.abs() <= f32::EPSILON {
                    return one(key, home, fade_to, home_page.clone());
                }
                // Pulled past the first or last page: nothing beside it.
                return Stack::new()
                    .fit(StackFit::Expand)
                    .children(children![keyed(
                        key,
                        home,
                        place(at * w),
                        w,
                        fade_to,
                        home_page.clone()
                    )])
                    .into();
            };
            // Lower index first, so the two keep their order in the stack
            // (and their elements) whichever of them is home.
            let here = keyed(key, home, place(at * w), w, fade_to, home_page.clone());
            let there = keyed(key, index, place((at + side) * w), w, fade_to, page);
            let (first, second) = if index < home {
                (there, here)
            } else {
                (here, there)
            };
            Stack::new()
                .fit(StackFit::Expand)
                .children(children![first, second])
                .into()
        }));

        let Some(swipe) = self.swipe.clone() else {
            return pages.into();
        };
        let handle = ctx.state_handle();
        GestureDetector::new()
            // Sideways only: a vertical wheel belongs to the list inside the
            // page, and a mostly-vertical one never reaches this.
            .drag_axis(Axis::Horizontal)
            .on_scroll(move |event: ScrollEvent| {
                let Some(handle) = handle.as_ref() else {
                    return;
                };
                // `try_`: an event that arrives while the tree is ticking
                // this state is dropped rather than panicking.
                let told = handle.try_borrow_mut().ok().and_then(|mut state| {
                    state
                        .as_any_mut()
                        .downcast_mut::<TrackState>()
                        .map(|state| state.wheel(event.delta.dx, event.timestamp, swipe.count))
                });
                // Told after the borrow is released: both of these reach
                // back into the tree.
                match told {
                    Some(Told::Chose(page)) => (swipe.on_page)(page),
                    Some(Told::Needs) => (swipe.poke)(),
                    Some(Told::Nothing) | None => {}
                }
            })
            .child(pages)
            .into()
    }
}

widget_node_from!(Track);

/// What a wheel event asks of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Told {
    Nothing,
    /// The track needs a page its caller has not built.
    Needs,
    /// A swipe settled on this page.
    Chose(usize),
}

/// Where a track is.
///
/// `at` is the home page's place, in widths from where it rests: `0` at
/// rest, positive when it is to the right. The page beside it sits one width
/// to its `side` (`-1` left, `+1` right), so the two always meet edge to
/// edge.
pub struct TrackState {
    key: Option<&'static str>,
    home: usize,
    other: Option<(usize, f32)>,
    at: UnitSpring,
    /// The fingers are down: `at` is theirs, not the spring's.
    dragging: bool,
    /// When the last wheel event came, on the frame clock.
    last_wheel: Option<Duration>,
    /// Their speed, in widths a second, smoothed.
    speed: f32,
    /// The rest of a gesture that has already chosen is ignored until here.
    spent_until: Option<Duration>,
    /// The track's width, from its last layout.
    width: Rc<Cell<f32>>,
    travels: bool,
    /// A swipe settled on a page between frames; told on the next poll.
    chose: Option<usize>,
    /// The page the app was on when a swipe chose another, until the app
    /// has been told: a rebuild in between still names the old page, and
    /// that is not the app choosing it.
    awaiting: Option<usize>,
    /// Where pages may not travel, how far a swipe has gone (in widths)
    /// toward choosing a neighbour in one step.
    carried: f32,
    swipe: Option<Swipe>,
    pending: bool,
}

impl std::fmt::Debug for TrackState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrackState")
            .field("home", &self.home)
            .field("other", &self.other)
            .field("at", &self.at.value())
            .field("dragging", &self.dragging)
            .finish_non_exhaustive()
    }
}

/// `-1.0` for a page that sits to the left of `home`, `+1.0` to the right.
#[expect(clippy::cast_precision_loss, reason = "a track has a handful of pages")]
fn side_of(page: usize, home: usize) -> f32 {
    (page as f32 - home as f32).signum()
}

impl TrackState {
    fn new(home: usize) -> Self {
        Self {
            key: None,
            home,
            other: None,
            at: UnitSpring::new(0.0, Feel::Flowy),
            dragging: false,
            last_wheel: None,
            speed: 0.0,
            spent_until: None,
            width: Rc::new(Cell::new(0.0)),
            travels: true,
            chose: None,
            awaiting: None,
            carried: 0.0,
            swipe: None,
            pending: false,
        }
    }

    /// Where home is drawn, in widths. Zero where pages may not travel.
    fn shown(&self) -> f32 {
        if self.travels {
            self.at.value()
        } else {
            0.0
        }
    }

    /// The page at home.
    #[must_use]
    pub const fn home(&self) -> usize {
        self.home
    }

    /// The page beside home while the track moves.
    #[must_use]
    pub fn beside(&self) -> Option<usize> {
        self.other.map(|(index, _)| index)
    }

    fn publish(&self) {
        let Some(key) = self.key else { return };
        let on = OnTrack {
            home: self.home,
            other: self.beside(),
        };
        TRACKS.with(|tracks| {
            tracks.borrow_mut().insert(key, on);
        });
    }

    /// Take the widget's word for what is asked: called on mount and on
    /// every update.
    fn adopt(&mut self, widget: &Track) {
        self.key = Some(widget.key);
        self.travels = widget.travels;
        self.swipe.clone_from(&widget.swipe);
        if widget.index == self.home {
            self.awaiting = None;
        } else if self.awaiting == Some(widget.index) {
            // A swipe has chosen and the app has not heard yet.
        } else if self.travels {
            self.choose(widget.index);
        } else {
            self.settle_on(widget.index);
        }
        if !self.travels && (self.other.is_some() || self.at.value() != 0.0) {
            // Travel was switched off mid-flight: be where it was going.
            self.settle_on(self.home);
        }
        self.publish();
    }

    /// Be on `page`, at rest, with nothing beside it.
    fn settle_on(&mut self, page: usize) {
        self.home = page;
        self.other = None;
        self.dragging = false;
        self.speed = 0.0;
        self.carried = 0.0;
        self.at.jump(0.0);
    }

    /// The app chose `page`: it becomes home and comes in from its side,
    /// beside whichever page is most on screen now, which does not move.
    fn choose(&mut self, page: usize) {
        let at = self.at.value();
        self.dragging = false;
        self.carried = 0.0;
        // The page that stays where it is, and where that is (in widths).
        let (stays, stays_at) = match self.other {
            // Turning to the page beside home, or that page is the one
            // mostly on screen.
            Some((index, side)) if index == page || at.abs() >= 0.5 => (index, at + side),
            _ => (self.home, at),
        };
        if stays == page {
            // The page beside home becomes home, from where it is, and the
            // page that was home is beside it.
            let was = self.home;
            self.home = page;
            self.other = Some((was, side_of(was, page)));
            self.rebase(stays_at);
            return;
        }
        self.home = page;
        let side = side_of(stays, page);
        self.other = Some((stays, side));
        // `stays` is drawn at `at + side`, and must not move.
        self.rebase(stays_at - side);
    }

    /// Move the spring's value to `at` without losing its speed, still
    /// heading home.
    fn rebase(&mut self, at: f32) {
        let speed = self.at.velocity();
        self.at.throw(at, speed, 0.0, Feel::Flowy);
    }

    /// A wheel event: `dx` pixels of finger travel at `now`.
    fn wheel(&mut self, dx: f32, now: Duration, count: usize) -> Told {
        if let Some(until) = self.spent_until {
            if now < until {
                // Still the gesture that already chose (or its glide).
                self.spent_until = Some(now + SPENT);
                return Told::Nothing;
            }
            self.spent_until = None;
        }
        let width = self.width.get();
        if width <= 0.0 || count < 2 {
            return Told::Nothing;
        }
        let step = dx / width;
        if !self.travels {
            // No journey here: the swipe still chooses, in one step, once
            // it has gone far enough. Nothing is drawn on the way.
            if self
                .last_wheel
                .is_some_and(|last| now.saturating_sub(last) >= LIFT)
            {
                self.carried = 0.0;
            }
            self.last_wheel = Some(now);
            self.carried += step;
            if self.carried.abs() <= COMMIT {
                return Told::Nothing;
            }
            let neighbour = if self.carried < 0.0 {
                (self.home + 1 < count).then_some(self.home + 1)
            } else {
                self.home.checked_sub(1)
            };
            self.carried = 0.0;
            self.spent_until = Some(now + SPENT);
            let Some(page) = neighbour else {
                return Told::Nothing;
            };
            self.home = page;
            self.publish();
            return Told::Chose(page);
        }
        if let Some(last) = self.last_wheel.filter(|_| self.dragging) {
            let dt = now.saturating_sub(last).as_secs_f32().max(1.0 / 240.0);
            self.speed = 0.6f32.mul_add(self.speed, 0.4 * (step / dt).clamp(-12.0, 12.0));
        } else {
            self.speed = 0.0;
        }
        self.last_wheel = Some(now);
        if !self.dragging {
            // Taken hold of, wherever it was.
            self.dragging = true;
            let here = self.at.value();
            self.at.jump(here);
        }

        let mut at = self.at.value() + step;
        let mut told = Told::Nothing;
        // Which neighbour the fingers are pulling in: content dragged left
        // (negative) brings in the page on the right.
        let pulling = if at < 0.0 {
            (self.home + 1 < count).then_some((self.home + 1, 1.0))
        } else if at > 0.0 {
            self.home.checked_sub(1).map(|index| (index, -1.0))
        } else {
            self.other
        };
        match pulling {
            Some((index, side)) => {
                if self.other != Some((index, side)) {
                    self.other = Some((index, side));
                    self.publish();
                    told = Told::Needs;
                }
                at = at.clamp(-1.0, 1.0);
            }
            None => {
                // The first or the last page: it gives a little and resists.
                if self.other.take().is_some() {
                    self.publish();
                }
                let before = self.at.value();
                at = (before + step * 0.35).clamp(-EDGE_GIVE, EDGE_GIVE);
            }
        }
        self.at.jump(at);
        self.pending = true;
        told
    }

    /// The fingers lifted: settle on the neighbour or spring back. `Some`
    /// when that chose a page.
    fn let_go(&mut self, now: Duration) -> Option<usize> {
        self.dragging = false;
        let at = self.at.value();
        let flicked = self.speed.abs() > FLICK && self.speed.signum() == at.signum();
        let chosen = match self.other {
            Some((index, side)) if at.abs() > COMMIT || (flicked && at.abs() > 0.02) => {
                Some((index, side))
            }
            _ => None,
        };
        let Some((index, side)) = chosen else {
            // Back where it was, at the speed it was let go with.
            self.at.throw(at, self.speed, 0.0, Feel::Flowy);
            self.speed = 0.0;
            return None;
        };
        // The neighbour is home now, drawn where it already is, and the
        // page that was home is beside it on the other side.
        let was = self.home;
        self.home = index;
        self.other = Some((was, -side));
        self.awaiting = Some(was);
        self.at.throw(at + side, self.speed, 0.0, Feel::Flowy);
        self.speed = 0.0;
        self.spent_until = Some(now + SPENT);
        self.publish();
        Some(index)
    }
}

impl Drop for TrackState {
    fn drop(&mut self) {
        // A track that has left the tree has no pages on it: the next one
        // under this name starts clean.
        if let Some(key) = self.key {
            // `try_with`: a thread tearing down may have dropped the map.
            let _ = TRACKS.try_with(|tracks| {
                if let Ok(mut tracks) = tracks.try_borrow_mut() {
                    tracks.remove(key);
                }
            });
        }
    }
}

impl ElementState for TrackState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn widget_updated(&mut self, widget: &WidgetNode) {
        if let Some(widget) = widget.downcast_ref::<Track>() {
            self.adopt(widget);
        }
    }

    fn tick(&mut self, now: Duration) -> bool {
        if self.dragging {
            let lifted = self
                .last_wheel
                .is_none_or(|last| now.saturating_sub(last) >= LIFT);
            if !lifted {
                return false;
            }
            self.chose = self.let_go(now);
            return true;
        }
        let moved = self.at.step(now, !self.travels);
        if !self.at.is_animating() && self.other.is_some() {
            // Arrived: the page beside it is off the track.
            self.other = None;
            self.at.jump(0.0);
            self.publish();
            return true;
        }
        moved
    }

    fn is_animating(&self) -> bool {
        self.dragging || self.at.is_animating() || self.chose.is_some() || self.other.is_some()
    }

    fn take_pending(&mut self) -> bool {
        // A page chosen by letting go is told here, between frames, where
        // writing the app's state is allowed.
        if let (Some(page), Some(swipe)) = (self.chose.take(), self.swipe.clone()) {
            // From here a different index from the app is the app's word.
            self.awaiting = None;
            (swipe.on_page)(page);
            return true;
        }
        std::mem::take(&mut self.pending)
    }
}

/// How far toward the pane's background a page fades at a full width from
/// home.
///
/// A little, on purpose: the pages soften toward the edge they are leaving
/// by, so the seam between them reads as motion rather than as a hard cut
/// sliding past — but never so far that the page being read goes faint.
const EDGE_FADE: f32 = 0.45;

/// A page on the track at `dx`, keyed by its index so it keeps its element
/// wherever it is in the stack. Away from home it is veiled in `fade_to` —
/// the pane's own background — in proportion to its distance, up to
/// [`EDGE_FADE`] a whole width away.
///
/// # A veil, not an `Opacity`
///
/// The fade is a translucent wash of the background over the page rather
/// than the page drawn translucent. On a pane of one solid colour the two
/// look the same, and the veil has two properties an opacity layer does not:
/// at rest it is not in the tree at all (a `SizedBox` holds its place, so the
/// page beside it is never remounted), and nothing anywhere reads as
/// "dimmed" — the studio uses an opacity on the preview to mean *stale*.
fn keyed(
    key: &str,
    index: usize,
    dx: f32,
    width: f32,
    fade_to: Color,
    page: WidgetNode,
) -> WidgetNode {
    let away = if width > 0.0 {
        (dx.abs() / width).clamp(0.0, 1.0)
    } else {
        0.0
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=255 first"
    )]
    let alpha = (EDGE_FADE * away * 255.0).round().clamp(0.0, 255.0) as u8;
    let veil: WidgetNode = if alpha > 0 {
        Positioned::new()
            .left(0.0)
            .top(0.0)
            .right(0.0)
            .bottom(0.0)
            .child(Container::new().color(fade_to.with_alpha(alpha)))
            .into()
    } else {
        SizedBox::shrink().into()
    };
    Transformed::translate(Offset::new(dx, 0.0))
        .key(format!("{key}-page-{index}"))
        .child(
            Stack::new()
                .fit(StackFit::Expand)
                .children(children![page, veil]),
        )
        .into()
}

/// A settled track: the one page, in the same shape a sliding one has.
fn one(key: &str, index: usize, fade_to: Color, page: WidgetNode) -> WidgetNode {
    Stack::new()
        .fit(StackFit::Expand)
        .children(children![keyed(key, index, 0.0, 0.0, fade_to, page)])
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f32 = 300.0;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn swipe(count: usize) -> (Swipe, Rc<RefCell<Vec<usize>>>) {
        let chosen: Rc<RefCell<Vec<usize>>> = Rc::default();
        let log = Rc::clone(&chosen);
        (
            Swipe {
                count,
                on_page: Rc::new(move |page| log.borrow_mut().push(page)),
                poke: Rc::new(|| {}),
            },
            chosen,
        )
    }

    fn widget(index: usize, swipe: Option<Swipe>, travels: bool) -> Track {
        Track {
            key: "test-track",
            index,
            fade_to: Color::BLACK,
            swipe,
            travels,
            pages: Vec::new(),
        }
    }

    /// A state on `page`, laid out [`WIDTH`] wide.
    fn on(page: usize, swipe: Option<Swipe>) -> TrackState {
        let mut state = TrackState::new(page);
        state.adopt(&widget(page, swipe, true));
        state.width.set(WIDTH);
        state
    }

    /// Tick at 60 Hz from `from` until it rests. Returns the last time.
    fn rest(state: &mut TrackState, from: u64) -> u64 {
        let mut t = from;
        for _ in 0..600 {
            if !state.is_animating() {
                break;
            }
            t += 16;
            state.tick(ms(t));
            state.take_pending();
        }
        t
    }

    /// Where each page on the track is drawn, in widths.
    fn places(state: &TrackState) -> Vec<(usize, f32)> {
        let at = state.at.value();
        let mut places = vec![(state.home, at)];
        if let Some((index, side)) = state.other {
            places.push((index, at + side));
        }
        places.sort_by_key(|(index, _)| *index);
        places
    }

    fn place_of(state: &TrackState, page: usize) -> f32 {
        places(state)
            .into_iter()
            .find(|(index, _)| *index == page)
            .map_or(f32::NAN, |(_, at)| at)
    }

    #[test]
    fn choosing_a_page_brings_it_in_from_its_side_and_then_rests() {
        let mut state = on(0, None);
        assert!(!state.is_animating(), "a settled track costs no frames");

        state.adopt(&widget(2, None, true));
        assert_eq!(state.home(), 2);
        assert_eq!(state.beside(), Some(0));
        assert!(
            (place_of(&state, 0)).abs() < 1e-5,
            "the page left has not moved"
        );
        assert!(
            (place_of(&state, 2) - 1.0).abs() < 1e-5,
            "a later page comes from the right"
        );
        state.tick(ms(0));
        let mut last = place_of(&state, 2);
        let mut t = 0;
        for _ in 0..12 {
            t += 16;
            state.tick(ms(t));
            let here = place_of(&state, 2);
            assert!(here <= last + 1e-4, "it only comes closer at first");
            assert!(
                (place_of(&state, 0) - (here - 1.0)).abs() < 1e-5,
                "edge to edge"
            );
            last = here;
        }
        rest(&mut state, t);
        assert_eq!(places(&state), vec![(2, 0.0)], "home, alone, at rest");
        assert!(!state.is_animating());

        // Back the other way comes from the left.
        state.adopt(&widget(1, None, true));
        assert!((place_of(&state, 1) + 1.0).abs() < 1e-5);
    }

    #[test]
    fn turning_back_mid_flight_moves_nothing_and_keeps_the_speed() {
        let mut state = on(0, None);
        state.adopt(&widget(2, None, true));
        state.tick(ms(0));
        let mut t = 0;
        while place_of(&state, 2) > 0.6 {
            t += 16;
            state.tick(ms(t));
        }
        let before = places(&state);
        let speed = state.at.velocity();
        assert!(speed < -0.5, "moving left: {speed}");

        state.adopt(&widget(0, None, true));
        assert_eq!(state.home(), 0);
        assert_eq!(state.beside(), Some(2));
        let after = places(&state);
        for ((a, at_a), (b, at_b)) in before.iter().zip(&after) {
            assert_eq!(a, b);
            assert!((at_a - at_b).abs() < 1e-4, "{before:?} became {after:?}");
        }
        assert!(
            (state.at.velocity() - speed).abs() < 1e-3,
            "it bends; it does not stop and start"
        );
        rest(&mut state, t);
        assert_eq!(places(&state), vec![(0, 0.0)]);
    }

    #[test]
    fn a_third_page_mid_flight_joins_whichever_page_is_most_on_screen() {
        // Barely started: the page being left is the one on screen.
        let mut state = on(0, None);
        state.adopt(&widget(2, None, true));
        state.tick(ms(0));
        state.tick(ms(16));
        state.tick(ms(32));
        let zero_at = place_of(&state, 0);
        assert!(zero_at > -0.5, "page 0 still mostly showing: {zero_at}");
        state.adopt(&widget(5, None, true));
        assert_eq!((state.home(), state.beside()), (5, Some(0)));
        assert!(
            (place_of(&state, 0) - zero_at).abs() < 1e-4,
            "page 0 stays put"
        );
        assert!((place_of(&state, 5) - (zero_at + 1.0)).abs() < 1e-4);

        // Nearly there: the page arriving is the one on screen.
        let mut state = on(0, None);
        state.adopt(&widget(2, None, true));
        state.tick(ms(0));
        let mut t = 0;
        while place_of(&state, 2) > 0.3 {
            t += 16;
            state.tick(ms(t));
        }
        let two_at = place_of(&state, 2);
        state.adopt(&widget(1, None, true));
        assert_eq!((state.home(), state.beside()), (1, Some(2)));
        assert!(
            (place_of(&state, 2) - two_at).abs() < 1e-4,
            "page 2 stays put"
        );
        assert!(
            (place_of(&state, 1) - (two_at - 1.0)).abs() < 1e-4,
            "and page 1 comes in on its left"
        );
    }

    #[test]
    fn two_fingers_drag_the_page_and_letting_go_past_a_third_takes_the_neighbour() {
        let (swipe, chosen) = swipe(4);
        let mut state = on(1, Some(swipe));

        // Content dragged left: the page on the right comes in beside it.
        assert_eq!(state.wheel(-30.0, ms(1000), 4), Told::Needs);
        assert_eq!(state.beside(), Some(2));
        assert!(
            (place_of(&state, 1) + 0.1).abs() < 1e-5,
            "under the fingers"
        );
        assert!((place_of(&state, 2) - 0.9).abs() < 1e-5, "edge to edge");
        assert!(state.take_pending(), "and drawn on the next frame");
        for i in 1..=9_u64 {
            assert_eq!(state.wheel(-10.0, ms(1000 + i * 12), 4), Told::Nothing);
        }
        assert!((place_of(&state, 1) + 0.4).abs() < 1e-4);
        assert!(
            state.is_animating(),
            "frames are owed while fingers are down"
        );

        // Not lifted yet: nothing is decided.
        state.tick(ms(1000 + 9 * 12 + 30));
        assert_eq!(state.home(), 1);
        // No event for long enough: lifted, past a third of the way.
        state.tick(ms(1000 + 9 * 12 + 100));
        assert_eq!((state.home(), state.beside()), (2, Some(1)));
        assert!(
            (place_of(&state, 2) - 0.6).abs() < 1e-4,
            "the neighbour is home from where it was"
        );
        assert!(
            chosen.borrow().is_empty(),
            "told between frames, not in one"
        );
        assert!(state.take_pending());
        assert_eq!(*chosen.borrow(), vec![2]);

        let t = rest(&mut state, 1300);
        assert_eq!(places(&state), vec![(2, 0.0)]);
        assert_eq!(*chosen.borrow(), vec![2], "told once");
        let _ = t;
    }

    #[test]
    fn a_short_swipe_springs_back_and_a_flick_does_not_need_the_distance() {
        let (swipe, chosen) = swipe(4);
        let mut state = on(1, Some(swipe.clone()));
        for i in 0..6_u64 {
            state.wheel(-5.0, ms(1000 + i * 16), 4);
        }
        assert!((place_of(&state, 1) + 0.1).abs() < 1e-4);
        state.tick(ms(1000 + 5 * 16 + 100));
        assert_eq!(state.home(), 1, "a tenth of the way, slowly: not chosen");
        rest(&mut state, 1200);
        assert_eq!(places(&state), vec![(1, 0.0)]);
        assert!(chosen.borrow().is_empty());

        // The same distance in a twentieth of a second is a flick.
        let mut state = on(1, Some(swipe));
        for i in 0..5_u64 {
            state.wheel(-9.0, ms(1000 + i * 8), 4);
        }
        assert!(place_of(&state, 1) > -COMMIT, "short of the distance");
        state.tick(ms(1000 + 4 * 8 + 100));
        assert_eq!(state.home(), 2);
    }

    #[test]
    fn the_first_and_last_page_give_a_little_and_come_back() {
        let (swipe, chosen) = swipe(3);
        let mut state = on(0, Some(swipe));
        for i in 0..40_u64 {
            // Content dragged right on the first page: nothing is there.
            assert_eq!(state.wheel(20.0, ms(1000 + i * 12), 3), Told::Nothing);
        }
        assert_eq!(state.beside(), None);
        let at = place_of(&state, 0);
        assert!(
            at > 0.0 && at <= EDGE_GIVE + 1e-5,
            "it gives, a little: {at}"
        );
        state.tick(ms(1000 + 39 * 12 + 100));
        rest(&mut state, 1600);
        assert_eq!(places(&state), vec![(0, 0.0)]);
        assert!(chosen.borrow().is_empty());
    }

    #[test]
    fn the_rest_of_a_gesture_that_has_chosen_is_not_a_second_swipe() {
        let (swipe, chosen) = swipe(5);
        let mut state = on(1, Some(swipe));
        for i in 0..12_u64 {
            state.wheel(-12.0, ms(1000 + i * 10), 5);
        }
        state.tick(ms(1000 + 11 * 10 + 100));
        state.take_pending();
        assert_eq!(*chosen.borrow(), vec![2]);

        // The trackpad's glide keeps arriving: each event renews the pause.
        let mut t = 1000 + 11 * 10 + 110;
        for _ in 0..60 {
            assert_eq!(state.wheel(-12.0, ms(t), 5), Told::Nothing);
            t += 10;
        }
        rest(&mut state, t);
        assert_eq!(state.home(), 2, "one swipe, one page");

        // After a pause it is a new gesture.
        t += 400;
        assert_eq!(state.wheel(-30.0, ms(t), 5), Told::Needs);
        assert_eq!(state.beside(), Some(3));
    }

    #[test]
    fn a_rebuild_before_the_app_has_heard_does_not_turn_the_track_back() {
        let (swipe, chosen) = swipe(4);
        let mut state = on(1, Some(swipe.clone()));
        for i in 0..12_u64 {
            state.wheel(-12.0, ms(1000 + i * 10), 4);
        }
        state.tick(ms(1000 + 11 * 10 + 100));
        assert_eq!(state.home(), 2);
        // The caller rebuilds, still naming the old page.
        state.adopt(&widget(1, Some(swipe.clone()), true));
        assert_eq!(state.home(), 2, "that is not the app choosing page 1");
        state.take_pending();
        assert_eq!(*chosen.borrow(), vec![2]);
        // The app agrees.
        state.adopt(&widget(2, Some(swipe.clone()), true));
        assert_eq!(state.home(), 2);
        // Told, and still naming another page: now it is the app's word.
        state.adopt(&widget(0, Some(swipe), true));
        assert_eq!(state.home(), 0);
    }

    #[test]
    fn where_pages_may_not_travel_a_swipe_still_chooses_in_one_step() {
        let (swipe, _chosen) = swipe(3);
        let mut state = TrackState::new(0);
        state.adopt(&widget(0, Some(swipe.clone()), false));
        state.width.set(WIDTH);
        let mut told = Vec::new();
        for i in 0..12_u64 {
            told.push(state.wheel(-12.0, ms(1000 + i * 10), 3));
        }
        let chose: Vec<&Told> = told.iter().filter(|t| **t != Told::Nothing).collect();
        assert_eq!(
            chose,
            vec![&Told::Chose(1)],
            "once, and nothing drawn between"
        );
        assert_eq!(state.home(), 1);
        assert_eq!(state.shown(), 0.0);
        assert_eq!(state.beside(), None);

        // And a change of page is in place at once.
        state.adopt(&widget(2, Some(swipe), false));
        assert_eq!(places(&state), vec![(2, 0.0)]);
        assert!(!state.is_animating());
    }

    #[test]
    fn a_track_that_leaves_the_tree_leaves_no_pages_behind() {
        {
            let mut state = on(0, None);
            state.adopt(&widget(3, None, true));
            let on = TRACKS.with(|tracks| tracks.borrow().get("test-track").copied());
            assert_eq!(
                on,
                Some(OnTrack {
                    home: 3,
                    other: Some(0)
                })
            );
        }
        assert!(TRACKS.with(|tracks| !tracks.borrow().contains_key("test-track")));
    }
}
