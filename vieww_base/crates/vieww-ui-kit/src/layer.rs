//! Panes, sheets and pop-ups that arrive and leave instead of cutting (UX-04).
//!
//! [`flow`](crate::flow) is how a *screen* moves on a phone. A desktop app is
//! made of other things: a sidebar that opens beside an editor, a settings
//! sheet over a window, a palette that drops from a title bar. Each of those
//! used to be `if open { pane }` — present in one frame, absent in the next.
//! These are the three shapes that replace that `if`:
//!
//! | piece | for | what it does |
//! |---|---|---|
//! | [`Reveal`] | a pane beside other panes | opens and closes along one axis, pushing its neighbours |
//! | [`Sheet`] | a modal over the window | slides in over a dimming scrim, follows a drag, is thrown away |
//! | [`Pop`] | a menu, palette, tooltip, toast, dialog | eases a few pixels into place and out again |
//!
//! # They own the leaving
//!
//! The reason an app writes `if open { pane }` is that it has nowhere to keep
//! a pane that is closed but still on its way out. Each piece here takes
//! `open` and keeps the child mounted until it has left, so the app's state
//! stays the one boolean it already had.
//!
//! # The rules they keep
//!
//! The three of [`flow`](crate::flow) — the hand is never behind a spring,
//! reduced motion is honoured here, a piece at rest costs no frames — and one
//! more:
//!
//! * **Travel is the device's to refuse.** A pane that slides redraws most of
//!   what it passes over, every frame. Where the device's
//!   [`QualityProfile`] says no ([`layer_motion`](QualityProfile::layer_motion),
//!   turned off only on measured evidence), each piece arrives in place.
//!   [`travels`] is that question, for an app's own motion to ask too.

use std::any::Any;
use std::cell::Cell;
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use vieww_foundation::{Alignment, Axis, Color, Key, Offset, QualityProfile, ViewMetrics};
use vieww_widget::prelude::*;
use vieww_widget::{
    widget_node_from, AccessibilityOf, Align, Clip, ElementState, IgnorePointer, Inherited,
    Opacity, Positioned, Stack, StackFit, Transformed,
};

use crate::flow::{Feel, Sprung, Swipe, Toward, UnitSpring};

/// Whether a pane, sheet or page may travel to its place here: the person
/// has not asked for reduced motion, and the device has not been measured
/// dropping frames through it.
#[must_use]
pub fn travels(ctx: &BuildContext) -> bool {
    ctx.inherit_or(QualityProfile::HIGH)
        .allows_layer_motion(AccessibilityOf::of(ctx).reduce_motion)
}

/// `length` to the nearest whole pixel of this screen.
///
/// What a pane, sheet or page in flight is placed by. A spring's value is any
/// fraction, and at a fraction of a pixel nothing on the pane is where it was
/// last frame: every glyph, icon and rounded corner is drawn afresh, on the
/// processor and for the GPU alike, and text shimmers as it moves. On whole
/// pixels a frame of a slide is last frame's picture somewhere else, and the
/// step is one no eye can see.
#[must_use]
pub fn on_pixel(ctx: &BuildContext, length: f32) -> f32 {
    to_pixel(
        ctx.inherit_or(ViewMetrics::default()).device_pixel_ratio,
        length,
    )
}

/// [`on_pixel`] where the context is out of reach: `ratio` device pixels a
/// logical one.
pub(crate) fn to_pixel(ratio: f32, length: f32) -> f32 {
    if ratio > 0.0 && ratio.is_finite() {
        (length * ratio).round() / ratio
    } else {
        length
    }
}

/// Whether a fade is worth its offscreen layer here. The gate
/// [`Enter`](crate::flow::Enter) uses, named so an app's own fades can ask.
#[must_use]
pub fn fades(ctx: &BuildContext) -> bool {
    ctx.inherit_or(QualityProfile::HIGH).shadow_blur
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

// ─── Reveal ──────────────────────────────────────────────────────────────

/// Which side of a [`Reveal`] the pane comes out of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Edge {
    /// The left (or top) wall: a sidebar on the left, a toolbar at the top.
    #[default]
    Start,
    /// The right (or bottom) wall: an inspector on the right, a panel at the
    /// bottom.
    End,
}

/// A pane that opens and closes along one axis, pushing what is beside it.
///
/// Give it the pane at its open size. While it moves, the pane stays laid out
/// at that size and is uncovered from the wall it belongs to, so its own
/// content is laid out once and only the neighbours reflow. Closed, the child
/// is out of the tree and the reveal takes no room.
///
/// ```ignore
/// Reveal::new(sidebar_open, sidebar_width, sidebar)   // from the left wall
/// Reveal::new(panel_open, panel_height, panel).axis(Axis::Vertical).from(Edge::End)
/// ```
///
/// `extent` may change while it is open (a divider being dragged): the pane
/// follows at once, with no spring between the hand and the edge. It may
/// also change while the pane is shutting — a pane dragged small and then
/// put away is restored to its old size so that opening it is not a second
/// job — and then the edge stays where it is and goes on shutting from
/// there, rather than jumping out to the new size first.
#[derive(Clone)]
pub struct Reveal {
    open: bool,
    extent: f32,
    axis: Axis,
    from: Edge,
    child: WidgetNode,
    key: Option<Key>,
}

impl Reveal {
    #[must_use]
    pub fn new(open: bool, extent: f32, child: impl Into<WidgetNode>) -> Self {
        Self {
            open,
            extent: extent.max(0.0),
            axis: Axis::Horizontal,
            from: Edge::Start,
            child: child.into(),
            key: None,
        }
    }

    /// The axis it opens along. Horizontal unless said.
    #[must_use]
    pub const fn axis(mut self, axis: Axis) -> Self {
        self.axis = axis;
        self
    }

    /// The wall the pane comes out of.
    #[must_use]
    pub const fn from(mut self, edge: Edge) -> Self {
        self.from = edge;
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl fmt::Debug for Reveal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reveal")
            .field("open", &self.open)
            .field("extent", &self.extent)
            .field("axis", &self.axis)
            .finish_non_exhaustive()
    }
}

impl Widget for Reveal {
    fn debug_name(&self) -> &'static str {
        "Reveal"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        let mut state = RevealState::new(self.open);
        state.extent = self.extent;
        Some(Box::new(state))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let journey = travels(ctx);
        let target = if self.open { 1.0 } else { 0.0 };
        with_state(ctx.state_handle().as_ref(), |s: &mut RevealState| {
            s.jump = !journey;
            if !journey {
                // Where it is going, now: nothing is left owing a frame.
                s.at.jump(target);
            }
        });
        let shown = if journey {
            ctx.state(|s: &RevealState| s.at.value()).unwrap_or(target)
        } else {
            target
        };
        if !self.open && shown <= 0.001 {
            return SizedBox::shrink().into();
        }
        let size = on_pixel(ctx, shown * self.extent).max(0.0);
        // The pane at its open size, held against the wall *opposite* the
        // one it comes out of: a sidebar from the left wall keeps its right
        // edge on the moving edge, so it is uncovered rather than squeezed.
        let pane = match (self.axis, self.from) {
            (Axis::Horizontal, Edge::Start) => Positioned::new()
                .top(0.0)
                .bottom(0.0)
                .right(0.0)
                .width(self.extent),
            (Axis::Horizontal, Edge::End) => Positioned::new()
                .top(0.0)
                .bottom(0.0)
                .left(0.0)
                .width(self.extent),
            (Axis::Vertical, Edge::Start) => Positioned::new()
                .left(0.0)
                .right(0.0)
                .bottom(0.0)
                .height(self.extent),
            (Axis::Vertical, Edge::End) => Positioned::new()
                .left(0.0)
                .right(0.0)
                .top(0.0)
                .height(self.extent),
        }
        .child(self.child.clone());
        let uncovered = Clip::rect().child(
            Stack::new()
                .fit(StackFit::Expand)
                .children([WidgetNode::from(pane)]),
        );
        match self.axis {
            Axis::Horizontal => SizedBox::width(size).child(uncovered).into(),
            Axis::Vertical => SizedBox::height(size).child(uncovered).into(),
        }
    }
}

widget_node_from!(Reveal);

/// How open a [`Reveal`] is: `0` shut, `1` open.
#[derive(Debug)]
pub struct RevealState {
    at: UnitSpring,
    jump: bool,
    /// The open size last given, to keep the edge still when it changes
    /// while the pane is shutting.
    extent: f32,
}

impl RevealState {
    fn new(open: bool) -> Self {
        Self {
            at: UnitSpring::new(if open { 1.0 } else { 0.0 }, Feel::Flowy),
            jump: false,
            extent: 0.0,
        }
    }

    /// How open it is.
    #[must_use]
    pub fn value(&self) -> f32 {
        self.at.value()
    }
}

impl ElementState for RevealState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn widget_updated(&mut self, widget: &WidgetNode) {
        let Some(widget) = widget.downcast_ref::<Reveal>() else {
            return;
        };
        let target = if widget.open { 1.0 } else { 0.0 };
        let before = self.extent;
        self.extent = widget.extent;
        if (target - self.at.target()).abs() > f32::EPSILON {
            // Opening overshoots a little and settles; closing has nothing
            // to settle against, so it does not.
            self.at.retune(if widget.open {
                Feel::Flowy
            } else {
                Feel::Snappy
            });
            self.at.retarget(target);
        }
        if !widget.open && before > 0.0 && widget.extent > 0.0 {
            let scale = before / widget.extent;
            if (scale - 1.0).abs() > 1e-4 {
                // Shutting, and the open size changed under it: the edge is
                // `at * extent` from the wall, and stays there.
                let (at, speed) = (self.at.value(), self.at.velocity());
                self.at.throw(at * scale, speed * scale, 0.0, Feel::Snappy);
            }
        }
    }

    fn tick(&mut self, now: Duration) -> bool {
        self.at.step(now, self.jump)
    }

    fn is_animating(&self) -> bool {
        self.at.is_animating()
    }
}

// ─── Pop ─────────────────────────────────────────────────────────────────

/// Builds a [`Pop`]'s or a [`Sheet`]'s content. Called only while it shows.
pub type LayerBuilder = Rc<dyn Fn() -> WidgetNode>;

/// How far a layer has arrived, for content that wants to move its own
/// parts: published by a [`Pop`] built [`plain`](Pop::plain).
///
/// A dialog is a scrim and a card. Moved as one, the scrim slides with the
/// card and uncovers a strip of the window; faded as one, the whole window
/// goes through an offscreen layer. So a plain pop moves nothing itself and
/// says how far along it is, and the dialog dims its scrim with
/// [`tint`](Self::tint) and brings its card in with
/// [`arrive`](Self::arrive).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Present {
    /// `0.0` away, `1.0` in place.
    pub t: f32,
    /// On its way out: closed, and still on screen.
    pub leaving: bool,
}

impl Present {
    /// In place: what content built outside any pop reads.
    pub const HERE: Self = Self {
        t: 1.0,
        leaving: false,
    };

    /// How far the nearest plain [`Pop`] above has arrived; [`HERE`](Self::HERE)
    /// when there is none.
    #[must_use]
    pub fn of(ctx: &BuildContext) -> Self {
        ctx.inherit::<Self>().map_or(Self::HERE, |present| *present)
    }

    /// `color` with its alpha scaled by how far this has arrived. A scrim
    /// dimmed this way costs no layer.
    #[must_use]
    pub fn tint(self, color: Color) -> Color {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a fraction of a u8 is a u8"
        )]
        let a = (f32::from(color.a) * self.t.clamp(0.0, 1.0)).round() as u8;
        color.with_alpha(a)
    }

    /// `child` brought in from `from` (relative to its place) and faded by
    /// how far this has arrived: what a [`Pop`] does to its whole content,
    /// for one part of it. The fade is dropped where the device has no fade
    /// layers ([`fades`]), and the tree keeps one shape either way.
    #[must_use]
    pub fn arrive(
        self,
        ctx: &BuildContext,
        from: Offset,
        child: impl Into<WidgetNode>,
    ) -> WidgetNode {
        let at = self.t.clamp(0.0, 1.0);
        let away = 1.0 - at;
        let moved = Transformed::translate(Offset::new(
            on_pixel(ctx, from.dx * away),
            on_pixel(ctx, from.dy * away),
        ))
        .child(child);
        // Always an `Opacity`, at 1.0 when there is nothing to fade: the tree
        // keeps one shape, so the content keeps its element (and a palette
        // its typed text) from the first frame to the last. A layer at 1.0
        // composites nothing.
        let alpha = if fades(ctx) { at } else { 1.0 };
        Opacity::new(alpha).child(moved).into()
    }
}

/// Where a [`Pop`]'s content comes from.
#[derive(Clone)]
enum PopSource {
    /// Built on demand, while it shows.
    Builder(LayerBuilder),
    /// Given while it should show. The last one given is kept while it
    /// leaves.
    Content(Option<WidgetNode>),
}

/// A small layer that eases into place and out again: a menu, a palette, a
/// tooltip, a toast, a dialog.
///
/// It arrives from [`from`](Self::from) (a few pixels above, by default) while
/// fading in, and leaves the way it came. While it is leaving it takes no
/// input, and once it has left its content is out of the tree.
///
/// On a device whose quality profile has no fade layers the fade is dropped
/// and only the movement is kept, as [`Enter`](crate::flow::Enter) does.
///
/// ```ignore
/// Pop::new(menu_open, move || menu(&items)).from(Offset::new(0.0, -8.0))
/// ```
///
/// # Content that is gone the moment it closes
///
/// A context menu is built from "which file was clicked", and a dialog from
/// the question being asked. Closing either clears that, so there is nothing
/// left to build the leaving frames from — which is why such overlays cut.
/// [`showing`](Self::showing) takes the content itself, `Some` while it should
/// show, and keeps the last one on screen while it leaves:
///
/// ```ignore
/// Pop::showing(studio.context_menu.get().map(|menu| menu_panel(&menu)))
/// ```
#[derive(Clone)]
pub struct Pop {
    open: bool,
    source: PopSource,
    from: Offset,
    plain: bool,
    key: Option<Key>,
}

impl Pop {
    #[must_use]
    pub fn new(open: bool, builder: impl Fn() -> WidgetNode + 'static) -> Self {
        Self {
            open,
            source: PopSource::Builder(Rc::new(builder)),
            from: Offset::new(0.0, -10.0),
            plain: false,
            key: None,
        }
    }

    /// A pop that shows `content` while there is some, and keeps the last
    /// one on screen while it leaves.
    #[must_use]
    pub fn showing(content: Option<WidgetNode>) -> Self {
        Self {
            open: content.is_some(),
            source: PopSource::Content(content),
            from: Offset::new(0.0, -10.0),
            plain: false,
            key: None,
        }
    }

    /// Move and fade nothing here: publish [`Present`] and let the content
    /// place its own parts (a scrim that only dims, a card that rises).
    #[must_use]
    pub const fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// Where it starts, relative to its place. Small: this is an entrance,
    /// not a journey.
    #[must_use]
    pub const fn from(mut self, from: Offset) -> Self {
        self.from = from;
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl fmt::Debug for Pop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pop")
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl Widget for Pop {
    fn debug_name(&self) -> &'static str {
        "Pop"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        let mut state = PopState::new(self.open);
        if let PopSource::Content(Some(content)) = &self.source {
            state.kept = Some(content.clone());
        }
        Some(Box::new(state))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let reduce = AccessibilityOf::of(ctx).reduce_motion;
        let (open, target) = (self.open, if self.open { 1.0 } else { 0.0 });
        with_state(ctx.state_handle().as_ref(), |s: &mut PopState| {
            s.reduce = reduce;
            if reduce {
                // There or not, now: nothing is left owing a frame.
                s.at.jump(target);
                s.shown = open;
                if !open {
                    s.kept = None;
                }
            }
        });
        let (shown, at) = ctx
            .state(|s: &PopState| (s.shown, s.at.value()))
            .unwrap_or((self.open, target));
        let at = if reduce { target } else { at.clamp(0.0, 1.0) };
        if !shown || (reduce && !self.open) {
            return SizedBox::shrink().into();
        }
        let content = match &self.source {
            PopSource::Builder(builder) => builder(),
            PopSource::Content(Some(content)) => content.clone(),
            // Leaving: what it last showed.
            PopSource::Content(None) => match ctx.state(|s: &PopState| s.kept.clone()).flatten() {
                Some(kept) => kept,
                None => return SizedBox::shrink().into(),
            },
        };
        let present = Present {
            t: at,
            leaving: !self.open,
        };
        let placed = if self.plain {
            Inherited::new(present, content).into()
        } else {
            present.arrive(ctx, self.from, content)
        };
        IgnorePointer::new()
            .ignoring(!self.open)
            .child(placed)
            .into()
    }
}

widget_node_from!(Pop);

/// A [`Pop`]'s place: `0` away, `1` in place.
#[derive(Debug)]
pub struct PopState {
    at: UnitSpring,
    /// The content is in the tree: open, or still leaving.
    shown: bool,
    reduce: bool,
    /// The last content a [`Pop::showing`] was given, for the frames in
    /// which it leaves.
    kept: Option<WidgetNode>,
}

impl PopState {
    fn new(open: bool) -> Self {
        let mut at = UnitSpring::new(0.0, Feel::Snappy);
        at.retarget(if open { 1.0 } else { 0.0 });
        Self {
            at,
            shown: open,
            reduce: false,
            kept: None,
        }
    }

    /// Whether the content is in the tree.
    #[must_use]
    pub const fn shown(&self) -> bool {
        self.shown
    }

    /// Where it is: `0` away, `1` in place.
    #[must_use]
    pub fn value(&self) -> f32 {
        self.at.value()
    }
}

impl ElementState for PopState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn widget_updated(&mut self, widget: &WidgetNode) {
        let Some(widget) = widget.downcast_ref::<Pop>() else {
            return;
        };
        let target = if widget.open { 1.0 } else { 0.0 };
        if widget.open {
            self.shown = true;
        }
        if let PopSource::Content(Some(content)) = &widget.source {
            self.kept = Some(content.clone());
        }
        if (target - self.at.target()).abs() > f32::EPSILON {
            self.at.retarget(target);
        }
    }

    fn tick(&mut self, now: Duration) -> bool {
        let changed = self.at.step(now, self.reduce);
        if self.shown
            && self.at.target() <= 0.0
            && (self.at.value() <= 0.01 || !self.at.is_animating())
        {
            // Gone: take the content out of the tree, and let go of it.
            self.shown = false;
            self.kept = None;
            self.at.jump(0.0);
            return true;
        }
        changed
    }

    fn is_animating(&self) -> bool {
        self.at.is_animating() || (self.shown && self.at.target() <= 0.0)
    }
}

// ─── Sheet ───────────────────────────────────────────────────────────────

/// A modal over the window: settings, a help page, a dialog.
///
/// Open, it slides in from its edge over a scrim that dims what is behind.
/// It follows a drag toward that edge and, let go past a third of the way or
/// flicked, leaves; a tap on the scrim closes it too. Both call
/// [`on_close`](Self::on_close), where the app clears its `open`. Setting
/// `open` to `false` from anywhere (a close button, Escape) plays the same
/// exit.
///
/// The content is built only while the sheet shows, sits where
/// [`alignment`](Self::alignment) puts it, and keeps its own size: wrap it in
/// a `SizedBox` to give it one.
///
/// It fills its parent, which must give it a bounded size (a `Stack` over the
/// window does).
#[derive(Clone)]
pub struct Sheet {
    open: bool,
    builder: LayerBuilder,
    toward: Toward,
    scrim: Color,
    alignment: Alignment,
    draggable: bool,
    on_close: Rc<dyn Fn()>,
    key: Option<Key>,
}

impl Sheet {
    #[must_use]
    pub fn new(open: bool, builder: impl Fn() -> WidgetNode + 'static) -> Self {
        Self {
            open,
            builder: Rc::new(builder),
            toward: Toward::Down,
            scrim: Color::rgba(0, 0, 0, 110),
            alignment: Alignment::CENTER,
            draggable: true,
            on_close: Rc::new(|| {}),
            key: None,
        }
    }

    /// Called when the person closes it by hand: a tap on the scrim, or the
    /// sheet thrown away. Clear the app's `open` here.
    #[must_use]
    pub fn on_close(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_close = Rc::new(handler);
        self
    }

    /// The edge it arrives from and leaves by. Down unless said.
    #[must_use]
    pub const fn toward(mut self, toward: Toward) -> Self {
        self.toward = toward;
        self
    }

    /// The colour behind it, at full strength when the sheet is in place.
    #[must_use]
    pub const fn scrim(mut self, scrim: Color) -> Self {
        self.scrim = scrim;
        self
    }

    /// Where the content sits in the window.
    #[must_use]
    pub const fn alignment(mut self, alignment: Alignment) -> Self {
        self.alignment = alignment;
        self
    }

    /// `false` keeps the slide but ignores drags on the sheet.
    #[must_use]
    pub const fn draggable(mut self, draggable: bool) -> Self {
        self.draggable = draggable;
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl fmt::Debug for Sheet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sheet")
            .field("open", &self.open)
            .field("toward", &self.toward)
            .finish_non_exhaustive()
    }
}

impl Widget for Sheet {
    fn debug_name(&self) -> &'static str {
        "Sheet"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn create_state(&self) -> Option<Box<dyn ElementState>> {
        Some(Box::new(SheetState {
            shown: self.open,
            leaving: false,
            generation: 0,
            pending: false,
        }))
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let journey = travels(ctx);
        let handle = ctx.state_handle();
        if !journey {
            // No journey out: a sheet told to close is gone.
            with_state(handle.as_ref(), |s: &mut SheetState| {
                if s.leaving {
                    s.shown = false;
                    s.leaving = false;
                }
            });
        }
        let (shown, leaving, generation) = ctx
            .state(|s: &SheetState| (s.shown, s.leaving, s.generation))
            .unwrap_or((self.open, false, 0));
        if !shown {
            return SizedBox::shrink().into();
        }

        let (gone, close) = (handle, Rc::clone(&self.on_close));
        let layer = Swipe::new(self.toward, (self.builder)())
            .enter(journey)
            .draggable(self.draggable && !leaving)
            .closing(leaving)
            // A sheet reopened while it was leaving is a new sheet: the one
            // on its way out cannot turn round.
            .key(format!("sheet-{generation}"))
            .on_dismiss(move || {
                let by_hand = Cell::new(false);
                with_state(gone.as_ref(), |s: &mut SheetState| {
                    if s.generation != generation || !s.shown {
                        return;
                    }
                    // Thrown away while the app still thinks it is open: the
                    // app has to be told. Told to close: it already knows.
                    by_hand.set(!s.leaving);
                    s.shown = false;
                    s.leaving = false;
                    s.pending = true;
                });
                if by_hand.get() {
                    close();
                }
            });

        let (scrim, tap) = (self.scrim, Rc::clone(&self.on_close));
        let dim = Sprung::new(if leaving { 0.0 } else { 1.0 })
            .from(0.0)
            .feel(Feel::Snappy)
            .build(move |t| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let alpha = (f32::from(scrim.a) * t.clamp(0.0, 1.0)) as u8;
                let tap = Rc::clone(&tap);
                GestureDetector::new()
                    .on_tap(move |_| tap())
                    .child(Container::new().color(scrim.with_alpha(alpha)))
                    .into()
            });

        Stack::new()
            .fit(StackFit::Expand)
            .children([
                // A scrim that is fading out is no longer a button.
                IgnorePointer::new().ignoring(leaving).child(dim).into(),
                WidgetNode::from(Align::new(self.alignment).child(layer)),
            ])
            .into()
    }
}

widget_node_from!(Sheet);

/// Whether a [`Sheet`] is in the tree, and whether it is on its way out.
#[derive(Debug)]
pub struct SheetState {
    shown: bool,
    leaving: bool,
    /// Counts reopenings, so a dismissal from a sheet that was replaced is
    /// ignored.
    generation: u32,
    pending: bool,
}

impl SheetState {
    /// Whether the sheet is in the tree: open, or still leaving.
    #[must_use]
    pub const fn shown(&self) -> bool {
        self.shown
    }

    /// Whether it has been told to close and is on its way out.
    #[must_use]
    pub const fn leaving(&self) -> bool {
        self.leaving
    }
}

impl ElementState for SheetState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn widget_updated(&mut self, widget: &WidgetNode) {
        let Some(widget) = widget.downcast_ref::<Sheet>() else {
            return;
        };
        if widget.open {
            if self.leaving || !self.shown {
                self.generation = self.generation.wrapping_add(1);
            }
            self.leaving = false;
            self.shown = true;
        } else if self.shown {
            self.leaving = true;
        }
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

    fn pane() -> WidgetNode {
        SizedBox::shrink().into()
    }

    #[test]
    fn a_reveal_at_rest_does_not_move_and_opening_travels_there() {
        let mut state = RevealState::new(false);
        assert!(!state.is_animating(), "a shut pane costs no frames");

        state.widget_updated(&WidgetNode::from(Reveal::new(true, 240.0, pane())));
        assert!(state.is_animating());
        state.tick(ms(0));
        state.tick(ms(60));
        let midway = state.value();
        assert!(midway > 0.0 && midway < 1.0, "midway: {midway}");
        let frames = run(&mut state, 60);
        assert!((state.value() - 1.0).abs() < 1e-6, "rests exactly open");
        assert!(frames < 90, "took {frames} frames");
        assert!(!state.is_animating());
    }

    #[test]
    fn a_reveal_turned_round_mid_flight_bends_back() {
        let mut state = RevealState::new(false);
        state.widget_updated(&WidgetNode::from(Reveal::new(true, 240.0, pane())));
        state.tick(ms(0));
        state.tick(ms(60));
        let midway = state.value();
        state.widget_updated(&WidgetNode::from(Reveal::new(false, 240.0, pane())));
        state.tick(ms(76));
        // No restart from an end: it carries on from where it was.
        assert!((state.value() - midway).abs() < 0.35);
        run(&mut state, 76);
        assert!(state.value().abs() < 1e-6);
    }

    #[test]
    fn closing_a_reveal_does_not_bounce_below_shut() {
        let mut state = RevealState::new(true);
        state.widget_updated(&WidgetNode::from(Reveal::new(false, 240.0, pane())));
        let mut lowest = 1.0_f32;
        let mut now = 0;
        while state.is_animating() && now < 5000 {
            now += 16;
            state.tick(ms(now));
            lowest = lowest.min(state.value());
        }
        assert!(lowest > -0.01, "went to {lowest}");
    }

    #[test]
    fn a_reveal_that_may_not_travel_lands_in_one_step() {
        let mut state = RevealState::new(false);
        state.jump = true;
        state.widget_updated(&WidgetNode::from(Reveal::new(true, 240.0, pane())));
        state.tick(ms(16));
        assert!((state.value() - 1.0).abs() < 1e-6);
        assert!(!state.is_animating());
    }

    #[test]
    fn a_reveal_given_a_new_size_while_it_shuts_keeps_its_edge_where_it_is() {
        // A pane dragged down to 300, then put away and restored to 520.
        let mut state = RevealState::new(true);
        state.extent = 300.0;
        state.widget_updated(&WidgetNode::from(Reveal::new(false, 520.0, pane())));
        assert!(
            (state.value() * 520.0 - 300.0).abs() < 0.5,
            "the edge is still 300 from the wall: {}",
            state.value() * 520.0
        );
        let mut last = state.value();
        let mut t = 0;
        state.tick(ms(0));
        while state.is_animating() && t < 4000 {
            t += 16;
            state.tick(ms(t));
            assert!(state.value() <= last + 1e-4, "and only shuts from there");
            last = state.value();
        }
        assert!(state.value().abs() < 1e-3);

        // Open, a new size is the hand's: no spring in between.
        let mut state = RevealState::new(true);
        state.extent = 300.0;
        state.widget_updated(&WidgetNode::from(Reveal::new(true, 520.0, pane())));
        assert!((state.value() - 1.0).abs() < 1e-6);
        assert!(!state.is_animating());
    }

    #[test]
    fn a_pop_stays_in_the_tree_until_it_has_left() {
        let mut state = PopState::new(false);
        assert!(!state.shown());
        assert!(!state.is_animating(), "a closed pop costs no frames");

        state.widget_updated(&WidgetNode::from(Pop::new(true, pane)));
        assert!(state.shown());
        run(&mut state, 0);
        assert!((state.value() - 1.0).abs() < 1e-6);

        state.widget_updated(&WidgetNode::from(Pop::new(false, pane)));
        assert!(state.shown(), "still there while it leaves");
        state.tick(ms(2000));
        state.tick(ms(2016));
        assert!(state.shown() && state.value() < 1.0);
        let frames = run(&mut state, 2016);
        assert!(!state.shown(), "out of the tree once gone");
        assert!(frames < 60, "took {frames} frames to leave");
        assert!(!state.is_animating());
    }

    #[test]
    fn a_pop_reopened_while_leaving_comes_back() {
        let mut state = PopState::new(true);
        run(&mut state, 0);
        state.widget_updated(&WidgetNode::from(Pop::new(false, pane)));
        state.tick(ms(1000));
        state.tick(ms(1032));
        state.widget_updated(&WidgetNode::from(Pop::new(true, pane)));
        run(&mut state, 1032);
        assert!(state.shown());
        assert!((state.value() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_pop_under_reduced_motion_is_there_or_not() {
        let mut state = PopState::new(false);
        state.reduce = true;
        state.widget_updated(&WidgetNode::from(Pop::new(true, pane)));
        state.tick(ms(16));
        assert!((state.value() - 1.0).abs() < 1e-6);
        state.widget_updated(&WidgetNode::from(Pop::new(false, pane)));
        state.tick(ms(32));
        assert!(!state.shown());
    }

    #[test]
    fn a_pop_keeps_what_it_last_showed_until_it_has_left() {
        let mut state = PopState::new(false);
        assert!(state.kept.is_none());
        state.widget_updated(&WidgetNode::from(Pop::showing(Some(pane()))));
        assert!(state.shown() && state.kept.is_some());
        run(&mut state, 0);

        // Closed: the app has nothing to build it from any more.
        state.widget_updated(&WidgetNode::from(Pop::showing(None)));
        assert!(state.shown(), "still there while it leaves");
        assert!(state.kept.is_some(), "and still has what to draw");
        state.tick(ms(2000));
        run(&mut state, 2000);
        assert!(!state.shown());
        assert!(state.kept.is_none(), "let go of once it has left");
    }

    #[test]
    fn how_far_a_layer_has_arrived_dims_a_scrim() {
        let scrim = Color::rgba(0, 0, 0, 120);
        assert_eq!(Present::HERE.tint(scrim), scrim);
        let half = Present {
            t: 0.5,
            leaving: false,
        };
        assert_eq!(half.tint(scrim), Color::rgba(0, 0, 0, 60));
        let gone = Present {
            t: 0.0,
            leaving: true,
        };
        assert_eq!(gone.tint(scrim).a, 0);
    }

    #[test]
    fn a_sheet_told_to_close_leaves_and_one_reopened_is_a_new_sheet() {
        let mut state = SheetState {
            shown: false,
            leaving: false,
            generation: 0,
            pending: false,
        };
        state.widget_updated(&WidgetNode::from(Sheet::new(true, pane)));
        assert!(state.shown() && !state.leaving());
        let first = state.generation;

        state.widget_updated(&WidgetNode::from(Sheet::new(false, pane)));
        assert!(
            state.shown() && state.leaving(),
            "in the tree while it leaves"
        );

        state.widget_updated(&WidgetNode::from(Sheet::new(true, pane)));
        assert!(state.shown() && !state.leaving());
        assert_ne!(state.generation, first, "the leaving one is not reused");
    }
}
