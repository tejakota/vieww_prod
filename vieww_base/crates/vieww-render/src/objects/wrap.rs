//! The layout behind [`Wrap`](vieww_widget::Wrap): a row that continues on the
//! next line when it is full.

use vieww_foundation::{Axis, Constraints, Offset, Size, TextDirection};
use vieww_widget::{WrapAlignment, WrapCrossAlignment};

use crate::{Extremum, IntrinsicCtx, IntrinsicQuery, LayoutCtx, RenderObject};

/// A width within this of the limit still fits: the sum of several `f32`
/// widths is not the number the parent divided up.
const SLACK: f32 = 0.01;

/// Lays children out in lines — see [`Wrap`](vieww_widget::Wrap) for the rules.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderWrap {
    pub spacing: f32,
    pub run_spacing: f32,
    pub alignment: WrapAlignment,
    pub cross: WrapCrossAlignment,
    pub direction: TextDirection,
}

impl RenderWrap {
    #[must_use]
    pub const fn new(
        spacing: f32,
        run_spacing: f32,
        alignment: WrapAlignment,
        cross: WrapCrossAlignment,
        direction: TextDirection,
    ) -> Self {
        Self {
            spacing,
            run_spacing,
            alignment,
            cross,
            direction,
        }
    }
}

/// One line: which children are on it and how much room they took.
struct Run {
    first: usize,
    count: usize,
    width: f32,
    height: f32,
}

/// Break `widths` into lines no wider than `limit`. A child wider than the
/// limit gets a line of its own.
fn runs(sizes: &[Size], spacing: f32, limit: f32) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for (index, size) in sizes.iter().enumerate() {
        match out.last_mut() {
            Some(run) if run.width + spacing + size.width <= limit + SLACK => {
                run.count += 1;
                run.width += spacing + size.width;
                run.height = run.height.max(size.height);
            }
            _ => out.push(Run {
                first: index,
                count: 1,
                width: size.width,
                height: size.height,
            }),
        }
    }
    out
}

impl RenderObject for RenderWrap {
    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, constraints: Constraints) -> Size {
        let children = ctx.children_owned();
        if children.is_empty() {
            return constraints.smallest();
        }
        let limit = constraints.max_width;
        // Each child may be as wide as the whole line and no wider, so a
        // paragraph among the children wraps its own text rather than running
        // off the edge; and any height, because the wrap grows downward.
        let offered = Constraints::new(0.0, limit, 0.0, f32::INFINITY);
        let sizes: Vec<Size> = children
            .iter()
            .map(|&child| ctx.layout_child(child, offered))
            .collect();
        let lines = runs(&sizes, self.spacing, limit);

        let widest = lines.iter().map(|run| run.width).fold(0.0_f32, f32::max);
        // Pushing a line's ends apart needs the whole line to push against.
        let widest = if self.alignment == WrapAlignment::SpaceBetween && limit.is_finite() {
            limit
        } else {
            widest
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "a count of lines, far below f32's exact range"
        )]
        let tall = lines.iter().map(|run| run.height).sum::<f32>()
            + self.run_spacing * (lines.len().saturating_sub(1)) as f32;
        let size = constraints.constrain(Size::new(widest, tall));

        let mut top = 0.0;
        for run in &lines {
            let free = (size.width - run.width).max(0.0);
            let lead = match self.alignment {
                WrapAlignment::Start | WrapAlignment::SpaceBetween => 0.0,
                WrapAlignment::Center => free / 2.0,
                WrapAlignment::End => free,
            };
            // What a spread line adds between each pair of its children.
            #[expect(
                clippy::cast_precision_loss,
                reason = "a count of children on one line"
            )]
            let apart = if self.alignment == WrapAlignment::SpaceBetween && run.count > 1 {
                free / (run.count - 1) as f32
            } else {
                0.0
            };
            // The distance from the reading edge to this child's near side.
            let mut along = lead;
            for index in run.first..run.first + run.count {
                let child = sizes[index];
                let x = match self.direction {
                    TextDirection::Ltr => along,
                    TextDirection::Rtl => size.width - along - child.width,
                };
                let y = top
                    + match self.cross {
                        WrapCrossAlignment::Start => 0.0,
                        WrapCrossAlignment::Center => (run.height - child.height) / 2.0,
                        WrapCrossAlignment::End => run.height - child.height,
                    };
                ctx.place_child(children[index], Offset::new(x, y));
                along += child.width + self.spacing + apart;
            }
            top += run.height + self.run_spacing;
        }
        size
    }

    fn intrinsic(&self, ctx: &mut IntrinsicCtx<'_>, query: IntrinsicQuery) -> Option<f32> {
        let children = ctx.children_owned();
        if children.is_empty() {
            return Some(0.0);
        }
        match query.axis {
            Axis::Horizontal => {
                let mut widths = Vec::with_capacity(children.len());
                for &child in &children {
                    widths.push(ctx.child_intrinsic(
                        child,
                        IntrinsicQuery {
                            cross: None,
                            ..query
                        },
                    )?);
                }
                Some(match query.extremum {
                    // One child to a line is the narrowest it can be.
                    Extremum::Min => widths.into_iter().fold(0.0, f32::max),
                    // All on one line is the widest it would like to be.
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "a count of children, far below f32's exact range"
                    )]
                    Extremum::Max => {
                        widths.iter().sum::<f32>() + self.spacing * (widths.len() - 1) as f32
                    }
                })
            }
            Axis::Vertical => {
                // The height depends on where the lines break, which depends
                // on the width: lay the lines out on paper at the width given.
                let limit = query.cross.unwrap_or(f32::INFINITY);
                let mut sizes = Vec::with_capacity(children.len());
                for &child in &children {
                    let width = ctx
                        .child_intrinsic(child, IntrinsicQuery::max_width())?
                        .min(limit);
                    let height = ctx.child_intrinsic(
                        child,
                        IntrinsicQuery {
                            cross: Some(width),
                            ..query
                        },
                    )?;
                    sizes.push(Size::new(width, height));
                }
                let lines = runs(&sizes, self.spacing, limit);
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a count of lines, far below f32's exact range"
                )]
                let gaps = self.run_spacing * (lines.len().saturating_sub(1)) as f32;
                Some(lines.iter().map(|run| run.height).sum::<f32>() + gaps)
            }
        }
    }

    fn layout_differs(&self, new: &dyn RenderObject) -> bool {
        crate::layout_differs_by_eq(self, new)
    }

    fn debug_name(&self) -> &'static str {
        "RenderWrap"
    }
}

#[cfg(test)]
mod tests {
    use vieww_foundation::Alignment;
    use vieww_foundation::{Color, Rect};
    use vieww_widget::CrossAxisAlignment;
    use vieww_widget::{
        children, Align, ColoredBox, Directionality, Flex, SizedBox, WidgetNode, Wrap,
    };

    use super::*;
    use crate::FrameDriver;

    const A: Color = Color::rgb(200, 10, 10);
    const B: Color = Color::rgb(10, 200, 10);
    const C: Color = Color::rgb(10, 10, 200);

    fn drawn(surface: Size, root: impl Into<WidgetNode>) -> FrameDriver {
        crate::overflow::forget_reported();
        let mut driver = FrameDriver::new(surface);
        driver.set_root(root);
        driver.draw_frame();
        driver
    }

    fn rect_of(driver: &FrameDriver, color: Color) -> Rect {
        driver
            .scene()
            .fills()
            .into_iter()
            .find(|(_, paint)| paint.color == color)
            .map(|(rect, _)| rect)
            .expect("the box is painted")
    }

    fn block(width: f32, height: f32, color: Color) -> WidgetNode {
        SizedBox::from_size(Size::new(width, height))
            .child(ColoredBox::new(color))
            .into()
    }

    fn ltwh(left: f32, top: f32, width: f32, height: f32) -> Rect {
        Rect::new(left, top, left + width, top + height)
    }

    /// The wrap at the top left of the surface, as wide as its content.
    fn top_left(wrap: Wrap) -> WidgetNode {
        Align::new(Alignment::TOP_LEFT).child(wrap).into()
    }

    #[test]
    fn children_that_fit_share_one_line() {
        let driver = drawn(
            Size::new(300.0, 200.0),
            top_left(Wrap::new().spacing(10.0).children(children![
                block(80.0, 20.0, A),
                block(80.0, 20.0, B),
                block(80.0, 20.0, C),
            ])),
        );
        assert_eq!(rect_of(&driver, A), ltwh(0.0, 0.0, 80.0, 20.0));
        assert_eq!(rect_of(&driver, B), ltwh(90.0, 0.0, 80.0, 20.0));
        assert_eq!(rect_of(&driver, C), ltwh(180.0, 0.0, 80.0, 20.0));
        assert_eq!(crate::overflow::reported(), 0);
    }

    #[test]
    fn a_child_that_does_not_fit_starts_the_next_line() {
        // 80 + 10 + 80 = 170 fits in 200; a third 80 does not.
        let driver = drawn(
            Size::new(200.0, 200.0),
            top_left(
                Wrap::new()
                    .spacing(10.0)
                    .run_spacing(6.0)
                    .children(children![
                        block(80.0, 20.0, A),
                        block(80.0, 30.0, B),
                        block(80.0, 20.0, C),
                    ]),
            ),
        );
        // The first line is as tall as its tallest child, and a shorter child
        // is centred on it.
        assert_eq!(rect_of(&driver, A), ltwh(0.0, 5.0, 80.0, 20.0));
        assert_eq!(rect_of(&driver, B), ltwh(90.0, 0.0, 80.0, 30.0));
        assert_eq!(rect_of(&driver, C), ltwh(0.0, 36.0, 80.0, 20.0));
        assert_eq!(
            crate::overflow::reported(),
            0,
            "nothing overflows: it wrapped"
        );
    }

    #[test]
    fn an_exact_fit_stays_on_the_line() {
        let driver = drawn(
            Size::new(170.0, 100.0),
            top_left(
                Wrap::new()
                    .spacing(10.0)
                    .children(children![block(80.0, 20.0, A), block(80.0, 20.0, B),]),
            ),
        );
        assert_eq!(rect_of(&driver, B).top, 0.0);
    }

    #[test]
    fn a_child_wider_than_the_line_is_held_to_it() {
        // A child with no width of its own, asked to be as wide as it likes,
        // is offered the line and no more.
        let wide: WidgetNode = SizedBox::height(20.0).child(ColoredBox::new(B)).into();
        let driver = drawn(
            Size::new(120.0, 100.0),
            top_left(
                Wrap::new()
                    .spacing(10.0)
                    .children(children![block(50.0, 10.0, A), wide]),
            ),
        );
        let wide = rect_of(&driver, B);
        assert!(wide.width() <= 120.0, "no wider than the wrap: {wide:?}");
        assert_eq!(crate::overflow::reported(), 0);
    }

    #[test]
    fn a_spread_line_pushes_its_ends_apart_and_drops_the_last_when_cramped() {
        // A title and its buttons, with room: one at each end.
        let driver = drawn(
            Size::new(300.0, 100.0),
            top_left(
                Wrap::new()
                    .spacing(10.0)
                    .run_spacing(6.0)
                    .alignment(WrapAlignment::SpaceBetween)
                    .children(children![block(120.0, 20.0, A), block(80.0, 20.0, B)]),
            ),
        );
        assert_eq!(rect_of(&driver, A).left, 0.0);
        assert_eq!(rect_of(&driver, B).right, 300.0, "against the far edge");
        assert_eq!(rect_of(&driver, B).top, 0.0, "on the same line");

        // Cramped: the buttons go under the title, at the reading edge.
        let driver = drawn(
            Size::new(180.0, 100.0),
            top_left(
                Wrap::new()
                    .spacing(10.0)
                    .run_spacing(6.0)
                    .alignment(WrapAlignment::SpaceBetween)
                    .children(children![block(120.0, 20.0, A), block(80.0, 20.0, B)]),
            ),
        );
        let (title, buttons) = (rect_of(&driver, A), rect_of(&driver, B));
        assert_eq!((title.left, title.top), (0.0, 0.0));
        assert_eq!((buttons.left, buttons.top), (0.0, 26.0));
        assert_eq!(crate::overflow::reported(), 0);

        // Three on a line share the room between them equally.
        let driver = drawn(
            Size::new(300.0, 100.0),
            top_left(
                Wrap::new()
                    .alignment(WrapAlignment::SpaceBetween)
                    .children(children![
                        block(60.0, 20.0, A),
                        block(60.0, 20.0, B),
                        block(60.0, 20.0, C),
                    ]),
            ),
        );
        assert_eq!(rect_of(&driver, B).left, 120.0, "in the middle");
        assert_eq!(rect_of(&driver, C).right, 300.0);
    }

    #[test]
    fn stretched_it_takes_the_width_and_lines_can_be_centred_or_ended() {
        for (alignment, left) in [
            (WrapAlignment::Start, 0.0),
            (WrapAlignment::Center, 110.0),
            (WrapAlignment::End, 220.0),
        ] {
            let driver = drawn(
                Size::new(300.0, 100.0),
                Flex::column()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .children(children![Wrap::new()
                        .alignment(alignment)
                        .children(children![block(80.0, 20.0, A)])]),
            );
            assert_eq!(rect_of(&driver, A).left, left, "{alignment:?}");
        }
    }

    #[test]
    fn right_to_left_fills_from_the_right() {
        let driver = drawn(
            Size::new(200.0, 100.0),
            Directionality::new(TextDirection::Rtl).child(
                Flex::column()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .children(children![Wrap::new().spacing(10.0).children(children![
                        block(80.0, 20.0, A),
                        block(80.0, 20.0, B),
                        block(80.0, 20.0, C),
                    ])]),
            ),
        );
        assert_eq!(rect_of(&driver, A).left, 120.0);
        assert_eq!(rect_of(&driver, B).left, 30.0);
        // The second line starts from the right again.
        assert_eq!(rect_of(&driver, C), ltwh(120.0, 20.0, 80.0, 20.0));
    }

    #[test]
    fn it_is_as_tall_as_its_lines_so_what_follows_moves_down() {
        let below = Color::rgb(90, 90, 90);
        let driver = drawn(
            Size::new(100.0, 200.0),
            Flex::column()
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .children(children![
                    Wrap::new().run_spacing(4.0).children(children![
                        block(60.0, 20.0, A),
                        block(60.0, 20.0, B),
                        block(60.0, 20.0, C),
                    ]),
                    block(100.0, 10.0, below),
                ]),
        );
        // Three lines of 20 and two gaps of 4.
        assert_eq!(rect_of(&driver, below).top, 68.0);
    }

    #[test]
    fn breaking_lines_on_paper() {
        let sizes = [
            Size::new(50.0, 10.0),
            Size::new(50.0, 12.0),
            Size::new(50.0, 10.0),
            Size::new(300.0, 8.0),
        ];
        let lines = runs(&sizes, 10.0, 120.0);
        assert_eq!(lines.len(), 3);
        assert_eq!((lines[0].first, lines[0].count), (0, 2));
        assert_eq!(lines[0].width, 110.0);
        assert_eq!(lines[0].height, 12.0);
        assert_eq!((lines[1].first, lines[1].count), (2, 1));
        assert_eq!((lines[2].first, lines[2].count), (3, 1), "too wide: alone");
    }
}
