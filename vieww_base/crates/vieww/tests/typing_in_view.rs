//! What is being typed into shows, and its caret says so.
//!
//! Two reports from one phone (2026-12-30): a caret standing in a box nobody
//! had touched, and a keyboard that came up over the box it was for.

use std::time::Duration;

use vieww::prelude::*;
use vieww::{BuildContext, ScrollController, ScrollPhysics, Widget, WidgetKind, WidgetNode};
use vieww_foundation::{ScrollEvent, Size, ViewMetrics};
use vieww_paint::Command;
use vieww_render::{FrameDriver, RenderId};

const SCREEN: Size = Size::new(400.0, 800.0);
const KEYBOARD: f32 = 300.0;
const INK: Color = Color::rgb(1, 2, 3);

fn field() -> TextField {
    TextField::text("hello")
        .cursor(INK, 2.0)
        .on_changed(std::rc::Rc::new(|_: vieww_foundation::TextEditingValue| {}))
}

/// A field `top` points down a screen that knows nothing about keyboards.
fn at(top: f32) -> FrameDriver {
    let mut driver = FrameDriver::new(SCREEN);
    driver.set_root(
        Stack::new().push(
            Positioned::new()
                .left(20.0)
                .top(top)
                .child(SizedBox::from_size(Size::new(300.0, 40.0)).child(field())),
        ),
    );
    driver.draw_frame();
    driver
}

fn the_field(driver: &FrameDriver) -> RenderId {
    let tree = driver.renders();
    tree.ids()
        .into_iter()
        .find(|&id| tree.object(id).is_some_and(|o| o.accepts_text()))
        .expect("a field")
}

fn carets(driver: &FrameDriver) -> usize {
    driver
        .scene()
        .commands()
        .iter()
        .filter(|c| matches!(c, Command::FillRect { paint, .. } if paint.color == INK))
        .count()
}

fn keyboard(driver: &mut FrameDriver, height: f32) {
    driver.set_view_metrics(ViewMetrics {
        view_insets: EdgeInsets::only(0.0, 0.0, 0.0, height),
        ..driver.view_metrics()
    });
    driver.draw_frame();
}

#[test]
fn a_field_nobody_has_touched_has_no_caret() {
    let mut driver = at(100.0);
    assert_eq!(carets(&driver), 0);
    driver.set_focus(Some(the_field(&driver)));
    driver.draw_frame();
    assert_eq!(carets(&driver), 1);
    driver.set_focus(None);
    driver.draw_frame();
    assert_eq!(carets(&driver), 0);
}

#[test]
fn the_caret_blinks_once_a_second_and_starts_shown() {
    let mut driver = at(100.0);
    driver.set_caret_blink(true);
    let ms = Duration::from_millis;
    driver.draw_frame_at(ms(5_100));
    assert!(!driver.needs_frame(), "nothing to blink");
    driver.set_focus(Some(the_field(&driver)));
    let seen: Vec<usize> = (0..12)
        .map(|i| {
            driver.draw_frame_at(ms(5_200 + i * 250));
            carets(&driver)
        })
        .collect();
    assert_eq!(seen[..2], [1, 1], "shown at once: {seen:?}");
    // Two quarter-seconds shown, two not, from wherever it started.
    let first_off = seen.iter().position(|&c| c == 0).expect("it blinks");
    for (i, &c) in seen.iter().enumerate().skip(first_off) {
        assert_eq!(c, (i - first_off) / 2 % 2, "{seen:?}");
    }
    // And between halves the window sleeps.
    let now = ms(9_000);
    driver.draw_frame_at(now);
    let next = driver.frame_deadline(now).expect("a time, not at once");
    assert!(next > now && next <= now + ms(500), "{next:?}");
    // Not focused, nothing to wake for.
    driver.set_focus(None);
    driver.draw_frame_at(ms(9_100));
    assert!(!driver.needs_frame());
    assert_eq!(carets(&driver), 0);
}

/// The application's own animations are its to clear; the caret is not one.
/// And a caret that turns twice a second brings two frames a second.
#[test]
fn clearing_the_animations_leaves_the_caret_blinking() {
    use vieww::prelude::FrameScheduler;
    use vieww::render::{next_action, LoopAction};
    let ms = Duration::from_millis;
    let mut driver = at(100.0);
    driver.set_caret_blink(true);
    driver.set_focus(Some(the_field(&driver)));
    driver.tickers().clear();
    let mut scheduler = FrameScheduler::new(60.0);
    scheduler.request_frame();
    let (mut frames, mut seen) = (0, Vec::new());
    for now in (0..4_000).step_by(10).map(ms) {
        if next_action(&mut scheduler, Some(&driver), true, now) == LoopAction::Draw {
            driver.drive(&mut scheduler, now, || Duration::ZERO);
            frames += 1;
            seen.push(carets(&driver));
        }
    }
    assert!(
        (8..=11).contains(&frames),
        "{frames} frames in four seconds"
    );
    assert!(seen.contains(&0) && seen.contains(&1), "{seen:?}");
}

#[test]
fn a_field_under_the_keyboard_is_lifted_above_it_and_put_back() {
    let mut driver = at(700.0);
    let id = the_field(&driver);
    driver.set_focus(Some(id));
    keyboard(&mut driver, KEYBOARD);
    let shown = driver.renders().global_bounds(id);
    assert!(shown.bottom <= SCREEN.height - KEYBOARD, "{shown:?}");
    assert!(
        shown.bottom > SCREEN.height - KEYBOARD - 40.0,
        "just above it: {shown:?}"
    );
    // It is drawn there, and touched there.
    let drawn = driver
        .scene()
        .commands()
        .iter()
        .find_map(|c| match c {
            Command::FillRect {
                paint,
                rect,
                transform,
                ..
            } if paint.color == INK => Some(transform.apply_rect(*rect)),
            _ => None,
        })
        .expect("a caret");
    assert!(
        drawn.top >= shown.top && drawn.bottom <= shown.bottom,
        "{drawn:?} in {shown:?}"
    );
    let middle = Offset::new(40.0, (shown.top + shown.bottom) / 2.0);
    assert!(driver.hit_test(middle).bubble().any(|entry| entry.id == id));
    assert!(!driver
        .hit_test(Offset::new(40.0, 720.0))
        .bubble()
        .any(|entry| entry.id == id));
    keyboard(&mut driver, 0.0);
    assert_eq!(driver.renders().global_bounds(id).top, 700.0);
}

#[test]
fn a_field_already_in_view_stays_where_it_is() {
    let mut driver = at(200.0);
    let id = the_field(&driver);
    driver.set_focus(Some(id));
    keyboard(&mut driver, KEYBOARD);
    assert_eq!(driver.renders().global_bounds(id).top, 200.0);
}

/// A form in a scroll view that makes room for the keyboard.
#[derive(Debug, Clone)]
struct Form(ScrollController);

impl Widget for Form {
    fn debug_name(&self) -> &'static str {
        "Form"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let room = ctx.inherit_or(ViewMetrics::default()).view_insets.bottom;
        Container::new()
            .padding(EdgeInsets::only(0.0, 0.0, 0.0, room))
            .child(vieww_ui_kit::flow::scrolling(
                &self.0,
                Flex::column().children(vec![
                    SizedBox::height(700.0).into(),
                    SizedBox::height(40.0).child(field()).into(),
                    SizedBox::height(900.0).into(),
                ]),
            ))
            .into()
    }
}
vieww_widget::widget_node_from!(Form);

/// The field is scrolled to, and the screen is not lifted.
#[test]
fn a_field_in_a_scroller_is_scrolled_to() {
    let mut driver = FrameDriver::new(SCREEN);
    let runtime = driver.elements().runtime().clone();
    driver.set_root(Form(ScrollController::new(
        &runtime,
        ScrollPhysics::default(),
    )));
    driver.draw_frame();
    let id = the_field(&driver);
    driver.set_focus(Some(id));
    keyboard(&mut driver, KEYBOARD);
    for _ in 0..3 {
        driver.draw_frame();
    }
    let shown = driver.renders().global_bounds(id);
    assert!(shown.bottom <= SCREEN.height - KEYBOARD, "{shown:?}");
    let root = driver.renders().root().expect("a root");
    assert_eq!(
        driver.renders().global_offset(root),
        Offset::ZERO,
        "scrolled, not lifted"
    );
    // Scrolling away from it is allowed.
    driver.handle_scroll(&ScrollEvent::new(
        Offset::new(100.0, 100.0),
        Offset::new(0.0, 400.0),
        Duration::ZERO,
    ));
    for _ in 0..3 {
        driver.draw_frame();
    }
    let away = driver.renders().global_bounds(id);
    assert!(away.top > shown.top + 200.0, "{away:?}");
}

/// A screen designed at one size and fitted to another: where the field is
/// drawn, not where it was designed, is what has to clear the keyboard.
#[test]
fn a_field_on_a_fitted_screen_is_measured_where_it_is_drawn() {
    for design in [Size::new(800.0, 1600.0), Size::new(500.0, 1000.0)] {
        let mut driver = FrameDriver::new(SCREEN);
        driver.set_root(
            Fitted::new().child(
                SizedBox::from_size(design).child(
                    Stack::new().push(
                        Positioned::new()
                            .left(10.0)
                            .top(design.height * 0.85)
                            .child(SizedBox::from_size(Size::new(150.0, 40.0)).child(field())),
                    ),
                ),
            ),
        );
        driver.draw_frame();
        let id = the_field(&driver);
        driver.set_focus(Some(id));
        driver.draw_frame();
        let before = driver.ime_cursor_area().expect("a caret");
        assert!(
            before.top > SCREEN.height * 0.84 && before.bottom < SCREEN.height,
            "{before:?}"
        );
        keyboard(&mut driver, KEYBOARD);
        let shown = driver.ime_cursor_area().expect("a caret");
        let top_of_keyboard = SCREEN.height - KEYBOARD;
        assert!(
            shown.bottom <= top_of_keyboard && shown.top > top_of_keyboard - 120.0,
            "{design:?}: {shown:?}"
        );
        // And a finger there finds it.
        let at = Offset::new(shown.left, (shown.top + shown.bottom) / 2.0);
        assert!(driver.hit_test(at).bubble().any(|entry| entry.id == id));
    }
}
