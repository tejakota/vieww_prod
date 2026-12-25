//! The panes give way before the editor does.
//!
//! # The finding
//!
//! The shell is an editor between a sidebar and a preview pane, and each of
//! those keeps a smallest width of its own (180 and 300). Nothing kept one
//! for the *editor*: in a window narrower than the panes' asked widths plus
//! the chrome, the editor took what was left, which at 960 points was 166
//! and at 800 was six. Its tab strip, the find bar and the status bar's left
//! group were laid out into room they did not have and ran under the card's
//! clip — on any laptop where the studio was snapped to half the screen.
//!
//! # The rule
//!
//! The editor keeps [`MIN_EDITOR`]. Above that the panes are what they were
//! asked to be; where they do not fit, they give way in this order, and come
//! back in the reverse order as the window grows:
//!
//! 1. the pane the person did **not** last ask for narrows to its smallest;
//! 2. the pane they did ask for narrows to its smallest;
//! 3. the one they did not ask for is put away;
//! 4. the one they did ask for is put away.
//!
//! "Asked for" is [`Studio::fit_prefers_sidebar`]: opening the sidebar or
//! choosing a view prefers the sidebar, and it starts out preferring the
//! preview, which is the pane the product is named for.
//!
//! At the smallest window the platform allows ([`MIN_WINDOW`]) the first two
//! steps are enough: both panes are there, narrowed. Steps three and four
//! are for a window that got smaller anyway — a tiling window manager, or
//! one that snaps a window to a third of a screen, does not ask first.
//!
//! Nothing here touches what the person chose. `sidebar_width`,
//! `preview_width` and `right_open` stay as they were, so widening the window
//! puts everything back, and a pane put away by the fit slides shut on the
//! same reveal a toggle uses.
//!
//! [`Studio::fit_prefers_sidebar`]: crate::Studio::fit_prefers_sidebar

use crate::state::{MIN_PANE, MIN_SIDEBAR};
use crate::ui::chrome::{CARD_FRAME, CARD_GAP};
use crate::ui::{activity_bar, divider};

/// The narrowest the editor is ever left: a tab, its close button, and about
/// forty columns of code at the default size.
pub const MIN_EDITOR: f32 = 280.0;

/// The smallest window the shell is laid out for, and the same floor Wright
/// has: half of a 1920-wide screen. Every view, tab and overlay fits from
/// here up (`tests/fit.rs` walks them), and the platform keeps the window
/// from being dragged smaller (`App::min_size`).
///
/// At this width the editor has its smallest width and one pane beside it;
/// from about 1040 the sidebar and the preview are both there.
pub const MIN_WINDOW: vieww_foundation::Size = vieww_foundation::Size {
    width: 960.0,
    height: 600.0,
};

/// The panes as they are drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Panes {
    /// The sidebar's width, or `0.0` put away.
    pub sidebar: f32,
    /// The right pane's width, or `None` put away.
    pub right: Option<f32>,
}

/// What the sidebar costs the row at `width`: its card, and its seam, which
/// keeps its place when the sidebar is shut.
fn sidebar_cost(width: f32) -> f32 {
    divider::WIDTH + if width > 0.0 { width + CARD_FRAME } else { 0.0 }
}

/// What the right pane costs the row: its seam and its card.
fn right_cost(width: Option<f32>) -> f32 {
    width.map_or(0.0, |width| divider::WIDTH + width + CARD_FRAME)
}

/// The room the two panes share in a window `window` wide: everything that
/// is not the window's margins, the activity bar, or the editor at its
/// smallest.
#[must_use]
pub fn room(window: f32, activity_bar: bool) -> f32 {
    let bar = if activity_bar {
        activity_bar::WIDTH + CARD_FRAME + CARD_GAP
    } else {
        0.0
    };
    window - 2.0 * CARD_GAP - bar - (MIN_EDITOR + CARD_FRAME)
}

/// Fit the panes as asked (`sidebar` wide, or `0.0` shut; `right` wide, or
/// `None` shut) into a window `window` wide. See the module docs.
#[must_use]
pub fn panes(
    window: f32,
    activity_bar: bool,
    sidebar: f32,
    right: Option<f32>,
    prefers_sidebar: bool,
) -> Panes {
    let room = room(window, activity_bar);
    let fits = |sidebar: f32, right: Option<f32>| sidebar_cost(sidebar) + right_cost(right) <= room;
    if fits(sidebar, right) {
        return Panes { sidebar, right };
    }
    // Narrow one pane as far as its smallest, leaving the other alone.
    let narrow_right = |sidebar: f32, right: Option<f32>| {
        right.map(|width| {
            let spare = room - sidebar_cost(sidebar) - divider::WIDTH - CARD_FRAME;
            width.min(spare).max(MIN_PANE.min(width))
        })
    };
    let narrow_sidebar = |sidebar: f32, right: Option<f32>| {
        if sidebar <= 0.0 {
            return 0.0;
        }
        let spare = room - right_cost(right) - divider::WIDTH - CARD_FRAME;
        sidebar.min(spare).max(MIN_SIDEBAR.min(sidebar))
    };

    let asked = (sidebar, right);
    let (mut sidebar, mut right) = (sidebar, right);
    // 1 and 2: the pane not asked for narrows first, then the other.
    if prefers_sidebar {
        right = narrow_right(sidebar, right);
        sidebar = narrow_sidebar(sidebar, right);
    } else {
        sidebar = narrow_sidebar(sidebar, right);
        right = narrow_right(sidebar, right);
    }
    if fits(sidebar, right) {
        return Panes { sidebar, right };
    }
    // 3: the pane not asked for is put away, and the other has the room —
    // as much of what it asked for as there now is.
    if prefers_sidebar {
        right = None;
        sidebar = narrow_sidebar(asked.0, right);
    } else {
        sidebar = 0.0;
        right = narrow_right(sidebar, asked.1);
    }
    if fits(sidebar, right) {
        return Panes { sidebar, right };
    }
    // 4: and then the other.
    Panes {
        sidebar: 0.0,
        right: None,
    }
}

/// The widest each pane may be dragged in a window this wide with the other
/// pane as it is drawn: the divider's `max`, so the edge stops where the
/// editor would go under its smallest and the hand cannot pull it further.
#[must_use]
pub fn widest(window: f32, activity_bar: bool, fitted: Panes) -> (f32, f32) {
    let room = room(window, activity_bar);
    let sidebar = room - right_cost(fitted.right) - divider::WIDTH - CARD_FRAME;
    let right = room - sidebar_cost(fitted.sidebar) - divider::WIDTH - CARD_FRAME;
    (sidebar.max(MIN_SIDEBAR), right.max(MIN_PANE))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The editor's width with these panes drawn.
    fn editor(window: f32, bar: bool, panes: Panes) -> f32 {
        room(window, bar) + MIN_EDITOR - sidebar_cost(panes.sidebar) - right_cost(panes.right)
    }

    #[test]
    fn a_window_with_room_gets_what_was_asked_for() {
        let asked = Panes {
            sidebar: 248.0,
            right: Some(460.0),
        };
        assert_eq!(panes(1440.0, true, 248.0, Some(460.0), false), asked);
        assert_eq!(panes(1440.0, true, 248.0, Some(460.0), true), asked);
        assert_eq!(
            panes(1440.0, true, 0.0, None, false),
            Panes {
                sidebar: 0.0,
                right: None
            }
        );
    }

    #[test]
    fn the_editor_never_goes_under_its_smallest_at_any_width() {
        for prefers in [false, true] {
            for bar in [false, true] {
                for width in (960..=1600).step_by(7) {
                    #[expect(clippy::cast_precision_loss, reason = "a window width")]
                    let width = width as f32;
                    for (sidebar, right) in [
                        (248.0, Some(460.0)),
                        (480.0, Some(900.0)),
                        (0.0, Some(460.0)),
                        (248.0, None),
                    ] {
                        let fitted = panes(width, bar, sidebar, right, prefers);
                        assert!(
                            editor(width, bar, fitted) >= MIN_EDITOR - 0.01,
                            "{width}: {fitted:?} leaves the editor {}",
                            editor(width, bar, fitted)
                        );
                        // And a pane that is drawn is never under its own
                        // smallest, nor wider than it was asked to be.
                        if fitted.sidebar > 0.0 {
                            assert!(fitted.sidebar >= MIN_SIDEBAR && fitted.sidebar <= sidebar);
                        }
                        if let (Some(drawn), Some(asked)) = (fitted.right, right) {
                            assert!(drawn >= MIN_PANE && drawn <= asked);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn they_give_way_in_order_and_the_one_asked_for_goes_last() {
        let ask = |width: f32, prefers: bool| panes(width, true, 248.0, Some(460.0), prefers);
        // Preferring the preview (the default): the sidebar narrows first…
        let a = ask(1060.0, false);
        assert!(a.sidebar < 248.0 && a.sidebar >= MIN_SIDEBAR, "{a:?}");
        assert_eq!(a.right, Some(460.0), "…and the preview is left alone");
        // …then the preview narrows…
        let b = ask(1000.0, false);
        assert_eq!(b.sidebar, MIN_SIDEBAR);
        assert!(
            b.right.unwrap() < 460.0 && b.right.unwrap() >= MIN_PANE,
            "{b:?}"
        );
        // …and where both cannot be there at their smallest, the sidebar is
        // put away and the preview has the room.
        let room = room(800.0, true);
        let c = ask(800.0, false);
        assert_eq!(c.sidebar, 0.0);
        assert!(c.right.unwrap() >= MIN_PANE, "{c:?}");
        assert!(right_cost(c.right) + sidebar_cost(0.0) <= room);

        // Preferring the sidebar, it is the preview that goes.
        let e = ask(800.0, true);
        assert!(e.sidebar >= MIN_SIDEBAR, "{e:?}");
        assert_eq!(e.right, None);
    }

    #[test]
    fn widening_the_window_puts_everything_back() {
        let mut last = panes(MIN_WINDOW.width, true, 248.0, Some(460.0), false);
        for width in (960..=1500).step_by(10) {
            #[expect(clippy::cast_precision_loss, reason = "a window width")]
            let now = panes(width as f32, true, 248.0, Some(460.0), false);
            assert!(
                now.right.unwrap_or(0.0) >= last.right.unwrap_or(0.0) - 0.01,
                "the preview never narrows as the window widens: {last:?} then {now:?}"
            );
            last = now;
        }
        assert_eq!(
            last,
            Panes {
                sidebar: 248.0,
                right: Some(460.0)
            }
        );
    }

    #[test]
    fn a_seam_cannot_be_dragged_past_what_the_editor_can_spare() {
        let fitted = panes(1000.0, true, 248.0, Some(460.0), false);
        let (sidebar, right) = widest(1000.0, true, fitted);
        let pushed = Panes {
            sidebar: fitted.sidebar,
            right: Some(right),
        };
        assert!(editor(1000.0, true, pushed) >= MIN_EDITOR - 0.01);
        let pushed = Panes {
            sidebar,
            right: fitted.right,
        };
        assert!(editor(1000.0, true, pushed) >= MIN_EDITOR - 0.01);
    }
}
