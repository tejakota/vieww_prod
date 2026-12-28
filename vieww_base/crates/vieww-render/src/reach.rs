//! Every place on a screen a tap does something, and how much of the screen a
//! finger may land on and still press it.
//!
//! For a test that holds an application to "a finger can press everything",
//! and for an inspector. It asks the question a person's hand asks — by
//! pressing, a point at a time, outward from each control's edges — rather
//! than reading the reach a control *declares*, because the two came apart
//! once already: see [`RenderTree::hit_test_reaching`](crate::RenderTree::hit_test_reaching).

use std::collections::HashSet;

use vieww_foundation::{Offset, PointerDeviceKind, Rect, Size};

use crate::{FrameDriver, NodeDescription, RenderId, RenderObject};

/// A place a press does something.
#[derive(Debug, Clone, PartialEq)]
pub struct TapTarget {
    /// Where it is drawn.
    pub drawn: Rect,
    /// How far across a finger can land and still reach it: its drawn box and
    /// whatever it is reached from beyond each edge.
    pub reach: Size,
    /// The first text inside it, or `(a picture)`.
    pub says: String,
}

impl TapTarget {
    /// The least a target may be reached across on its longer side: Apple's 44
    /// points, the smaller of the two platforms' figures.
    pub const FINGER: f32 = 44.0;
    /// The least on the other side, where targets in a row share the space
    /// between them (WCAG 2.2, 2.5.8).
    pub const SHARED: f32 = 24.0;
    /// Or this much both ways, which is easier to hit than 44 by 24.
    pub const SQUARE: f32 = 36.0;

    /// Whether a finger can reliably press it.
    #[must_use]
    pub fn suits_a_finger(&self) -> bool {
        // Half a point of grace: the reach is measured in whole ones.
        let (w, h) = (self.reach.width + 0.5, self.reach.height + 0.5);
        w.min(h) >= Self::SQUARE || (w.max(h) >= Self::FINGER && w.min(h) >= Self::SHARED)
    }
}

/// How far out a press is tried from an edge.
const FAR: u16 = 30;

impl FrameDriver {
    /// Every tap target a person can see and press right now: not one behind a
    /// sheet, scrolled out of its viewport, or off the window.
    ///
    /// Presses the screen a few hundred times, so it is for tests and tools.
    #[must_use]
    pub fn tap_targets(&self) -> Vec<TapTarget> {
        let tree = self.renders();
        let Some(root) = tree.root() else {
            return Vec::new();
        };
        let window = Rect::from_origin_size(Offset::ZERO, self.size());
        let nodes = tree.describe_subtree(root, usize::MAX);
        let taps: HashSet<RenderId> = nodes
            .iter()
            .map(|(_, node)| node.id)
            .filter(|&id| tree.object(id).is_some_and(RenderObject::takes_taps))
            .collect();
        let pressed = |at: Offset| {
            self.hit_test_for(at, PointerDeviceKind::Touch)
                .entries()
                .iter()
                .map(|entry| entry.id)
                .find(|id| taps.contains(id))
        };

        let mut out = Vec::new();
        for (index, (depth, node)) in nodes.iter().enumerate() {
            if !taps.contains(&node.id) || node.size.width <= 0.0 || node.size.height <= 0.0 {
                continue;
            }
            let drawn = Rect::from_origin_size(tree.global_offset(node.id), node.size);
            let centre = Offset::new(
                (drawn.left + drawn.right) / 2.0,
                (drawn.top + drawn.bottom) / 2.0,
            );
            if !window.contains(centre) || pressed(centre) != Some(node.id) {
                continue;
            }
            let beyond = |from: Offset, dx: f32, dy: f32| -> f32 {
                (1..=FAR)
                    .map(f32::from)
                    .take_while(|n| {
                        let at = Offset::new(from.dx + dx * n, from.dy + dy * n);
                        window.contains(at) && pressed(at) == Some(node.id)
                    })
                    .last()
                    .unwrap_or(0.0)
            };
            let across = beyond(Offset::new(drawn.left, centre.dy), -1.0, 0.0)
                + beyond(Offset::new(drawn.right - 1.0, centre.dy), 1.0, 0.0);
            let down = beyond(Offset::new(centre.dx, drawn.top), 0.0, -1.0)
                + beyond(Offset::new(centre.dx, drawn.bottom - 1.0), 0.0, 1.0);
            out.push(TapTarget {
                drawn,
                reach: Size::new(drawn.width() + across, drawn.height() + down),
                says: nodes[index + 1..]
                    .iter()
                    .take_while(|(inner, _)| inner > depth)
                    .find_map(|(_, inner)| text_of(inner))
                    .unwrap_or_else(|| "(a picture)".to_owned()),
            });
        }
        out
    }
}

fn text_of(node: &NodeDescription) -> Option<String> {
    node.properties
        .iter()
        .find(|(key, _)| *key == "text")
        .map(|(_, text)| text.trim_matches('"').to_owned())
}
