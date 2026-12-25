//! The pointer's approach, through a real frame driver (UX-05).
//!
//! `near`'s own tests pin the state machine. These pin the loop it lives in:
//! the driver hears the pointer, the zone is told, the element rebuilds, the
//! child is painted and measured, and a frame with nothing near costs
//! nothing.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use vieww_foundation::{Accessibility, Color, EdgeInsets, Offset, QualityProfile, Size};
use vieww_render::FrameDriver;
use vieww_ui_kit::near::{Near, Spotlight};
use vieww_widget::prelude::*;
use vieww_widget::Proximity;

const WINDOW: Size = Size::new(400.0, 300.0);

type Seen = Rc<RefCell<Vec<Proximity>>>;

/// A 100×40 box whose top-left corner is at `corner`, told how near the
/// pointer is from 40 px out.
fn near_box(corner: Offset, seen: &Seen) -> WidgetNode {
    let seen = Rc::clone(seen);
    Align::new(Alignment::TOP_LEFT)
        .child(
            Padding::new(EdgeInsets::only(corner.dx, corner.dy, 0.0, 0.0)).child(Near::new(
                40.0,
                move |near| {
                    seen.borrow_mut().push(near);
                    SizedBox::from_size(Size::new(100.0, 40.0))
                        .child(ColoredBox::new(Color::rgba(40, 40, 40, 255)))
                        .into()
                },
            )),
        )
        .into()
}

/// Draw 60 Hz frames from `*t` until nothing is owed. Returns how many.
fn settle(driver: &mut FrameDriver, t: &mut u64) -> usize {
    let mut frames = 0;
    loop {
        *t += 16;
        driver.draw_frame_at(Duration::from_millis(*t));
        frames += 1;
        if !driver.is_animating() || frames >= 240 {
            return frames;
        }
    }
}

fn mounted(corner: Offset) -> (FrameDriver, Seen, u64) {
    let seen: Seen = Rc::default();
    let mut driver = FrameDriver::new(WINDOW);
    driver.set_root(near_box(corner, &seen));
    let mut t = 0;
    settle(&mut driver, &mut t);
    (driver, seen, t)
}

#[test]
fn the_child_is_rebuilt_as_the_pointer_approaches_and_not_otherwise() {
    let (mut driver, seen, mut t) = mounted(Offset::new(100.0, 100.0));
    assert_eq!(driver.pointer_sense().zones(), 1);
    assert_eq!(*seen.borrow().last().unwrap(), Proximity::default());
    let built = seen.borrow().len();

    // Across the far side of the window: nobody is told, nothing is built.
    for x in 0..20 {
        assert!(!driver.handle_hover(Some(Offset::new(300.0 + x as f32, 250.0))));
    }
    assert!(!driver.is_animating());
    settle(&mut driver, &mut t);
    assert_eq!(seen.borrow().len(), built, "a far pointer costs no build");

    // 20 px left of the box: half way in, on the very next frame.
    assert!(driver.handle_hover(Some(Offset::new(80.0, 120.0))));
    assert!(driver.is_animating(), "a frame is owed");
    assert_eq!(settle(&mut driver, &mut t), 1, "and one frame pays it");
    let near = *seen.borrow().last().unwrap();
    assert!((near.nearness - 0.5).abs() < 1e-5, "{near:?}");
    assert_eq!(near.at, Some(Offset::new(-20.0, 20.0)));
    assert!(!near.inside);

    // Onto it.
    assert!(driver.handle_hover(Some(Offset::new(150.0, 120.0))));
    settle(&mut driver, &mut t);
    let near = *seen.borrow().last().unwrap();
    assert_eq!(near.nearness, 1.0);
    assert!(near.inside);

    // Out of the window: it fades over several frames, then rests at nothing.
    assert!(driver.handle_hover(None));
    let frames = settle(&mut driver, &mut t);
    assert!(frames > 6, "a fade, not a cut: {frames} frames");
    assert_eq!(*seen.borrow().last().unwrap(), Proximity::default());
    let fading: Vec<f32> = seen
        .borrow()
        .iter()
        .rev()
        .take(frames)
        .map(|n| n.nearness)
        .collect();
    assert!(
        fading.windows(2).all(|w| w[0] <= w[1]),
        "and it only fades: {fading:?}"
    );
    assert!(!driver.is_animating(), "at rest it costs no frames");
}

#[test]
fn content_that_moves_under_a_still_pointer_is_noticed() {
    let (mut driver, seen, mut t) = mounted(Offset::new(100.0, 100.0));
    driver.handle_hover(Some(Offset::new(150.0, 220.0)));
    settle(&mut driver, &mut t);
    assert_eq!(
        seen.borrow().last().unwrap().nearness,
        0.0,
        "80 px below it"
    );

    // The box moves under the pointer (a list scrolling, a pane opening).
    driver.set_root(near_box(Offset::new(100.0, 200.0), &seen));
    settle(&mut driver, &mut t);
    let near = *seen.borrow().last().unwrap();
    assert!(
        near.inside,
        "the pointer did not move; the box did: {near:?}"
    );
    assert_eq!(driver.pointer_sense().zones(), 1, "still one zone");
}

#[test]
fn a_widget_that_leaves_the_tree_stops_watching() {
    let (mut driver, _seen, mut t) = mounted(Offset::new(100.0, 100.0));
    assert_eq!(driver.pointer_sense().zones(), 1);
    driver.set_root(SizedBox::shrink());
    settle(&mut driver, &mut t);
    assert_eq!(driver.pointer_sense().zones(), 0);
    assert!(!driver.handle_hover(Some(Offset::new(150.0, 120.0))));
}

#[test]
fn reduced_motion_lets_go_in_one_frame() {
    let (mut driver, seen, mut t) = mounted(Offset::new(100.0, 100.0));
    driver.set_accessibility(Accessibility {
        reduce_motion: true,
        ..Accessibility::default()
    });
    settle(&mut driver, &mut t);
    driver.handle_hover(Some(Offset::new(150.0, 120.0)));
    settle(&mut driver, &mut t);
    assert!(seen.borrow().last().unwrap().inside);
    driver.handle_hover(None);
    assert_eq!(settle(&mut driver, &mut t), 1);
    assert_eq!(*seen.borrow().last().unwrap(), Proximity::default());
}

/// The tree's shape: its debug form without the build counters.
fn shape(driver: &mut FrameDriver) -> String {
    driver
        .elements()
        .debug_tree()
        .lines()
        .map(|line| line.split(" builds=").next().unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n")
}

fn lit(quality: QualityProfile) -> (FrameDriver, u64) {
    let mut driver = FrameDriver::new(WINDOW);
    driver.set_quality(quality);
    driver.set_root(
        Align::new(Alignment::TOP_LEFT).child(
            Padding::new(EdgeInsets::only(100.0, 100.0, 0.0, 0.0)).child(
                Spotlight::new(
                    SizedBox::from_size(Size::new(200.0, 120.0))
                        .child(ColoredBox::new(Color::rgba(30, 30, 30, 255))),
                )
                .radius(60.0),
            ),
        ),
    );
    let mut t = 0;
    settle(&mut driver, &mut t);
    (driver, t)
}

#[test]
fn a_spotlight_is_its_child_where_the_device_has_no_soft_effects() {
    let (mut driver, mut t) = lit(QualityProfile::HIGH.without_effects());
    assert_eq!(driver.pointer_sense().zones(), 0, "nothing watches");
    assert!(!driver.handle_hover(Some(Offset::new(200.0, 160.0))));
    settle(&mut driver, &mut t);
    assert!(!driver.elements().debug_tree().contains("Near"));
}

#[test]
fn a_spotlight_lights_under_the_pointer_and_goes_out_after_it() {
    let (mut driver, mut t) = lit(QualityProfile::HIGH);
    assert_eq!(driver.pointer_sense().zones(), 1);
    let dark = shape(&mut driver);
    assert!(
        !dark.contains("IgnorePointer"),
        "unlit, there is no light layer"
    );

    assert!(driver.handle_hover(Some(Offset::new(200.0, 160.0))));
    settle(&mut driver, &mut t);
    let lit = shape(&mut driver);
    assert!(
        lit.contains("IgnorePointer"),
        "the light takes no input:\n{lit}"
    );
    assert!(lit.contains("Clip"), "and is clipped to the child");

    driver.handle_hover(None);
    settle(&mut driver, &mut t);
    assert_eq!(shape(&mut driver), dark, "out, it is as it was");
    assert!(!driver.is_animating());
}
