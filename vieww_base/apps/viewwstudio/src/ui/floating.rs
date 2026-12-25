//! Things that float over the window, and how they come and go.
//!
//! # The finding
//!
//! The menus, the Explorer's right-click menu, the folder picker, the welcome
//! card and the activity bar's tooltips were each `if open { layer }`: on
//! screen in one frame and gone in the next. The palette and the panes had
//! stopped doing that (`ui::palette`, `ui::mod`), which made the ones that
//! still cut look broken rather than plain.
//!
//! # Why each of them could not simply be wrapped
//!
//! Three things, and [`floating`] with [`Floating`] is the answer to all of
//! them:
//!
//! * **They are built from state that closing clears.** A context menu is
//!   built from "which file was clicked"; once it is dismissed there is
//!   nothing to build the leaving frames from. `Pop::showing` keeps the last
//!   layer it was given while it leaves.
//! * **Most have a full-window scrim.** Moved with the panel, the scrim
//!   uncovers a strip of the window; faded with it, the whole window goes
//!   through an offscreen layer. So the pop is *plain* — it moves nothing —
//!   and [`Floating`] dims the scrim in place and brings only the panel in.
//! * **A leaving layer must not take the next click.** The pop ignores the
//!   pointer from the moment it is told to close, so a menu on its way out
//!   cannot swallow the click that follows the one that dismissed it — the
//!   rule every one of these files states about being "absent, not
//!   transparent" still holds, and once it has left it is out of the tree.
//!
//! Headless (`Studio::chrome_motion` off) and under reduced motion each of
//! them is one frame, exactly as before.

use std::rc::Rc;

use vieww_foundation::{Alignment, Color, Offset};
use vieww_ui_kit::layer::{Pop, Present};
use vieww_widget::prelude::*;
use vieww_widget::widget_node_from;

use crate::ui::chrome::clickable;

/// Where a [`Floating`] panel sits in the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// Its top-left corner at this point: a menu under its title, a context
    /// menu at the pointer.
    At(Offset),
    /// Centred across the window, this far from the top: a modal card.
    TopCenter(f32),
}

/// What a click outside the panel does.
#[derive(Clone)]
pub enum Outside {
    /// Nothing is behind the panel to catch it: the click goes to whatever
    /// is under the pointer.
    Through,
    /// A scrim of this colour that calls this when clicked (dismiss).
    Dismiss(Color, Rc<dyn Fn()>),
}

impl std::fmt::Debug for Outside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Through => f.write_str("Through"),
            Self::Dismiss(color, _) => write!(f, "Dismiss({color:?})"),
        }
    }
}

/// A panel over the window, with what is behind it.
///
/// Built under [`floating`], it reads how far the layer has arrived: the
/// scrim dims in place and the panel comes in from [`from`](Self::from).
/// Built on its own it is simply in place.
#[derive(Debug, Clone)]
pub struct Floating {
    pub place: Place,
    /// Where the panel starts, relative to its place.
    pub from: Offset,
    pub outside: Outside,
    pub panel: WidgetNode,
}

impl Floating {
    /// A panel at `place` that comes down a few pixels into it, with nothing
    /// behind it.
    #[must_use]
    pub fn new(place: Place, panel: impl Into<WidgetNode>) -> Self {
        Self {
            place,
            from: Offset::new(0.0, -8.0),
            outside: Outside::Through,
            panel: panel.into(),
        }
    }

    /// A scrim of `color` behind the panel that calls `on_tap` when clicked.
    #[must_use]
    pub fn dismiss(mut self, color: Color, on_tap: impl Fn() + 'static) -> Self {
        self.outside = Outside::Dismiss(color, Rc::new(on_tap));
        self
    }

    #[must_use]
    pub const fn from(mut self, from: Offset) -> Self {
        self.from = from;
        self
    }
}

impl Widget for Floating {
    fn debug_name(&self) -> &'static str {
        "Floating"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let present = Present::of(ctx);
        let mut layers: Vec<WidgetNode> = Vec::with_capacity(2);
        if let Outside::Dismiss(color, on_tap) = &self.outside {
            let (color, on_tap) = (present.tint(*color), Rc::clone(on_tap));
            layers.push(
                Positioned::new()
                    .left(0.0)
                    .right(0.0)
                    .top(0.0)
                    .bottom(0.0)
                    .child(clickable(
                        move || Container::new().color(color).into(),
                        move || on_tap(),
                    ))
                    .into(),
            );
        }
        let panel = present.arrive(ctx, self.from, self.panel.clone());
        let (alignment, placed) = match self.place {
            Place::At(at) => (
                Alignment::TOP_LEFT,
                Positioned::new().left(at.dx).top(at.dy).child(panel),
            ),
            Place::TopCenter(top) => (
                Alignment::TOP_CENTER,
                Positioned::new().top(top).child(panel),
            ),
        };
        layers.push(placed.into());
        Stack::new().alignment(alignment).children(layers).into()
    }
}

widget_node_from!(Floating);

/// Show `layer` while there is one, easing it in, and keep the last one on
/// screen while it eases out. `None` once it has been dismissed.
#[must_use]
pub fn floating(layer: Option<Floating>) -> WidgetNode {
    Pop::showing(layer.map(WidgetNode::from)).plain().into()
}
