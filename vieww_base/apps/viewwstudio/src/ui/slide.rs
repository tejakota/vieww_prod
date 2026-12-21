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
//! one chosen slides in from the other, joined edge to edge, easing out over
//! [`SLIDE`] — the same shape as Wright's `glide` (`apps/wright/app/src/ui/
//! kit.rs`). Going right in the list slides left, and back again.
//!
//! # What it costs
//!
//! Only two pages are ever built: the one being left and the one coming in,
//! and the one being left only for the length of the slide. Both are built in
//! the *caller's* build, once, and the per-frame work is two translations —
//! a paint-time transform, no relayout — which is what keeps the motion
//! light. A settled track is one page in a one-child stack.
//!
//! Each page is keyed by its index, so the page being left keeps its element
//! (and its scroll, and its state) while it moves, rather than being remounted
//! into a new position.
//!
//! Reduce Motion (a zero `duration_short` in the theme's motion) jumps.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use vieww_animation::Curve;
use vieww_foundation::{Color, Offset};
use vieww_widget::prelude::*;
use vieww_widget::{
    Animated, Clip, Container, LayoutBuilder, Positioned, SizedBox, Stack, StackFit, Transformed,
};

/// How long a page takes to slide into place.
pub const SLIDE: Duration = Duration::from_millis(420);

thread_local! {
    /// Per track: the page it is leaving and the page it is going to. Equal
    /// when it is settled. Written by the caller's build when the index
    /// changes, and settled by the animation's last frame.
    static TRACKS: RefCell<HashMap<&'static str, (usize, usize)>> = RefCell::new(HashMap::new());
}

/// The slide's duration and curve, honouring Reduce Motion.
fn timing(ctx: &BuildContext) -> (Duration, Curve) {
    if ThemeData::of(ctx).motion.duration_short.is_zero() {
        (Duration::ZERO, Curve::EASE_OUT)
    } else {
        (SLIDE, Curve::EASE_OUT)
    }
}

/// A track of pages showing page `index`, sliding when `index` changes.
///
/// `key` names the track (one per surface, `'static` so it can be a map key
/// for the life of the process). `fade_to` is the pane's background, which a
/// sliding page fades toward. `page` builds page `i`; it is called for the
/// page shown and, while a slide runs, for the page being left — never for
/// any other.
#[must_use]
pub fn track(
    ctx: &BuildContext,
    key: &'static str,
    index: usize,
    fade_to: Color,
    mut page: impl FnMut(usize) -> WidgetNode,
) -> WidgetNode {
    let (duration, curve) = timing(ctx);
    let (from, to) = TRACKS.with(|tracks| {
        let mut tracks = tracks.borrow_mut();
        let entry = tracks.entry(key).or_insert((index, index));
        if entry.1 != index {
            *entry = (entry.1, index);
        }
        if duration.is_zero() {
            entry.0 = index;
        }
        *entry
    });

    let current = page(to);
    let leaving = (from != to).then(|| page(from));

    #[expect(clippy::cast_precision_loss, reason = "a track has a handful of pages")]
    let (from_f, to_f) = (from as f32, to as f32);

    Clip::rect()
        .child(LayoutBuilder::new(move |constraints: Constraints| {
            let width = constraints.max_width;
            let current = current.clone();
            let leaving = leaving.clone();
            Animated::new(to_f)
                .duration(duration)
                .curve(curve)
                .key(format!("slide-{key}"))
                .build(move |position| {
                    let Some(leaving) = leaving.clone() else {
                        return one(key, to, fade_to, current.clone());
                    };
                    let span = to_f - from_f;
                    let progress = ((position - from_f) / span).clamp(0.0, 1.0);
                    if progress >= 0.999 {
                        // The slide's last frame: the page left behind is
                        // dropped from here on, and from the caller's next
                        // build.
                        TRACKS.with(|tracks| {
                            if let Some(entry) = tracks.borrow_mut().get_mut(key) {
                                entry.0 = entry.1;
                            }
                        });
                        return one(key, to, fade_to, current.clone());
                    }
                    // Forward in the list moves the track left.
                    let direction = span.signum();
                    let shift = progress * width * direction;
                    Stack::new()
                        .fit(StackFit::Expand)
                        .children(children![
                            keyed(key, from, -shift, width, fade_to, leaving),
                            keyed(
                                key,
                                to,
                                direction.mul_add(width, -shift),
                                width,
                                fade_to,
                                current.clone()
                            ),
                        ])
                        .into()
                })
                .into()
        }))
        .into()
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
