//! A pinch, through the whole stack: a mounted tree, hit tested, with the two
//! fingers' events arriving as a platform sends them.
//!
//! `crates/vieww-gestures/tests/disambiguation.rs` feeds both fingers to one
//! recogniser and passes. In an application each finger's press used to make
//! recognisers of its own, so none of them ever heard of two fingers, and no
//! `on_scale_*` handler was ever called. This is the test that would have said so.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use vieww::foundation::{
    Color, DragDetails, LongPressDetails, Offset, PointerDeviceKind, PointerEvent, PointerId,
    ScaleDetails, Size, TapDetails,
};
use vieww::prelude::*;
use vieww::FrameDriver;

const ONE: PointerId = PointerId(1);
const TWO: PointerId = PointerId(2);

type Log = Rc<RefCell<Vec<String>>>;

/// A surface that wants everything a map does, writing down what it is told.
fn map(log: &Log) -> WidgetNode {
    let say = |what: &'static str| {
        let log = log.clone();
        move || log.borrow_mut().push(what.to_owned())
    };
    let (tap, start, end) = (say("tap"), say("drag start"), say("drag end"));
    let (hold, begin, finish) = (say("long press"), say("scale start"), say("scale end"));
    let updates = log.clone();
    GestureDetector::new()
        .on_tap(move |_: TapDetails| tap())
        .on_long_press(move |_: LongPressDetails| hold())
        .on_drag_start(move |_: DragDetails| start())
        .on_drag_end(move |_: DragDetails| end())
        .on_scale_start(move |_: ScaleDetails| begin())
        .on_scale_update(move |d: ScaleDetails| {
            updates.borrow_mut().push(format!("scale {:.2}", d.scale));
        })
        .on_scale_end(move |_: ScaleDetails| finish())
        .child(Container::new().color(Color::rgb(1, 2, 3)))
        .into()
}

struct Hand {
    driver: FrameDriver,
    now: Duration,
}

impl Hand {
    fn on(root: WidgetNode) -> Self {
        let mut driver = FrameDriver::new(Size::new(300.0, 300.0));
        driver.set_root(root);
        driver.draw_frame_at(Duration::ZERO);
        Self {
            driver,
            now: Duration::ZERO,
        }
    }
    fn send(&mut self, event: PointerEvent) {
        self.driver
            .handle_pointer(&event.with_kind(PointerDeviceKind::Touch));
        self.now += Duration::from_millis(16);
        self.driver.draw_frame_at(self.now);
    }
    fn down(&mut self, id: PointerId, x: f32) {
        self.send(PointerEvent::down(id, Offset::new(x, 150.0), self.now));
    }
    fn to(&mut self, id: PointerId, from: f32, x: f32) {
        let (from, to) = (Offset::new(from, 150.0), Offset::new(x, 150.0));
        self.send(PointerEvent::moved(id, from, to, self.now));
    }
    fn up(&mut self, id: PointerId, x: f32) {
        self.send(PointerEvent::up(id, Offset::new(x, 150.0), self.now));
    }
}

#[test]
fn two_fingers_are_a_pinch_and_nothing_else() {
    let log = Log::default();
    let mut hand = Hand::on(map(&log));
    hand.down(ONE, 100.0);
    hand.down(TWO, 200.0);
    hand.to(TWO, 200.0, 250.0);
    hand.to(ONE, 100.0, 50.0);
    hand.up(ONE, 50.0);
    // The finger left behind is not a new press: it neither taps nor drags.
    hand.to(TWO, 250.0, 150.0);
    hand.up(TWO, 150.0);
    assert_eq!(
        *log.borrow(),
        ["scale start", "scale 1.50", "scale 2.00", "scale end"]
    );
}

/// Fingers do not land together: the first has usually moved, and won a drag.
#[test]
fn a_second_finger_turns_a_drag_into_a_pinch() {
    let log = Log::default();
    let mut hand = Hand::on(map(&log));
    hand.down(ONE, 40.0);
    hand.to(ONE, 40.0, 100.0);
    hand.down(TWO, 200.0);
    hand.to(TWO, 200.0, 150.0);
    hand.up(TWO, 150.0);
    hand.up(ONE, 100.0);
    assert_eq!(
        *log.borrow(),
        [
            "drag start",
            "drag end",
            "scale start",
            "scale 0.50",
            "scale end"
        ]
    );
}

/// The same hand again, and then one finger: nothing is left over.
#[test]
fn a_pinch_leaves_nothing_behind() {
    let log = Log::default();
    let mut hand = Hand::on(map(&log));
    for _ in 0..2 {
        hand.down(ONE, 100.0);
        hand.down(TWO, 200.0);
        hand.to(TWO, 200.0, 250.0);
        hand.up(TWO, 250.0);
        hand.up(ONE, 100.0);
    }
    hand.down(ONE, 150.0);
    hand.up(ONE, 150.0);
    assert_eq!(
        *log.borrow(),
        [
            "scale start",
            "scale 1.50",
            "scale end",
            "scale start",
            "scale 1.50",
            "scale end",
            "tap"
        ]
    );
}

/// A finger on something else is not half of a pinch.
#[test]
fn fingers_on_two_things_are_two_gestures() {
    let (left, right) = (Log::default(), Log::default());
    let mut hand = Hand::on(
        Flex::row()
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .children(vec![
                SizedBox::width(150.0).child(map(&left)).into(),
                SizedBox::width(150.0).child(map(&right)).into(),
            ])
            .into(),
    );
    hand.down(ONE, 100.0);
    hand.down(TWO, 200.0);
    hand.to(TWO, 200.0, 260.0);
    hand.up(TWO, 260.0);
    hand.up(ONE, 100.0);
    assert_eq!(*left.borrow(), ["tap"]);
    assert_eq!(*right.borrow(), ["drag start", "drag end"]);
}
