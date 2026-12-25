//! A row that continues on the next line when it is full.

use vieww_foundation::Key;

use crate::{widget_node_from, Widget, WidgetKind, WidgetNode};

/// Where each line of a [`Wrap`] sits in the width it was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WrapAlignment {
    /// Against the edge the interface reads from: the left, or the right in a
    /// right-to-left locale.
    #[default]
    Start,
    /// In the middle.
    Center,
    /// Against the edge the interface reads toward.
    End,
    /// The first child of a line against the edge the interface reads from
    /// and the last against the far one, with the room between them shared
    /// out. A line with one child sits at the reading edge.
    ///
    /// What a title with its buttons wants: side by side and pushed apart
    /// where there is room, the buttons on a line of their own where there
    /// is not. The wrap takes the whole width it is offered.
    SpaceBetween,
}

/// Where a child shorter than its line sits within that line's height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WrapCrossAlignment {
    /// At the top of the line.
    Start,
    /// Centred on the line: a label beside a taller button lines up with it.
    #[default]
    Center,
    /// At the bottom of the line.
    End,
}

/// Children laid out in a row that **continues on the next line when it is
/// full**.
///
/// # Why this exists
///
/// A `Flex::row` has one answer to a row that does not fit: it overflows, and
/// the debug stripes say so. That is the right answer for a toolbar and the
/// wrong one for a sentence with two buttons after it, or a strip of chips —
/// content whose *order* matters and whose *line count* does not. Without
/// this an app either chose a window size below which it stopped fitting, or
/// wrote `if narrow { column } else { row }` by hand at every such row, with
/// a threshold guessed per row. `Wrap` asks the layout instead: it knows the
/// width it was given and the widths its children took.
///
/// # How it lays out
///
/// Each child is offered up to the full width and takes the size it wants.
/// Children fill a line left to right (right to left in an RTL locale) with
/// [`spacing`](Self::spacing) between them; a child that does not fit starts
/// the next line, [`run_spacing`](Self::run_spacing) below. A line is as tall
/// as its tallest child. A child wider than the whole width gets a line to
/// itself and is laid out at that width, so text inside it wraps rather than
/// overflowing.
///
/// The wrap is as wide as it is told to be when its parent says (a stretched
/// column child), and otherwise as wide as its widest line.
///
/// ```ignore
/// Wrap::new().spacing(12.0).run_spacing(8.0).children(children![
///     Text::new("When a model has no key:"),
///     button("Ask me"),
///     button("Skip it"),
/// ])
/// ```
#[derive(Debug, Clone)]
pub struct Wrap {
    spacing: f32,
    run_spacing: f32,
    alignment: WrapAlignment,
    cross: WrapCrossAlignment,
    children: Vec<WidgetNode>,
    key: Option<Key>,
}

impl Wrap {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            spacing: 0.0,
            run_spacing: 0.0,
            alignment: WrapAlignment::Start,
            cross: WrapCrossAlignment::Center,
            children: Vec::new(),
            key: None,
        }
    }

    /// The gap between neighbours on one line.
    #[must_use]
    pub const fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    /// The gap between one line and the next.
    #[must_use]
    pub const fn run_spacing(mut self, spacing: f32) -> Self {
        self.run_spacing = spacing;
        self
    }

    /// Where each line sits in the width.
    #[must_use]
    pub const fn alignment(mut self, alignment: WrapAlignment) -> Self {
        self.alignment = alignment;
        self
    }

    /// Where a short child sits in a taller line.
    #[must_use]
    pub const fn cross_alignment(mut self, cross: WrapCrossAlignment) -> Self {
        self.cross = cross;
        self
    }

    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = WidgetNode>) -> Self {
        self.children = children.into_iter().collect();
        self
    }

    #[must_use]
    pub fn push(mut self, child: impl Into<WidgetNode>) -> Self {
        self.children.push(child.into());
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }

    #[must_use]
    pub const fn child_spacing(&self) -> f32 {
        self.spacing
    }

    #[must_use]
    pub const fn line_spacing(&self) -> f32 {
        self.run_spacing
    }

    #[must_use]
    pub const fn line_alignment(&self) -> WrapAlignment {
        self.alignment
    }

    #[must_use]
    pub const fn line_cross_alignment(&self) -> WrapCrossAlignment {
        self.cross
    }
}

impl Default for Wrap {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for Wrap {
    fn debug_name(&self) -> &'static str {
        "Wrap"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::RenderMultiChild(&self.children)
    }

    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn debug_properties(&self) -> Vec<(&'static str, String)> {
        let mut props = Vec::new();
        if self.spacing != 0.0 {
            props.push(("spacing", self.spacing.to_string()));
        }
        if self.run_spacing != 0.0 {
            props.push(("runSpacing", self.run_spacing.to_string()));
        }
        if self.alignment != WrapAlignment::default() {
            props.push(("alignment", format!("{:?}", self.alignment)));
        }
        props
    }
}

widget_node_from!(Wrap);
