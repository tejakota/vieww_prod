//! A reveal whose open size changes, through a real frame driver (UX-04).

use std::time::Duration;

use vieww_foundation::{Accessibility, Color, Size};
use vieww_render::FrameDriver;
use vieww_ui_kit::layer::{Edge, Reveal};
use vieww_widget::prelude::*;

/// A row with a pane of `width` revealed from its right wall, whose content
/// is exactly as wide as the pane.
fn row(width: f32) -> WidgetNode {
    Flex::row()
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .children(children![
            Flexible::expanded(1).child(ColoredBox::new(Color::rgb(10, 10, 10))),
            Reveal::new(
                true,
                width,
                Flex::row().children(children![
                    SizedBox::width(6.0),
                    SizedBox::width(width - 6.0).child(ColoredBox::new(Color::rgb(40, 40, 40))),
                ]),
            )
            .from(Edge::End)
            .key("pane"),
        ])
        .into()
}

/// A pane resized while open is laid out at its new size in the same frame:
/// its content is never given the old width for a frame (which would lay a
/// wider pane out into room it does not have, and report it).
#[test]
fn an_open_pane_given_a_new_size_is_that_size_in_the_same_frame() {
    for reduce in [false, true] {
        let mut driver = FrameDriver::new(Size::new(960.0, 600.0));
        driver.set_accessibility(Accessibility {
            reduce_motion: reduce,
            ..Accessibility::default()
        });
        driver.set_root(row(422.0));
        let mut t = 0;
        for _ in 0..60 {
            t += 16;
            driver.draw_frame_at(Duration::from_millis(t));
        }
        vieww_render::overflow::forget_reported();
        for width in [468.0, 300.0, 520.0] {
            driver.set_root(row(width));
            t += 16;
            driver.draw_frame_at(Duration::from_millis(t));
            assert_eq!(
                vieww_render::overflow::reported(),
                0,
                "reduce {reduce}: a pane resized to {width} overflowed in the frame it changed"
            );
        }
    }
}
