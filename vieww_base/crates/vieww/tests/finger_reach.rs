//! A finger that lands beside a small control still presses it — on a real
//! screen, where there is always something painted behind the control.
//!
//! `touch_targets.rs` checks the reach a control *has*. This checks that a
//! press gets it, over an opaque page, which is where it used to be lost.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use vieww::foundation::{Offset, PointerDeviceKind, PointerEvent, PointerId, Size};
use vieww::prelude::*;
use vieww::FrameDriver;

const PAGE: Color = Color::rgb(240, 240, 240);

/// A 20-point control at (`left`, `top`) that counts into `hits`.
fn small(left: f32, top: f32, hits: &Rc<Cell<u32>>) -> WidgetNode {
    let hits = Rc::clone(hits);
    Positioned::new()
        .left(left)
        .top(top)
        .child(
            GestureDetector::new()
                .on_tap(move |_| hits.set(hits.get() + 1))
                .child(
                    Container::new()
                        .width(20.0)
                        .height(20.0)
                        .color(Color::rgb(30, 90, 200)),
                ),
        )
        .into()
}

fn page(layers: Vec<WidgetNode>) -> FrameDriver {
    let mut driver = FrameDriver::new(Size::new(400.0, 300.0));
    let mut all: Vec<WidgetNode> = vec![Container::new()
        .width(400.0)
        .height(300.0)
        .color(PAGE)
        .into()];
    all.extend(layers);
    driver.set_root(Stack::new().children(all));
    driver.draw_frame_at(Duration::from_millis(16));
    driver
}

fn press(driver: &mut FrameDriver, x: f32, y: f32, kind: PointerDeviceKind) {
    let at = Offset::new(x, y);
    let id = PointerId(1);
    let ms = Duration::from_millis;
    driver.handle_pointer(&PointerEvent::down(id, at, ms(100)).with_kind(kind));
    driver.handle_pointer(&PointerEvent::up(id, at, ms(150)).with_kind(kind));
    driver.draw_frame_at(ms(200));
}

#[test]
fn a_finger_beside_a_control_presses_it_and_a_mouse_does_not() {
    let hits = Rc::new(Cell::new(0));
    let mut driver = page(vec![small(100.0, 100.0, &hits)]);
    // Ten points below its picture, on the page.
    press(&mut driver, 110.0, 130.0, PointerDeviceKind::Mouse);
    assert_eq!(hits.get(), 0, "a mouse presses what it points at");
    press(&mut driver, 110.0, 130.0, PointerDeviceKind::Touch);
    assert_eq!(hits.get(), 1, "a finger within reach presses it");
    press(&mut driver, 110.0, 160.0, PointerDeviceKind::Touch);
    assert_eq!(hits.get(), 1, "and one well away from it does not");
}

#[test]
fn two_neighbours_share_the_space_between_them() {
    let (left, right) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let mut driver = page(vec![
        small(100.0, 100.0, &left),
        small(140.0, 100.0, &right),
    ]);
    press(&mut driver, 126.0, 110.0, PointerDeviceKind::Touch);
    assert_eq!((left.get(), right.get()), (1, 0));
    press(&mut driver, 134.0, 110.0, PointerDeviceKind::Touch);
    assert_eq!((left.get(), right.get()), (1, 1));
}

#[test]
fn a_press_on_what_covers_a_control_never_reaches_through() {
    let hits = Rc::new(Cell::new(0));
    // A menu whose right edge ends just short of the control.
    let menu = Positioned::new()
        .left(20.0)
        .top(60.0)
        .child(Container::new().width(76.0).height(120.0).color(PAGE))
        .into();
    let mut driver = page(vec![small(100.0, 100.0, &hits), menu]);
    press(&mut driver, 92.0, 110.0, PointerDeviceKind::Touch);
    assert_eq!(hits.get(), 0, "the finger was on the menu");
}

#[test]
fn a_cross_on_a_tappable_card_keeps_its_reach_and_the_card_keeps_the_rest() {
    let (cross, card) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let counted = Rc::clone(&card);
    let surface = Positioned::new()
        .left(50.0)
        .top(50.0)
        .child(
            GestureDetector::new()
                .on_tap(move |_| counted.set(counted.get() + 1))
                .child(
                    Container::new()
                        .width(240.0)
                        .height(120.0)
                        .color(Color::rgb(255, 255, 255))
                        .child(Stack::new().children(vec![small(200.0, 20.0, &cross)])),
                ),
        )
        .into();
    let mut driver = page(vec![surface]);
    press(&mut driver, 260.0, 99.0, PointerDeviceKind::Touch);
    assert_eq!((cross.get(), card.get()), (1, 0), "just under the cross");
    press(&mut driver, 100.0, 120.0, PointerDeviceKind::Touch);
    assert_eq!((cross.get(), card.get()), (1, 1), "the rest of the card");
    press(&mut driver, 260.0, 99.0, PointerDeviceKind::Mouse);
    assert_eq!((cross.get(), card.get()), (1, 2), "a mouse is exact");
}
