//! A pop that is given its content, through a real frame driver (UX-04).
//!
//! `layer`'s own tests pin the state machine. This pins what an app sees: a
//! menu built from "which row was clicked" stays on screen, as it last was,
//! for the frames in which it leaves — and takes no input while it does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use vieww_foundation::{Accessibility, Color, Offset, Size};
use vieww_render::FrameDriver;
use vieww_ui_kit::layer::{Pop, Present};
use vieww_widget::prelude::*;
use vieww_widget::{widget_node_from, GestureDetector};

const WINDOW: Size = Size::new(400.0, 300.0);

/// A card that says which row it is for, and records what it was told about
/// arriving.
#[derive(Debug, Clone)]
struct Card {
    row: u32,
    seen: Rc<RefCell<Vec<(u32, Present)>>>,
    taps: Rc<Cell<u32>>,
}

impl Widget for Card {
    fn debug_name(&self) -> &'static str {
        "Card"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let present = Present::of(ctx);
        self.seen.borrow_mut().push((self.row, present));
        let taps = Rc::clone(&self.taps);
        let card = GestureDetector::new()
            .on_tap(move |_| taps.set(taps.get() + 1))
            .child(
                SizedBox::from_size(Size::new(200.0, 100.0))
                    .child(ColoredBox::new(present.tint(Color::rgba(20, 20, 20, 255)))),
            );
        present.arrive(ctx, Offset::new(0.0, -12.0), card)
    }
}

widget_node_from!(Card);

struct Rig {
    driver: FrameDriver,
    seen: Rc<RefCell<Vec<(u32, Present)>>>,
    taps: Rc<Cell<u32>>,
    t: u64,
}

impl Rig {
    fn new() -> Self {
        let mut rig = Self {
            driver: FrameDriver::new(WINDOW),
            seen: Rc::default(),
            taps: Rc::default(),
            t: 0,
        };
        rig.show(None);
        rig
    }

    /// The app's state changed: the card is for `row`, or there is none.
    fn show(&mut self, row: Option<u32>) {
        let content = row.map(|row| {
            WidgetNode::from(Card {
                row,
                seen: Rc::clone(&self.seen),
                taps: Rc::clone(&self.taps),
            })
        });
        self.driver
            .set_root(Align::new(Alignment::TOP_LEFT).child(Pop::showing(content).plain()));
    }

    fn frame(&mut self) {
        self.t += 16;
        self.driver.draw_frame_at(Duration::from_millis(self.t));
    }

    fn settle(&mut self) -> usize {
        let mut frames = 0;
        loop {
            self.frame();
            frames += 1;
            if !self.driver.is_animating() || frames >= 240 {
                return frames;
            }
        }
    }

    fn tap(&mut self, at: Offset) {
        use vieww_foundation::{PointerEvent, PointerId};
        let now = Duration::from_millis(self.t);
        let id = PointerId(1);
        self.driver.handle_pointer(&PointerEvent::down(id, at, now));
        self.driver
            .handle_pointer(&PointerEvent::up(id, at, now + Duration::from_millis(40)));
        self.frame();
    }
}

#[test]
fn what_it_last_showed_stays_while_it_leaves_and_takes_no_input() {
    let mut rig = Rig::new();
    assert!(rig.seen.borrow().is_empty(), "closed: nothing is built");

    rig.show(Some(7));
    let arriving = rig.settle();
    assert!(arriving > 4, "it eases in: {arriving} frames");
    let seen = rig.seen.borrow().clone();
    assert!(seen.iter().all(|(row, _)| *row == 7));
    assert!(seen.first().unwrap().1.t < 0.5, "from away");
    assert_eq!(seen.last().unwrap().1, Present::HERE, "to its place");
    assert!(
        seen.windows(2).all(|w| w[0].1.t <= w[1].1.t + 1e-4),
        "without going back"
    );

    rig.tap(Offset::new(100.0, 50.0));
    assert_eq!(rig.taps.get(), 1, "open, it is pressed");

    // The app clears its state: there is no row to build a card from.
    rig.seen.borrow_mut().clear();
    rig.show(None);
    rig.frame();
    rig.frame();
    let leaving = rig.seen.borrow().clone();
    assert!(!leaving.is_empty(), "it is still being drawn");
    assert!(
        leaving.iter().all(|(row, p)| *row == 7 && p.leaving),
        "as the card it was, on its way out: {leaving:?}"
    );
    rig.tap(Offset::new(100.0, 50.0));
    assert_eq!(rig.taps.get(), 1, "leaving, it takes no input");

    rig.settle();
    let last = rig.seen.borrow().last().unwrap().1;
    assert!(
        last.t < 0.2,
        "it faded most of the way before going: {last:?}"
    );
    assert!(
        !rig.driver.elements().debug_tree().contains("Card"),
        "and then it is out of the tree"
    );
    assert!(!rig.driver.is_animating(), "gone, it costs no frames");
}

#[test]
fn a_different_card_while_open_replaces_the_one_kept() {
    let mut rig = Rig::new();
    rig.show(Some(1));
    rig.settle();
    rig.show(Some(2));
    rig.settle();
    rig.seen.borrow_mut().clear();
    rig.show(None);
    rig.frame();
    rig.frame();
    assert!(rig.seen.borrow().iter().all(|(row, _)| *row == 2));
}

#[test]
fn reduced_motion_shows_and_hides_in_one_frame() {
    let mut rig = Rig::new();
    rig.driver.set_accessibility(Accessibility {
        reduce_motion: true,
        ..Accessibility::default()
    });
    rig.frame();
    rig.show(Some(3));
    assert_eq!(rig.settle(), 1);
    assert_eq!(rig.seen.borrow().last().unwrap().1, Present::HERE);
    rig.show(None);
    assert_eq!(rig.settle(), 1);
    assert!(!rig.driver.elements().debug_tree().contains("Card"));
}
