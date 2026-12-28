//! The browser-native front end: the pages as real elements.
//!
//! `vieww-platform-web-dom` walks the same widget tree the rasteriser draws
//! and emits elements and CSS, so the browser does what it is good at:
//! lays out, scrolls, draws text, animates, and takes typing. The map is the
//! one part that is pixels. It stays on vieww's own canvas, as a second
//! instance of the app showing only the map ([`crate::attach_map`]), fixed
//! behind the page; the pages float over it and are transparent where the
//! map should show.
//!
//! What this file adds is only the frame around the screens — which panes
//! there are, how wide, what is opaque. The screens themselves are the ones
//! in `screens.rs`, unchanged in content.
//!
//! The stylesheet (`web/style.css`) holds what a widget tree has no word
//! for: entrances, `:hover` and `:active`, the scroller's snap.

use std::rc::Rc;

use vieww::foundation::{Border, EdgeInsets, FontWeight};
use vieww::prelude::*;
use vieww_platform_web_dom::Styled;
use vieww_ui_kit::flow::Press;

use crate::icons::{icon, Icon};
use crate::screens::{account_bar, column_width, grow, is_wide, log_out, rail, signed_in, text, Body, Screen, RAIL, TABS};
use crate::{style, App, CARD, CORAL, EDGE, MUTED};

/// A box of its own with `css` on it, holding `children` in a column. A
/// `Flex` always becomes an element, which is what keeps one pane's
/// declarations off the next.
fn pane(css: &str, children: Vec<WidgetNode>) -> WidgetNode {
    Styled::css(
        css.to_owned(),
        Flex::column().main_axis_size(MainAxisSize::Max).cross_axis_alignment(CrossAxisAlignment::Stretch).children(children),
    )
    .into()
}

/// Takes the pointer, and is not see-through.
const SOLID: &str = "pointer-events:auto;background:#F7F1E5;";
/// Fills what is left of its column, and scrolls inside it.
const FILL: &str = "flex:1;min-height:0;overflow-y:auto;overflow-x:hidden;";

/// Keeps the map's instance showing what the pages hold. It draws nothing:
/// it is here to be rebuilt when any of that changes.
#[derive(Debug)]
struct Mirror {
    app: Rc<App>,
}

impl Widget for Mirror {
    fn debug_name(&self) -> &'static str {
        "Mirror"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        let app = &self.app;
        // Read, so a change to any of them comes back here.
        app.saved(|_| ());
        let _ = (app.screen.get(), app.budget.get(), app.together.get(), app.wish.get(), app.seed.get());
        let _ = (app.picked.get(), app.open_trip.get(), app.spot.get());
        app.mirror();
        Styled::empty("display:none").into()
    }
}
vieww::widget::widget_node_from!(Mirror);

/// The phone's tab bar.
fn tab_bar(app: &Rc<App>, showing: usize) -> WidgetNode {
    let tabs: Vec<WidgetNode> = TABS
        .iter()
        .enumerate()
        .map(|(index, &to)| {
            let go = app.clone();
            let on = index == showing;
            let color = if on { CORAL } else { MUTED };
            grow(
                Press::new(Styled::class(
                    if on { "tab on" } else { "tab" },
                    Flex::column().spacing(3.0).cross_axis_alignment(CrossAxisAlignment::Center).children(vec![
                        icon(to.icon(), 22.0, color),
                        Text::new(to.name().to_owned()).style(style(11.0, FontWeight::Medium, color, 0.2)).into(),
                    ]),
                ))
                .label(to.name())
                .on_tap(move || go.go(to))
                .into(),
            )
        })
        .collect();
    Styled::css(
        "flex:none;pointer-events:auto;padding-bottom:env(safe-area-inset-bottom);",
        Container::new()
            .decoration(BoxDecoration::new().color(CARD).border(Border::new(EDGE, 1.0)))
            .child(Flex::row().main_axis_size(MainAxisSize::Max).cross_axis_alignment(CrossAxisAlignment::Stretch).children(tabs)),
    )
    .into()
}

/// A pushed screen: a way back above its body.
fn pushed(app: &Rc<App>, screen: Screen) -> WidgetNode {
    let back = app.clone();
    pane(
        &format!("{SOLID}flex:1;min-height:0;"),
        vec![
            Styled::css(
                "flex:none;align-self:flex-start;",
                Press::new(Container::new().padding(EdgeInsets::symmetric(14.0, 10.0)).child(
                    Flex::row().spacing(4.0).cross_axis_alignment(CrossAxisAlignment::Center).children(vec![
                        icon(Icon::Back, 18.0, CORAL),
                        text("back", 14.0, FontWeight::Medium, CORAL),
                    ]),
                ))
                .label("back")
                .on_tap(move || {
                    back.back();
                }),
            )
            .into(),
            Styled::css(FILL, WidgetNode::new(Body { app: app.clone(), screen })).into(),
        ],
    )
}

/// The frame: a phone's column of page and tab bar, or a laptop's rail,
/// column and open map.
#[derive(Debug)]
struct Shell {
    app: Rc<App>,
}

impl Widget for Shell {
    fn debug_name(&self) -> &'static str {
        "TravelnnDom"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        let app = &self.app;
        let current = app.screen.get();
        let size = app.window.get();
        let showing = match TABS.iter().position(|t| *t == current) {
            Some(index) => {
                app.set_tab(index);
                index
            }
            None => app.tab(),
        };
        // Nothing of the app until the person has signed in: one card, over
        // the map.
        if let Some(status) = app.gate() {
            app.cover_map(0.0);
            return pane(
                "position:fixed;inset:0;pointer-events:auto;overflow-y:auto;background:rgba(247,241,229,.86);backdrop-filter:blur(6px);",
                vec![Styled::css(
                    "width:min(420px,calc(100% - 32px));margin:auto;padding:28px 24px;background:#FFFDF8;border:1px solid #E2D7C2;border-radius:18px;box-shadow:0 18px 50px rgba(27,42,65,.16);",
                    Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).children(vec![crate::screens::sign_in(app, &status)]),
                )
                .into()],
            );
        }
        let tab = TABS[showing];
        let wide = is_wide(size);
        app.wide.set(wide);
        let mirror = WidgetNode::new(Mirror { app: app.clone() });
        // What shows in the column: the tab, or the screen pushed over it.
        let page = |screen: Screen| -> WidgetNode {
            if screen.is_tab() {
                Styled::css(FILL, WidgetNode::new(Body { app: app.clone(), screen })).into()
            } else {
                Styled::class("pushed", pushed(app, screen)).into()
            }
        };
        // The Map tab's page is what floats on the map, and is see-through.
        let over_map = || -> WidgetNode {
            Styled::css(
                "flex:1;min-width:0;min-height:0;padding:8px 12px 12px;pointer-events:none;",
                WidgetNode::new(Body { app: app.clone(), screen: Screen::Map }),
            )
            .into()
        };

        if wide {
            let column = column_width(size.width);
            app.content.set(column - 32.0);
            let with_column = tab != Screen::Map || !current.is_tab();
            app.cover_map(RAIL + if with_column { column } else { 0.0 });
            let mut panes: Vec<WidgetNode> = vec![
                Styled::css(format!("width:{RAIL}px;flex:none;pointer-events:auto;"), rail(app, showing)).into(),
            ];
            if with_column {
                panes.push(pane(
                    &format!("{SOLID}width:{column}px;flex:none;padding-top:8px;border-right:1px solid #E2D7C2;"),
                    vec![page(current)],
                ));
            }
            panes.push(over_map());
            if signed_in(app).is_some() {
                panes.push(Styled::css("position:fixed;top:10px;right:12px;pointer-events:auto;", log_out(app)).into());
            }
            panes.push(mirror);
            return Styled::css(
                "position:fixed;inset:0;pointer-events:none;",
                Flex::row().main_axis_size(MainAxisSize::Max).cross_axis_alignment(CrossAxisAlignment::Stretch).children(panes),
            )
            .into();
        }

        app.content.set(size.width - 32.0);
        app.cover_map(0.0);
        let main = if current == Screen::Map {
            pane("flex:1;min-height:0;pointer-events:none;", vec![over_map()])
        } else {
            pane(&format!("{SOLID}flex:1;min-height:0;"), vec![page(current)])
        };
        // The way out is at the top right of every page, not inside one.
        let mut parts = Vec::new();
        let top = "flex:none;pointer-events:auto;padding-top:max(6px,env(safe-area-inset-top));";
        parts.push(match signed_in(app) {
            Some(who) => Styled::css(format!("{top}background:#F7F1E5;"), account_bar(app, &who)).into(),
            None => Styled::empty(top).into(),
        });
        parts.extend([main, tab_bar(app, showing), mirror]);
        pane("position:fixed;inset:0;pointer-events:none;", parts)
    }
}
vieww::widget::widget_node_from!(Shell);

/// The root of the browser-drawn pages.
#[must_use]
pub fn root(app: &Rc<App>) -> WidgetNode {
    Theme::new(crate::theme()).child(WidgetNode::new(Shell { app: app.clone() })).into()
}

/// The pages as static HTML, for a window of the size the app has been told:
/// what a crawler reads, and what a test can look at without a browser.
#[must_use]
pub fn html(app: &Rc<App>, runtime: vieww::element::Runtime) -> String {
    let mut tree = vieww::element::ElementTree::with_runtime(runtime);
    let root = tree.set_root(root(app));
    vieww_platform_web_dom::tree::walk(&tree, root).iter().map(vieww_platform_web_dom::VNode::to_html).collect()
}
