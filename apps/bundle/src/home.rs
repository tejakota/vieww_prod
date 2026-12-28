//! The home screen, and the handle that brings a person back to it.

use std::cell::Cell;
use std::rc::Rc;

use vieww::prelude::*;
use vieww::ScrollController;
use vieww::widget::{widget_node_from, BuildContext, WidgetKind};
use vieww_ui_kit::flow::{scrolling, Press};

use crate::{Bundle, Entry, Go, APPS};

pub const GROUND: Color = Color::rgb(0x0E, 0x10, 0x16);
const CARD: Color = Color::rgb(0x1A, 0x1D, 0x27);
pub const INK: Color = Color::rgb(0xF2, 0xF4, 0xF8);
const MUTED: Color = Color::rgb(0xA3, 0xAA, 0xB8);

fn text(s: impl Into<String>, size: f32, weight: FontWeight, color: Color) -> Text {
    Text::new(s.into()).style(TextStyle::new(size).weight(weight).color(color))
}

/// The list of apps.
pub fn screen(bundle: &Bundle) -> WidgetNode {
    Theme::new(ThemeData::dark())
        .child(Home {
            next: bundle.next.clone(),
            tried: bundle.tried.clone(),
            scroll: bundle.scroll.clone(),
        })
        .into()
}

struct Home {
    next: Rc<Cell<Option<Go>>>,
    tried: Signal<Vec<usize>>,
    scroll: ScrollController,
}

impl std::fmt::Debug for Home {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Home")
    }
}

impl Widget for Home {
    fn debug_name(&self) -> &'static str {
        "home"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        let tried = self.tried.get();
        let mut rows: Vec<WidgetNode> = vec![
            text("vieww apps", 30.0, FontWeight::Bold, INK).into(),
            text(
                format!("Tap one to test it. {} of {} opened.", tried.len(), APPS.len()),
                15.0,
                FontWeight::Regular,
                MUTED,
            )
            .into(),
            SizedBox::height(8.0).into(),
        ];
        for (index, app) in APPS.iter().enumerate() {
            let next = self.next.clone();
            rows.push(card(app, tried.contains(&index), move || next.set(Some(Go::App(index)))));
        }
        let list = Padding::new(EdgeInsets::symmetric(20.0, 24.0)).child(
            Flex::column()
                .spacing(12.0)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .children(rows),
        );
        Container::new()
            .color(GROUND)
            .child(SafeArea::new().child(scrolling(&self.scroll, list)))
            .into()
    }
}

widget_node_from!(Home);

fn card(app: &Entry, tried: bool, open: impl Fn() + 'static) -> WidgetNode {
    let initial: String = app.name.chars().take(1).collect::<String>().to_uppercase();
    let badge = Container::new()
        .decoration(BoxDecoration::new().color(app.color.with_alpha(46)).radius(14.0))
        .width(48.0)
        .height(48.0)
        .child(Center::new().child(text(initial, 22.0, FontWeight::Bold, app.color)));
    let words = Flex::column()
        .spacing(3.0)
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .children(vec![
            text(app.name, 18.0, FontWeight::Bold, INK).into(),
            text(app.about, 14.0, FontWeight::Regular, MUTED).into(),
        ]);
    let mut row: Vec<WidgetNode> = vec![badge.into(), Flexible::new(1).child(words).into()];
    if tried {
        row.push(text("Opened", 13.0, FontWeight::Medium, app.color).into());
    }
    Press::new(
        Container::new()
            .decoration(BoxDecoration::new().color(CARD).radius(20.0))
            .padding(EdgeInsets::all(14.0))
            .child(Flex::row().spacing(14.0).children(row)),
    )
    .label(format!("Open {}", app.name))
    .on_tap(open)
    .into()
}

/// Puts the way home over an app: a small handle on the left edge. It slides
/// up and down, so it is never stuck over the thing being tested.
pub fn with_handle(bundle: &Bundle) -> Rc<dyn Fn(WidgetNode) -> WidgetNode> {
    let next = bundle.next.clone();
    let place = bundle.handle.clone();
    Rc::new(move |app| {
        let handle = Handle { next: next.clone(), place: place.clone() };
        Stack::new()
            .fit(StackFit::Expand)
            .children(vec![app, handle.into()])
            .into()
    })
}

struct Handle {
    next: Rc<Cell<Option<Go>>>,
    place: Signal<f32>,
}

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Handle")
    }
}

impl Widget for Handle {
    fn debug_name(&self) -> &'static str {
        "way home"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let height = ctx.inherit_or(vieww::ViewMetrics::default()).size.height.max(1.0);
        let top = (self.place.get() * height).clamp(48.0, (height - 112.0).max(48.0));
        let (next, place) = (self.next.clone(), self.place.clone());
        // 28 by 64 to touch, 12 to see: an app's own left edge stays usable.
        let handle = Semantics::button("Back to all apps").child(
            GestureDetector::new()
                .on_tap(move |_| next.set(Some(Go::Home)))
                .on_drag_update(move |d| {
                    place.set((place.peek() + d.delta.dy / height).clamp(0.05, 0.9));
                })
                .child(
                    Container::new().width(28.0).height(64.0).color(Color::rgba(0, 0, 0, 1)).child(
                        Align::new(Alignment::CENTER_LEFT).child(
                            Container::new()
                                .decoration(BoxDecoration::new().color(Color::rgba(150, 156, 170, 210)).radius(6.0))
                                .width(12.0)
                                .height(52.0),
                        ),
                    ),
                ),
        );
        Stack::new()
            .fit(StackFit::Expand)
            .children(vec![Positioned::new().left(0.0).top(top).child(handle).into()])
            .into()
    }
}

widget_node_from!(Handle);
