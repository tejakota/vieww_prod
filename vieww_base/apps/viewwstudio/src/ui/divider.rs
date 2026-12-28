//! The draggable split between two panes.
//!
//! **The divider is the gutter.** In the card shell every region is a rounded
//! surface with [`CARD_GAP`](crate::ui::chrome::CARD_GAP) of window ground
//! showing around it, and this occupies exactly that gap rather than adding a
//! strip of its own — otherwise a resizable split is visibly wider than a
//! fixed one and the shell's rhythm breaks at every second seam.
//!
//! So it paints nothing at rest. The ground behind it is the separator.
//!
//! # It used to paint nothing at *any* time until it was already moving
//!
//! Reported: "there is a minimizer functionality between panes, but the
//! minimizer icon/pointer is not showing up — the user will get confused."
//!
//! Both halves of that were true, and they are two different mechanisms:
//!
//! 1. **No pointer.** [`Cursor::ResizeColumn`] has existed since the pointer
//!    module was written and the winit backend has passed the shape to the
//!    window all along, but nothing in the workspace could *ask* for one:
//!    `RenderEditableText`'s I-beam was the only cursor any object returned.
//!    So the mouse showed a plain arrow over a seam that resizes two panes, and
//!    the one thing every desktop user recognises a split by was missing.
//!    [`CursorArea`] exists now and this is its first
//!    caller.
//!
//! 2. **No mark.** The gutter is the separator at rest, which is right, and it
//!    was *also* the separator while the pointer was on it, which is not: the
//!    seam gave no sign it could be grabbed until a drag was already underway,
//!    at which point the person has learned it by accident. A grip now fades in
//!    under the pointer — the same thing every editor with a sash does, and the
//!    reason none of them need to explain it.
//!
//! The grip is drawn only while the pointer is near the seam or a drag is in
//! flight, so a still screenshot of the studio is unchanged and the shell's
//! rhythm at rest is exactly what it was.
//!
//! # It notices the pointer coming, and it can be thrown
//!
//! Two things a hand expects of a seam that this one did not do:
//!
//! * **The grip was a six-point target you had to already be on.** It lit
//!   only once the pointer was exactly over the gutter, which is the moment
//!   it stops being useful as a guide. It now rises as the pointer comes
//!   within [`REACH`] (`vieww_ui_kit::near`), and sits level with the
//!   pointer rather than at the middle of a nine-hundred-point seam, so the
//!   handle is where the hand is going.
//! * **A pane could be made small but not put away.** Dragging a seam into
//!   its wall stopped at the pane's smallest size and stayed there. Pushed
//!   [`PUSH_SHUT`] points further — the seam turns to say so — or thrown at
//!   the wall faster than [`FLICK`], letting go shuts the pane, at the size
//!   it had before the drag so that opening it again is not a second job.

use std::cell::Cell;
use std::rc::Rc;

use vieww_foundation::{Axis, Cursor};
use vieww_ui_kit::near::Near;
use vieww_widget::prelude::*;
use vieww_widget::{widget_node_from, Container, CursorArea};

/// The hit width, which is the gutter width — see the module note.
pub const WIDTH: f32 = crate::ui::chrome::CARD_GAP;

/// How wide the divider is to grab, and why it is not the theme's touch target.
///
/// # The defect this fixes
///
/// `GestureDetector` expands every control to `Metrics::touch_target` — 48
/// points — centred on its own box, so that a small control is still reachable
/// with a finger. Applied to a **six-point line in a six-point gutter** that is
/// a hit area reaching twenty-one points into the card on each side, sitting on
/// top of whatever those cards have at their edges. What they have at their
/// edges is controls: the tab strip's New File button ends flush against the
/// editor card's right edge, and the preview pane's tabs start flush against
/// its left one.
///
/// The symptom, reported from use: pressing the drawn "+" did nothing, and
/// pressing a few millimetres to its left worked. Measured, the "+" is painted
/// across x 948.9–957.1 and was reachable only across 929–944 — everything from
/// 945 rightwards went to the divider, which is invisible.
///
/// `GestureDetector::touch_target`'s own documentation names this exact case as
/// its one considered exception: `Chip`, "because chips come in rows where an
/// expanded target would overlap its neighbours on both sides". A divider is
/// that with the neighbours pressed right up against it.
///
/// Twelve rather than six, so that a divider is still grabbable where a card
/// does not want the point, and three points of reach on each side stays inside
/// the cards' rounded corners rather than over their contents.
///
/// # What those extra points are actually worth, measured
///
/// **In this shell: nothing, and that is correct.** `RenderTree::hit_test` runs
/// the widened pass only as a *fallback* for a point that hit nothing — the very
/// rule that fixed the "+" above — and both of this seam's neighbours are cards
/// that take the tight pass across their whole width. Driven headlessly, a press
/// and drag resizes the sidebar across exactly x 312–317 on a 1440-point window
/// and nowhere else: the six points of drawn gutter, and not one point more.
///
/// So this number is a *ceiling on the damage* rather than a promise of reach.
/// It is why the seam no longer eats its neighbours' controls; it is not why the
/// seam can be grabbed. Anything that wants a genuinely wider grab has to take
/// the space in layout, which would make the gutter wider than
/// [`CARD_GAP`](crate::ui::chrome::CARD_GAP) and break the shell's rhythm — the
/// thing the module note opens by refusing.
///
/// `apps/viewwstudio/tests/seam.rs` pins the consequence that matters: the band
/// where a drag starts and the band where the pointer promises one are the same
/// band. A cursor that changed over a card's edge would be a promise the click
/// there does not keep.
pub const GRAB: f32 = 12.0;

/// How long the grip is, down the middle of the seam.
///
/// A short bar rather than the full height: a line running the whole way is a
/// border, and the shell already decided its seams are ground rather than
/// borders. A bar centred in the gutter reads as a handle, which is what it is.
const GRIP: f32 = 28.0;

/// How far from the seam the grip starts to show, in points.
pub const REACH: f32 = 26.0;

/// How far past a pane's smallest size the pointer has to push for letting
/// go to shut the pane.
pub const PUSH_SHUT: f32 = 56.0;

/// A seam that has reached its pane's smallest size and is let go still
/// moving toward the wall faster than this, in points a second, shuts the
/// pane: thrown into the wall, not set down beside it. (A fast resize that
/// ends anywhere else is only a resize.)
pub const FLICK: f32 = 1100.0;

thread_local! {
    /// The one drag in flight (a pointer drags one seam at a time): how far
    /// the pointer is past the pane's smallest size, and the size the pane
    /// had when the drag began.
    static PUSH: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
}

/// What to do when a pane is pushed or thrown shut. Given the size the pane
/// had when the drag began, to restore before closing it.
#[derive(Clone)]
pub struct Collapse(Rc<dyn Fn(f32)>);

impl Collapse {
    pub fn new(shut: impl Fn(f32) + 'static) -> Self {
        Self(Rc::new(shut))
    }
}

impl std::fmt::Debug for Collapse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Collapse")
    }
}

/// One step of a drag: `delta` grows the pane when positive. Returns the
/// pane's new size and whether letting go now would shut it.
fn drag_step(size: f32, delta: f32, min: f32, max: f32) -> (f32, bool) {
    let (mut past, began) = PUSH.get();
    let mut delta = delta;
    if past > 0.0 {
        // The pointer is beyond the pane's smallest size: it comes back to
        // the edge before the edge moves again, so the two meet where they
        // parted.
        if delta > 0.0 {
            let back = delta.min(past);
            past -= back;
            delta -= back;
        } else {
            past -= delta;
            delta = 0.0;
        }
    }
    let wanted = size + delta;
    if wanted < min {
        past += min - wanted;
    }
    PUSH.set((past, began));
    (wanted.clamp(min, max), past > PUSH_SHUT)
}

/// The grip: a short bar level with the pointer as it nears, the whole seam
/// in the accent colour while it is dragged, and in the text colour once
/// letting go would shut the pane.
fn grip(axis: Axis, theme: &ThemeData, dragging: bool, armed: bool, hovered: bool) -> WidgetNode {
    let colors = theme.colors;
    if dragging {
        // The seam being dragged is the one thing on screen that is moving;
        // it says so in the accent colour — or, pushed far enough that
        // letting go shuts the pane, in the colour of the text.
        let color = if armed {
            colors.on_surface
        } else {
            colors.primary
        };
        let bar = Container::new().color(color).radius(WIDTH / 2.0);
        let bar = match axis {
            Axis::Horizontal => bar.width(WIDTH - 2.0).height(f32::INFINITY),
            Axis::Vertical => bar.height(WIDTH - 2.0).width(f32::INFINITY),
        };
        let seam = Container::new()
            .alignment(vieww_foundation::Alignment::CENTER)
            .child(bar);
        return match axis {
            Axis::Horizontal => seam.width(WIDTH).into(),
            Axis::Vertical => seam.height(WIDTH).into(),
        };
    }
    let outline = colors.outline;
    Near::new(REACH, move |near| {
        // Under the pointer it is fully there, as before; on the way it
        // rises with the distance left.
        let lit = if hovered { 1.0 } else { near.nearness };
        let seam = Container::new();
        let seam = match axis {
            Axis::Horizontal => seam.width(WIDTH),
            Axis::Vertical => seam.height(WIDTH),
        };
        let Some(at) = near.at.filter(|_| lit > 0.0) else {
            // Transparent, not `chrome.line`: at rest the window ground
            // behind the gutter is already the separator, and a line drawn
            // on top of it is a second one.
            return seam.into();
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a fraction of a u8 is a u8"
        )]
        let alpha = (f32::from(outline.a) * lit.clamp(0.0, 1.0)).round() as u8;
        // `outline` is the theme's quietest line, so this reads as part of
        // the chrome rather than as a control that has appeared out of
        // nowhere.
        let bar = Container::new()
            .color(outline.with_alpha(alpha))
            .radius(WIDTH / 2.0);
        // Level with the pointer: the handle is where the hand is going.
        let placed = match axis {
            Axis::Horizontal => Positioned::new()
                .left(1.0)
                .top(at.dy - GRIP / 2.0)
                .width(WIDTH - 2.0)
                .height(GRIP),
            Axis::Vertical => Positioned::new()
                .top(1.0)
                .left(at.dx - GRIP / 2.0)
                .height(WIDTH - 2.0)
                .width(GRIP),
        }
        .child(bar);
        seam.child(
            vieww_widget::Clip::rect().child(
                Stack::new()
                    .fit(StackFit::Expand)
                    .children(children![placed]),
            ),
        )
        .into()
    })
    .into()
}

/// Which way the pane grows when the divider moves right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grows {
    /// The pane on the left of the divider — dragging right makes it wider.
    Leading,
    /// The pane on the right — dragging right makes it narrower.
    Trailing,
}

/// A vertical divider that writes a width, clamped, on every drag update.
#[derive(Debug)]
pub struct VerticalDivider {
    pub width: vieww_element::Signal<f32>,
    pub grows: Grows,
    pub min: f32,
    pub max: f32,
    /// True while this seam is under the pointer's drag.
    ///
    /// A signal rather than a `Pressable` press amount because a drag is not a
    /// press: the pointer leaves the divider's own bounds within a few pixels
    /// of starting, and a widget that dimmed only while the finger was still
    /// on it would go dark for the whole of every real resize.
    pub active: vieww_element::Signal<bool>,
    /// True while the pointer is resting on this seam, so the grip can appear
    /// before anything is dragged. Separate from `active` for the reason above:
    /// during a drag the pointer is usually somewhere else entirely, and the
    /// grip has to stay lit.
    pub hovered: vieww_element::Signal<bool>,
    /// True while a drag has pushed far enough past the pane's smallest size
    /// that letting go will shut it. One signal for every seam, since one
    /// pointer drags one seam at a time.
    pub armed: vieww_element::Signal<bool>,
    /// Shut the pane: it was pushed [`PUSH_SHUT`] past its smallest size, or
    /// thrown at its wall. `None` for a seam whose pane cannot be put away.
    pub on_collapse: Option<Collapse>,
}

impl Widget for VerticalDivider {
    fn debug_name(&self) -> &'static str {
        "VerticalDivider"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let theme = ThemeData::of(ctx);
        let width = self.width.clone();
        let active = self.active.clone();
        let (grows, min, max) = (self.grows, self.min, self.max);

        let (start, end) = (active.clone(), active.clone());
        let (enter, leave) = (self.hovered.clone(), self.hovered.clone());
        let (begun, arming, disarm) = (width.clone(), self.armed.clone(), self.armed.clone());
        let thrown_width = width.clone();
        let on_collapse = self.on_collapse.clone();
        let collapses = on_collapse.is_some();

        // Lit while the pointer is on the seam *or* a drag is in flight. The
        // drag half matters because the pointer is off the seam for all but the
        // first few pixels of a resize.
        let dragging = self.active.get();
        let armed = dragging && self.armed.get();

        let seam = GestureDetector::new()
            // See `GRAB`: the theme's 48-point minimum would put this
            // invisible strip on top of the controls at both cards' edges.
            .touch_target(GRAB)
            .drag_axis(Axis::Horizontal)
            .on_hover(move |inside| {
                if inside {
                    enter.set(true);
                } else {
                    leave.set(false);
                }
            })
            .on_drag_start(move |_| {
                PUSH.set((0.0, begun.peek()));
                start.set(true);
            })
            .on_drag_end(move |details| {
                end.set(false);
                let toward_wall = match grows {
                    Grows::Leading => -details.velocity.dx,
                    Grows::Trailing => details.velocity.dx,
                };
                let (past, began) = PUSH.replace((0.0, 0.0));
                if disarm.peek() {
                    disarm.set(false);
                }
                if let Some(collapse) = &on_collapse {
                    let thrown = toward_wall > FLICK && thrown_width.peek() <= min + 1.0;
                    if past > PUSH_SHUT || thrown {
                        (collapse.0)(began);
                    }
                }
            })
            .on_drag_update(move |details| {
                let delta = match grows {
                    Grows::Leading => details.delta.dx,
                    Grows::Trailing => -details.delta.dx,
                };
                let size = width.peek();
                if size <= 0.0 && delta <= 0.0 {
                    // Shut, and pushed further shut: nothing to do.
                    return;
                }
                // Clamped here rather than in the layout: a pane that stops at
                // its minimum stops *tracking the finger* there, and the
                // distance the finger goes on is kept (`drag_step`) so the
                // two meet again where they parted.
                let (next, shut) = drag_step(size.max(min), delta, min, max);
                if (next - size).abs() > f32::EPSILON {
                    width.set(next);
                }
                let shut = shut && collapses;
                if arming.peek() != shut {
                    arming.set(shut);
                }
            })
            .child(grip(
                Axis::Horizontal,
                &theme,
                dragging,
                armed,
                self.hovered.get(),
            ));

        // The pointer shape, which is what tells somebody the seam is draggable
        // *before* they try it. See the module note: nothing in the workspace
        // could ask for a cursor until `CursorArea`.
        // The shape covers the drawn gutter, which — measured — is exactly
        // where a drag starts. See `GRAB`: the extra reach is a fallback that
        // this seam's neighbours never yield, so promising a resize any wider
        // would be promising one that does not happen.
        CursorArea::new(Cursor::ResizeColumn).child(seam).into()
    }
}

widget_node_from!(VerticalDivider);

/// The same seam, lying down: the split between the panes and the bottom panel.
///
/// # Why this did not exist
///
/// Reported: "no pane dragger/hider for the bottom terminal/output window pane,
/// similar to what we have for editor and renderer." Correct — the panel was a
/// fixed 176 points. The tab strip collapses it to nothing and brings it back at
/// the same height, which is a *hider* and was the whole story; a build whose
/// output is forty lines long and a `cargo test` run that prints two hundred got
/// the same seven visible rows.
///
/// Everything below is [`VerticalDivider`] with the axis turned: the gutter is
/// the same [`CARD_GAP`](crate::ui::chrome::CARD_GAP), the grip is the same bar
/// rotated, and the cursor is [`Cursor::ResizeRow`] — which, like its column
/// twin, had never been asked for by anything in the workspace.
///
/// Dragging **up** makes the panel taller, which is why `on_drag_update` negates
/// `dy`: the panel is the pane *below* the seam, and a seam that moved the wrong
/// way would be worse than none.
#[derive(Debug)]
pub struct HorizontalDivider {
    pub height: vieww_element::Signal<f32>,
    pub min: f32,
    pub max: f32,
    pub active: vieww_element::Signal<bool>,
    pub hovered: vieww_element::Signal<bool>,
    /// As [`VerticalDivider::armed`].
    pub armed: vieww_element::Signal<bool>,
    /// As [`VerticalDivider::on_collapse`].
    pub on_collapse: Option<Collapse>,
}

impl Widget for HorizontalDivider {
    fn debug_name(&self) -> &'static str {
        "HorizontalDivider"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let theme = ThemeData::of(ctx);
        let height = self.height.clone();
        let (min, max) = (self.min, self.max);

        let (start, end) = (self.active.clone(), self.active.clone());
        let (enter, leave) = (self.hovered.clone(), self.hovered.clone());
        let (begun, arming, disarm) = (height.clone(), self.armed.clone(), self.armed.clone());
        let thrown_height = height.clone();
        let on_collapse = self.on_collapse.clone();
        let collapses = on_collapse.is_some();

        let dragging = self.active.get();
        let armed = dragging && self.armed.get();

        let seam = GestureDetector::new()
            .touch_target(GRAB)
            .drag_axis(Axis::Vertical)
            .on_hover(move |inside| {
                if inside {
                    enter.set(true);
                } else {
                    leave.set(false);
                }
            })
            .on_drag_start(move |_| {
                PUSH.set((0.0, begun.peek()));
                start.set(true);
            })
            .on_drag_end(move |details| {
                end.set(false);
                let (past, began) = PUSH.replace((0.0, 0.0));
                if disarm.peek() {
                    disarm.set(false);
                }
                if let Some(collapse) = &on_collapse {
                    // The panel's wall is the bottom of the window: down.
                    let thrown = details.velocity.dy > FLICK && thrown_height.peek() <= min + 1.0;
                    if past > PUSH_SHUT || thrown {
                        (collapse.0)(began);
                    }
                }
            })
            .on_drag_update(move |details| {
                // Up is negative, and up makes the panel taller.
                let size = height.peek();
                let (next, shut) = drag_step(size, -details.delta.dy, min, max);
                if (next - size).abs() > f32::EPSILON {
                    height.set(next);
                }
                let shut = shut && collapses;
                if arming.peek() != shut {
                    arming.set(shut);
                }
            })
            .child(grip(
                Axis::Vertical,
                &theme,
                dragging,
                armed,
                self.hovered.get(),
            ));

        CursorArea::new(Cursor::ResizeRow).child(seam).into()
    }
}

widget_node_from!(HorizontalDivider);
