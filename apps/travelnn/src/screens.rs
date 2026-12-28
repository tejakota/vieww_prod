//! The eight screens and the shell (tab bar) around them.

use std::rc::Rc;

use vieww::foundation::{Border, Color, EdgeInsets, FontWeight, Offset, Path, Rect, Size, Sketchbook, StrokeStyle, ViewMetrics};
use vieww::prelude::*;
use vieww::widget::{Painter, Painting};
use vieww_ui_kit::flow::{self, Enter, Feel, Pager, Press, Sprung, Swipe, Toward};
use vieww_ui_kit::sense::Lean;
use vieww_platform_web_dom::{Styled, Tag};
use vieww_ui_kit::Kind;

use crate::cal::{month_len, Day, MONTHS, WEEKDAYS};
use crate::icons::{icon, Icon};
use crate::leave::{DayKind, Weekend, Window};
use crate::map::{pack_count, pack_megabytes, Detail, View, REGIONS};
use crate::mapview::{picture, Chart, MapView};
use crate::places::{km_between, Vibe, HOMES, PLACES};
use crate::plan::{EntryKind, Leg, Trip};
use crate::{share, style, App, Motion, PackState, CARD, CORAL, EDGE, INK, MUTED, PAPER, SUN, TEAL};

/// The eight screens. Five are tabs; Trip, Offline and Import are pushed
/// over them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    Home,
    Leaves,
    Plan,
    Map,
    Crew,
    Trip,
    Offline,
    Import,
    History,
}

impl Screen {
    pub const ALL: [Screen; 9] = [
        Screen::Home, Screen::Leaves, Screen::Plan, Screen::Map, Screen::Crew, Screen::Trip, Screen::Offline, Screen::Import, Screen::History,
    ];

    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    #[must_use]
    pub fn is_tab(self) -> bool {
        TABS.contains(&self)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Screen::Home => "home",
            Screen::Leaves => "leaves",
            Screen::Plan => "plan",
            Screen::Map => "map",
            Screen::Crew => "crew",
            Screen::Trip => "trip",
            Screen::Offline => "offline",
            Screen::Import => "import",
            Screen::History => "history",
        }
    }

    pub(crate) const fn icon(self) -> Icon {
        match self {
            Screen::Home => Icon::Compass,
            Screen::Leaves => Icon::Calendar,
            Screen::Plan => Icon::Route,
            Screen::Map => Icon::Map,
            _ => Icon::Crew,
        }
    }
}

/// The tab bar, in order. The pager's pages.
pub const TABS: [Screen; 5] = [Screen::Home, Screen::Leaves, Screen::Plan, Screen::Map, Screen::Crew];

const TEAL_TINT: Color = Color::rgb(0xD9, 0xEC, 0xE8);

// ---- small parts -------------------------------------------------------------

pub(crate) fn text(s: &str, size: f32, weight: FontWeight, color: Color) -> WidgetNode {
    Text::new(s.to_owned()).style(style(size, weight, color, 0.0)).into()
}

fn body(s: &str, color: Color) -> WidgetNode {
    text(s, 14.0, FontWeight::Regular, color)
}

fn small(s: &str, color: Color) -> WidgetNode {
    text(s, 12.0, FontWeight::Regular, color)
}

fn col(gap: f32, children: Vec<WidgetNode>) -> WidgetNode {
    Flex::column().spacing(gap).cross_axis_alignment(CrossAxisAlignment::Start).children(children).into()
}

fn stretch(gap: f32, children: Vec<WidgetNode>) -> WidgetNode {
    Flex::column().spacing(gap).cross_axis_alignment(CrossAxisAlignment::Stretch).children(children).into()
}

fn row(gap: f32, children: Vec<WidgetNode>) -> WidgetNode {
    Flex::row().spacing(gap).main_axis_size(MainAxisSize::Max).cross_axis_alignment(CrossAxisAlignment::Center).children(children).into()
}

pub(crate) fn grow(child: WidgetNode) -> WidgetNode {
    Flexible::expanded(1).child(child).into()
}

fn flat(fill: Color, edge: Color, radius: f32, pad: EdgeInsets, child: WidgetNode) -> WidgetNode {
    Container::new()
        .decoration(BoxDecoration::new().color(fill).radius(radius).border(Border::new(edge, 1.0)))
        .padding(pad)
        .child(child)
        .into()
}

fn card(child: WidgetNode) -> WidgetNode {
    vieww_ui_kit::card(&crate::skin(), child)
}

fn kbutton(label: &str, kind: Kind, on_tap: impl Fn() + 'static) -> WidgetNode {
    vieww_ui_kit::button(&crate::skin(), label, kind, on_tap)
}

fn section(s: &str) -> WidgetNode {
    vieww_ui_kit::section_label(&crate::skin(), s)
}

fn header(title: &str, sub: &str) -> WidgetNode {
    col(4.0, vec![text(title, 24.0, FontWeight::Bold, INK), body(sub, MUTED)])
}

/// A pill that is on or off: a wish, a budget, a weekend rule.
fn pill(label: &str, on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let (fill, ink, edge) = if on { (CORAL, CARD, CORAL) } else { (CARD, INK, EDGE) };
    Press::new(
        Container::new()
            .height(40.0)
            .decoration(BoxDecoration::new().color(fill).radius(20.0).border(Border::new(edge, 1.0)))
            .padding(EdgeInsets::symmetric(15.0, 0.0))
            .child(Center::new().child(text(label, 13.0, FontWeight::Medium, ink))),
    )
    .label(label)
    .on_tap(on_tap)
    .into()
}

/// A round button with an icon in it: 44 px, a thumb's worth.
fn round(which: Icon, label: &str, solid: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let (fill, ink, edge) = if solid { (CORAL, CARD, CORAL) } else { (CARD, INK, EDGE) };
    Press::new(
        Container::new()
            .width(44.0)
            .height(44.0)
            .decoration(BoxDecoration::new().color(fill).radius(22.0).border(Border::new(edge, 1.0)))
            .child(Center::new().child(icon(which, 20.0, ink))),
    )
    .label(label)
    .on_tap(on_tap)
    .into()
}

/// Who is signed in, if anybody is.
pub(crate) fn signed_in(app: &App) -> Option<String> {
    let account = app.account()?;
    (account.status.get() == crate::account::Status::SignedIn).then(|| account.username().unwrap_or_default())
}

/// "log out", with a door: the same button in the same corner everywhere.
pub(crate) fn log_out(app: &Rc<App>) -> WidgetNode {
    let held = app.account().is_some_and(|a| a.held.get());
    let label = if held { "log out anyway" } else { "log out" };
    let out = app.clone();
    Press::new(
        Container::new()
            .height(36.0)
            .decoration(BoxDecoration::new().color(CARD).radius(18.0).border(Border::new(EDGE, 1.0)))
            .padding(EdgeInsets::symmetric(13.0, 0.0))
            .child(Center::new().child(
                Flex::row().main_axis_size(MainAxisSize::Min).spacing(7.0).cross_axis_alignment(CrossAxisAlignment::Center).children(vec![
                    icon(Icon::Leave, 17.0, CORAL),
                    text(label, 13.0, FontWeight::Medium, INK),
                ]),
            )),
    )
    .label(label)
    .on_tap(move || out.sign_out())
    .into()
}

/// The phone's bar above every tab: who this is, and the way out.
pub(crate) fn account_bar(app: &Rc<App>, who: &str) -> WidgetNode {
    Container::new()
        .color(PAPER)
        .padding(EdgeInsets::only(16.0, 6.0, 12.0, 4.0))
        .child(row(7.0, vec![icon(Icon::Lock, 15.0, TEAL), grow(small(&format!("@{who}"), TEAL)), log_out(app)]))
        .into()
}

/// A row of pills that a narrow phone swipes sideways.
fn strip(app: &Rc<App>, which: usize, children: Vec<WidgetNode>) -> WidgetNode {
    if app.dom.get() {
        // The browser's own sideways scroller.
        return Styled::class("strip", Flex::row().spacing(8.0).children(children)).into();
    }
    let scroll = &app.strips[which];
    SizedBox::height(40.0)
        .child(
            Scrollable::horizontal(scroll.offset())
                .on_drag(scroll.on_drag())
                .on_drag_end(scroll.on_drag_end())
                .on_extents(scroll.on_extents())
                .child(Flex::row().spacing(8.0).children(children)),
        )
        .into()
}

/// Content laid out for the width it is given. Where the browser lays out
/// there is no width to be given, so it is the page's content width less
/// `inset`, the padding of whatever this sits inside.
fn fitted(app: &Rc<App>, inset: f32, build: impl Fn(f32) -> WidgetNode + 'static) -> WidgetNode {
    if app.dom.get() {
        return build((app.content.get() - inset).max(120.0));
    }
    LayoutBuilder::new(move |c| build(c.max_width)).into()
}

/// What a field is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    /// One line.
    Line,
    /// Several: a pasted list.
    Lines,
    /// A password: masked, and never kept past the press of a button.
    Secret,
}

/// Somewhere to type or paste, feeding the text called `name`
/// ([`App::text`]). The framework's own field where it draws; the browser's
/// where the browser does, with its keyboard, paste, autofill and password
/// manager (the page listens for `input` on `data-field`).
fn field(app: &Rc<App>, name: &'static str, kind: Entry, placeholder: &str) -> WidgetNode {
    let lines = kind == Entry::Lines;
    if app.dom.get() {
        // What has been typed so far, without subscribing to it: if the page
        // around the field is rebuilt (a note appears under it), the field
        // comes back holding it rather than empty. Never a password.
        let typed = if kind == Entry::Secret { String::new() } else { app.text(name).peek().text };
        let mut tag = Tag::new(if lines { "textarea" } else { "input" }, Text::new(if lines { typed.clone() } else { String::new() }))
            .attr("value", if lines { String::new() } else { typed })
            .attr("data-field", name)
            .attr("placeholder", placeholder)
            .attr("spellcheck", "false")
            .attr("autocapitalize", "none")
            .label(placeholder.lines().next().unwrap_or("text"));
        tag = match (kind, name) {
            (Entry::Secret, _) => tag.attr("type", "password").attr("autocomplete", "current-password"),
            (_, "username") => tag.attr("autocomplete", "username"),
            _ => tag.attr("autocomplete", "off"),
        };
        return Styled::class(if lines { "field lines" } else { "field" }, tag).into();
    }
    let typed = app.clone();
    let field = TextField::new(app.text(name).get())
        .placeholder(placeholder.to_owned())
        .placeholder_color(MUTED)
        .size(14.0)
        .color(INK)
        .cursor(CORAL, 2.0)
        .cursor_when_focused()
        .obscure(kind == Entry::Secret)
        .on_changed(Rc::new(move |v: TextEditingValue| typed.text(name).set(v)));
    let field: WidgetNode = if lines { SizedBox::height(150.0).child(field).into() } else { field.single_line().into() };
    flat(if lines { CARD } else { PAPER }, EDGE, if lines { 12.0 } else { 10.0 }, EdgeInsets::symmetric(if lines { 14.0 } else { 12.0 }, 12.0), field)
}

/// What the app last had to say, if anything.
fn note(app: &Rc<App>) -> Option<WidgetNode> {
    app.note.get().map(|said| {
        flat(TEAL_TINT, TEAL.with_alpha(90), 12.0, EdgeInsets::symmetric(14.0, 10.0), text(&said, 13.0, FontWeight::Medium, INK))
    })
}

/// A screen's body: a padded column that scrolls with a fling and a bounce,
/// arrives as a wave, and comes back where it was left.
fn page(app: &Rc<App>, screen: Screen, children: Vec<WidgetNode>) -> WidgetNode {
    if app.dom.get() {
        // The browser scrolls, and the stylesheet plays the entrance: the
        // class alternates so the same animation starts again on each visit.
        let _ = screen;
        let enter = if app.nav().is_multiple_of(2) { "page enter-a" } else { "page enter-b" };
        return Styled::class(
            enter,
            Container::new()
                .padding(EdgeInsets::only(16.0, 10.0, 16.0, 24.0))
                .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(14.0).children(children)),
        )
        .into();
    }
    let still = app.motion == Motion::Still;
    let children = children
        .into_iter()
        .enumerate()
        .map(|(i, child)| if still { child } else { Enter::new(i, child).into() })
        .collect::<Vec<_>>();
    flow::scrolling(
        app.scroll(screen),
        Container::new()
            .padding(EdgeInsets::only(16.0, 10.0, 16.0, 24.0))
            .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(14.0).children(children)),
    )
}

fn plural(n: u32, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn cost_label(window: &Window) -> String {
    match window.cost {
        0 => "no leave needed".to_owned(),
        n => plural(n, "leave"),
    }
}

/// A long code in lines short enough for any phone: it has no spaces to
/// wrap at.
fn code_block(code: &str) -> WidgetNode {
    let chars: Vec<char> = code.chars().collect();
    let lines: Vec<WidgetNode> = chars
        .chunks(30)
        .map(|line| Text::new(line.iter().collect::<String>()).style(style(12.0, FontWeight::Medium, INK, 0.4)).into())
        .collect();
    flat(PAPER, EDGE, 10.0, EdgeInsets::symmetric(12.0, 10.0), col(2.0, lines))
}

// ---- the home scene ------------------------------------------------------------

/// One depth of the home scene: sky, far hills, or the near hill and its road.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Scenery(u8);

impl Painter for Scenery {
    fn paint(&self, book: &mut Sketchbook, size: Size) {
        let (w, h) = (size.width, size.height);
        let hills = |book: &mut Sketchbook, base: f32, peaks: &[(f32, f32)], color: Color| {
            let mut path = Path::new();
            path.move_to(Offset::new(-20.0, h + 20.0)).line_to(Offset::new(-20.0, h * base));
            let mut last = Offset::new(-20.0, h * base);
            for (x, y) in peaks {
                let to = Offset::new(w * x, h * y);
                let mid = (last.dx + to.dx) / 2.0;
                path.cubic_to(Offset::new(mid, last.dy), Offset::new(mid, to.dy), to);
                last = to;
            }
            path.line_to(Offset::new(w + 20.0, h + 20.0)).close();
            book.fill(path, color);
        };
        match self.0 {
            0 => {
                // Dusk, in bands; the sun low on the right.
                const SKY: [Color; 5] = [
                    Color::rgb(0xFC, 0xE8, 0xC8), Color::rgb(0xFB, 0xDD, 0xB4), Color::rgb(0xF8, 0xCF, 0xA0),
                    Color::rgb(0xF4, 0xC0, 0x8E), Color::rgb(0xEE, 0xB0, 0x80),
                ];
                for (i, color) in SKY.iter().enumerate() {
                    #[allow(clippy::cast_precision_loss)]
                    let top = h * i as f32 / SKY.len() as f32;
                    book.rect(Rect::new(0.0, top, w, h), *color);
                }
                let sun = Offset::new(w * 0.74, h * 0.42);
                book.circle(sun, h * 0.30, SUN.with_alpha(40));
                book.circle(sun, h * 0.22, SUN.with_alpha(70));
                book.circle(sun, h * 0.15, SUN);
            }
            1 => hills(
                book,
                0.62,
                &[(0.16, 0.50), (0.34, 0.66), (0.55, 0.44), (0.78, 0.64), (1.05, 0.52)],
                Color::rgb(0x6F, 0xA9, 0xA2),
            ),
            _ => {
                hills(book, 0.86, &[(0.22, 0.70), (0.50, 0.84), (0.80, 0.66), (1.05, 0.78)], TEAL);
                // The road out, and where it leads.
                let mut road = Path::new();
                road.move_to(Offset::new(w * 0.10, h * 1.02))
                    .cubic_to(Offset::new(w * 0.30, h * 0.80), Offset::new(w * 0.52, h * 0.98), Offset::new(w * 0.78, h * 0.70));
                book.stroke_styled(road, CARD.with_alpha(230), 2.6, StrokeStyle::rounded().dash(vieww::foundation::Dash::new([9.0, 8.0])));
                let pin = Offset::new(w * 0.78, h * 0.70);
                book.circle(pin, 7.0, CARD);
                book.circle(pin, 4.5, CORAL);
            }
        }
    }

    fn should_repaint(&self, previous: &dyn Painter) -> bool {
        previous.as_any().downcast_ref::<Self>() != Some(self)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// The scene, `width` wide. Its three depths lean past each other as the
/// phone tilts: the sky back, the near hill forward.
fn scene(app: &Rc<App>, width: f32) -> WidgetNode {
    let (w, h) = (width, (width * 0.42).clamp(110.0, 190.0));
    let tilt = &app.tilt;
    // Oversized by its own travel, so a lean never shows an edge.
    let layer = |part: u8, depth: f32| -> WidgetNode {
        let slack = depth.abs() + 2.0;
        Positioned::new()
            .left(-slack)
            .top(-slack)
            .child(Lean::new(tilt, depth, Painting::sized(Size::new(w + slack * 2.0, h + slack * 2.0), Scenery(part))))
            .into()
    };
    SizedBox::from_size(Size::new(w, h))
        .child(Clip::rounded(14.0).child(Stack::new().fit(StackFit::Expand).children(vec![
            layer(0, -3.0),
            layer(1, 4.0),
            layer(2, 9.0),
        ])))
        .into()
}

/// How much leave is left, as an arc.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Dial(f32);

impl Painter for Dial {
    fn paint(&self, book: &mut Sketchbook, size: Size) {
        let center = Offset::new(size.width / 2.0, size.height / 2.0);
        let radius = size.width.min(size.height) / 2.0 - 4.0;
        book.ring(center, radius, 7.0, EDGE);
        let sweep = self.0.clamp(0.0, 1.0) * std::f32::consts::TAU;
        if sweep > 0.01 {
            book.arc(center, radius, 7.0, -std::f32::consts::FRAC_PI_2, sweep, TEAL);
        }
    }

    fn should_repaint(&self, previous: &dyn Painter) -> bool {
        previous.as_any().downcast_ref::<Self>() != Some(self)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

// ---- home ----------------------------------------------------------------------

/// "Holi is on Mon 22 Mar", for each holiday a break leans on.
fn when_each_is(holidays: &[(Day, String)]) -> Vec<WidgetNode> {
    holidays.iter().map(|(day, name)| text(&format!("{name} is on {}", day.short()), 14.0, FontWeight::Medium, TEAL)).collect()
}

/// Two or three choices of which one is on, side by side and equally wide.
fn segments(labels: &[&str], on: usize, choose: impl Fn(usize) + 'static) -> WidgetNode {
    let choose = Rc::new(choose);
    let each = labels.iter().enumerate().map(|(index, label)| {
        let choose = choose.clone();
        let picked = index == on;
        grow(
            Press::new(
                Container::new()
                    .height(40.0)
                    .decoration(BoxDecoration::new().color(if picked { CARD } else { Color::rgba(0, 0, 0, 0) }).radius(10.0))
                    .child(Center::new().child(text(label, 14.0, if picked { FontWeight::Bold } else { FontWeight::Medium }, if picked { CORAL } else { MUTED }))),
            )
            .depth(0.02)
            .label(*label)
            .on_tap(move || choose(index))
            .into(),
        )
    });
    Container::new()
        .decoration(BoxDecoration::new().color(EDGE.with_alpha(130)).radius(13.0))
        .padding(EdgeInsets::all(3.0))
        .child(row(3.0, each.collect()))
        .into()
}

/// One card of several, and the way to the others: a swipe, or the arrows.
fn deck(app: &Rc<App>, top: WidgetNode, below: Option<WidgetNode>, go: impl Fn(isize) + 'static) -> WidgetNode {
    let mut parts = vec![top];
    parts.extend(below);
    let all = stretch(10.0, parts);
    if app.dom.get() {
        // The page's script turns a swipe on this into a tap on whichever of
        // its buttons is labelled "next" or "previous".
        return Styled::class("deck", all).into();
    }
    GestureDetector::new()
        .drag_axis(vieww::foundation::Axis::Horizontal)
        .on_drag_end(move |d: vieww::foundation::DragDetails| {
            if d.velocity.dx.abs() > 120.0 {
                go(if d.velocity.dx < 0.0 { 1 } else { -1 });
            }
        })
        .child(all)
        .into()
}

fn trip_line(trip: &Trip) -> String {
    format!("{} → {} · {}", trip.start.short(), trip.end().short(), plural(trip.stops.len() as u32, "stop"))
}

fn home(app: &Rc<App>) -> WidgetNode {
    let windows = app.windows();
    let year = app.today.plus(30).year();
    let (left, allowance, weekend, next, trips) = app.saved(|s| {
        let next = s.me.holidays.range(app.today..).next().map(|(day, name)| format!("{name}, {}", day.short()));
        (s.me.left(year), s.me.allowance, s.me.weekend, next, s.trips.clone())
    });

    let mut title = vec![icon(Icon::Compass, 28.0, CORAL), grow(text("travelnn", 26.0, FontWeight::Bold, INK))];
    if signed_in(app).is_none() {
        // Signed in, the name is beside "log out" at the top right.
        title.extend([icon(Icon::Lock, 16.0, TEAL), small(crate::HERE, TEAL)]);
    }
    let mut parts: Vec<WidgetNode> = vec![row(10.0, title)];

    // The best break there is, and one tap to plan it.
    let for_scene = app.clone();
    let mut hero: Vec<WidgetNode> = vec![fitted(app, 34.0, move |w| scene(&for_scene, w))];
    match windows.first() {
        Some(best) => {
            let go = app.clone();
            hero.push(col(3.0, vec![
                section("your best break"),
                text(&format!("{} days off", best.days()), 30.0, FontWeight::Bold, INK),
                text(&format!("{} · {}", best.label(), cost_label(best)), 14.0, FontWeight::Medium, MUTED),
            ]));
            if let Some(first) = when_each_is(&best.holidays[..best.holidays.len().min(1)]).pop() {
                hero.push(first);
            }
            hero.push(kbutton("plan this break", Kind::Solid, move || {
                go.picked.set(0);
                go.step.set(1);
                go.go(Screen::Plan);
            }));
        }
        None => hero.push(body("No long breaks in sight. Add holidays or leaves on the Leaves tab.", MUTED)),
    }
    parts.push(card(stretch(12.0, hero)));

    #[allow(clippy::cast_precision_loss)]
    let fraction = if allowance == 0 { 0.0 } else { left as f32 / allowance as f32 };
    let to_leaves = app.clone();
    parts.push(
        Press::new(card(row(14.0, vec![
            Painting::sized(Size::new(60.0, 60.0), Dial(fraction)).into(),
            grow(col(3.0, vec![
                text(&format!("{left} of {allowance} leaves left"), 17.0, FontWeight::Bold, INK),
                small(&format!("{year} · weekend: {}", weekend.label()), MUTED),
                small(&next.map_or_else(|| "no holidays ahead in the list".to_owned(), |n| format!("next holiday: {n}")), TEAL),
            ])),
        ])))
        .depth(0.02)
        .label("leave calendar")
        .on_tap(move || to_leaves.go(Screen::Leaves))
        .into(),
    );

    parts.push(section("your trips"));
    let past = trips.iter().filter(|t| t.end() < app.today).count();
    if trips.len() == past {
        parts.push(card(row(12.0, vec![
            icon(Icon::Bag, 22.0, MUTED),
            grow(body("None yet. Pick a break and let it plan itself, or build one by hand.", MUTED)),
        ])));
    }
    for (index, trip) in trips.iter().enumerate() {
        if trip.end() < app.today {
            continue;
        }
        let open = app.clone();
        parts.push(
            Press::new(card(row(12.0, vec![
                icon(Icon::Pin, 22.0, CORAL),
                grow(col(2.0, vec![text(&trip.name, 16.0, FontWeight::Bold, INK), small(&trip_line(trip), MUTED)])),
                text(&format!("{}d", trip.days), 15.0, FontWeight::Bold, TEAL),
            ])))
            .depth(0.02)
            .label(format!("open {}", trip.name))
            .on_tap(move || open.open(index))
            .into(),
        );
    }
    if past > 0 {
        let to_history = app.clone();
        let stats = Travelled::of(&app.history());
        parts.push(
            Press::new(card(row(12.0, vec![
                icon(Icon::Route, 22.0, TEAL),
                grow(col(2.0, vec![
                    text("Travel history", 16.0, FontWeight::Bold, INK),
                    small(&format!("{} · {} · {}", plural(stats.trips, "trip"), plural(stats.places, "place"), plural(stats.days, "day")), MUTED),
                ])),
                icon(Icon::Forward, 18.0, MUTED),
            ])))
            .depth(0.02)
            .label("travel history")
            .on_tap(move || to_history.go(Screen::History))
            .into(),
        );
    }
    parts.push(flat(TEAL_TINT, TEAL.with_alpha(70), 12.0, EdgeInsets::symmetric(14.0, 10.0), row(10.0, vec![
        icon(Icon::Lock, 18.0, TEAL),
        grow(small(&privacy_line(app), INK)),
    ])));
    page(app, Screen::Home, parts)
}

// ---- leaves --------------------------------------------------------------------

/// One day of the calendar.
fn day_cell(app: &Rc<App>, day: Day, kind: DayKind) -> WidgetNode {
    let number = day.civil().2.to_string();
    let today = day == app.today;
    let (fill, ink, weight) = match kind {
        DayKind::Leave => (Some(CORAL), CARD, FontWeight::Bold),
        DayKind::Holiday => (Some(TEAL_TINT), TEAL, FontWeight::Bold),
        DayKind::Weekend => (None, MUTED, FontWeight::Regular),
        DayKind::Work => (None, INK, FontWeight::Medium),
    };
    let mut decoration = BoxDecoration::new().radius(18.0);
    if let Some(fill) = fill {
        decoration = decoration.color(fill);
    }
    if today {
        decoration = decoration.border(Border::new(INK, 1.5));
    }
    let tap = app.clone();
    let what = match kind {
        DayKind::Leave => "leave",
        DayKind::Holiday => "holiday",
        DayKind::Weekend => "weekend",
        DayKind::Work => "working day",
    };
    Press::new(SizedBox::height(44.0).child(Center::new().child(
        Container::new().width(36.0).height(36.0).decoration(decoration).child(Center::new().child(text(&number, 14.0, weight, ink))),
    )))
    .depth(0.12)
    .haptic(None)
    .label(format!("{}, {what}", day.short()))
    .on_tap(move || tap.toggle_leave(day))
    .into()
}

fn month_grid(app: &Rc<App>, year: i32, month: u8) -> WidgetNode {
    let Some(first) = Day::ymd(year, month, 1) else {
        return SizedBox::shrink().into();
    };
    let kinds: Vec<DayKind> = app.saved(|s| (0..i32::from(month_len(year, month))).map(|i| s.me.kind(first.plus(i))).collect());
    let lead = usize::from(first.weekday());
    let mut rows: Vec<WidgetNode> = vec![Flex::row()
        .children(WEEKDAYS.iter().map(|d| grow(Center::new().child(text(d, 11.0, FontWeight::Bold, MUTED)).into())).collect::<Vec<_>>())
        .into()];
    let cells = lead + kinds.len();
    for week in 0..cells.div_ceil(7) {
        let days: Vec<WidgetNode> = (0..7)
            .map(|slot| {
                let index = week * 7 + slot;
                match index.checked_sub(lead).filter(|i| *i < kinds.len()) {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
                    Some(i) => grow(day_cell(app, first.plus(i as i32), kinds[i])),
                    None => grow(SizedBox::height(44.0).into()),
                }
            })
            .collect();
        rows.push(Flex::row().children(days).into());
    }
    stretch(2.0, rows)
}

fn legend(color: Color, fill: Option<Color>, label: &str) -> WidgetNode {
    let mut decoration = BoxDecoration::new().radius(6.0).border(Border::new(color, 1.5));
    if let Some(fill) = fill {
        decoration = decoration.color(fill);
    }
    Flex::row()
        .spacing(6.0)
        .cross_axis_alignment(CrossAxisAlignment::Center)
        .children(vec![Container::new().width(12.0).height(12.0).decoration(decoration).into(), small(label, MUTED)])
        .into()
}

fn leaves(app: &Rc<App>) -> WidgetNode {
    let (year, month) = app.month.get();
    let (left, allowance, weekend, holidays) = app.saved(|s| {
        let from = Day::ymd(year, month, 1).unwrap_or(app.today);
        let to = from.plus(i32::from(month_len(year, month)) - 1);
        let holidays: Vec<String> = s.me.holidays.range(from..=to).map(|(day, name)| format!("{} · {name}", day.short())).collect();
        (s.me.left(year), s.me.allowance, s.me.weekend, holidays)
    });
    let (fewer, more, earlier, later, import) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let step = |by: i32| {
        move |(y, m): &mut (i32, u8)| {
            let index = *y * 12 + i32::from(*m) - 1 + by;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                *y = index.div_euclid(12);
                *m = index.rem_euclid(12) as u8 + 1;
            }
        }
    };
    let mut parts = vec![
        header("Leave calendar", "Tap a working day to take it off. Tap again to give it back."),
        card(row(10.0, vec![
            grow(col(2.0, vec![
                text(&format!("{left} left in {year}"), 17.0, FontWeight::Bold, INK),
                small(&format!("of {allowance} leaves a year"), MUTED),
            ])),
            round(Icon::Minus, "one leave fewer a year", false, move || fewer.change(|s| s.me.allowance = s.me.allowance.saturating_sub(1))),
            round(Icon::Plus, "one leave more a year", false, move || more.change(|s| s.me.allowance = (s.me.allowance + 1).min(60))),
        ])),
        strip(app, 0, Weekend::ALL.iter().map(|rule| {
            let set = app.clone();
            let rule = *rule;
            pill(rule.label(), weekend == rule, move || set.change(|s| s.me.weekend = rule))
        }).collect()),
        card(stretch(8.0, vec![
            row(8.0, vec![
                round(Icon::Back, "earlier month", false, move || earlier.month.update(step(-1))),
                grow(Center::new().child(text(&format!("{} {year}", MONTHS[month as usize - 1]), 17.0, FontWeight::Bold, INK)).into()),
                round(Icon::Forward, "later month", false, move || later.month.update(step(1))),
            ]),
            month_grid(app, year, month),
            row(14.0, vec![
                legend(CORAL, Some(CORAL), "leave"),
                legend(TEAL, Some(TEAL_TINT), "holiday"),
                legend(INK, None, "today"),
            ]),
        ])),
    ];
    parts.extend(note(app));
    if !holidays.is_empty() {
        parts.push(section("holidays this month"));
        parts.push(card(col(6.0, holidays.iter().map(|h| body(h, INK)).collect())));
    }
    parts.push(kbutton("upload a holiday list", Kind::Quiet, move || import.go(Screen::Import)));
    page(app, Screen::Leaves, parts)
}

/// The holiday list: from a file, or pasted.
fn import(app: &Rc<App>) -> WidgetNode {
    if let Some(found) = app.found.get() {
        return found_page(app, &found);
    }
    let count = app.saved(|s| s.me.holidays.len());
    let (upload, add, reset, paste) = (app.clone(), app.clone(), app.clone(), app.clone());
    let can_pick = app.can_pick();
    let mut parts = vec![header("Holiday list", "Use your company's own list, so the breaks are the ones you really have.")];
    parts.extend(note(app));
    if can_pick {
        parts.push(kbutton("upload a PDF or Excel file", Kind::Solid, move || upload.pick_file()));
        parts.push(row(8.0, vec![icon(Icon::Lock, 15.0, TEAL), grow(small("It is read on this device. The file is not sent anywhere.", TEAL))]));
    }
    if can_pick && !app.pasting.get() {
        parts.push(kbutton("paste it instead", Kind::Quiet, move || paste.pasting.set(true)));
    } else {
        parts.push(field(app, "paste", Entry::Lines, "26 Jan 2027, Republic Day\n14/01/2027  Makar Sankranti\n…or the text of a calendar (.ics) file"));
        parts.push(kbutton("add these holidays", if can_pick { Kind::Quiet } else { Kind::Solid }, move || add.take_paste()));
    }
    parts.push(card(row(8.0, vec![
        grow(col(1.0, vec![
            text(&plural(count as u32, "holiday"), 15.0, FontWeight::Bold, INK),
            small("in your calendar now", MUTED),
        ])),
        pill("reset to India 2027", false, move || {
            reset.change(|s| s.me.holidays = crate::leave::Almanac::india_2027("", 0).holidays);
            reset.note.set(Some("back to India's 2027 list. Those that follow the moon can move by a day".to_owned()));
        }),
    ])));
    page(app, Screen::Import, parts)
}

/// What a file was found to say, before it is believed.
fn found_page(app: &Rc<App>, found: &crate::Found) -> WidgetNode {
    const FEW: usize = 5;
    let (instead, also, never, all) = (app.clone(), app.clone(), app.clone(), app.clone());
    let many = found.holidays.len();
    let showing = if found.all || many <= FEW + 1 { many } else { FEW };
    let mut rows: Vec<WidgetNode> = found.holidays[..showing].iter().map(|(day, name)| {
        let (drop, day) = (app.clone(), *day);
        row(8.0, vec![
            grow(col(1.0, vec![
                text(name, 15.0, FontWeight::Bold, INK),
                small(&format!("{} {}", day.short(), day.year()), MUTED),
            ])),
            round(Icon::Close, &format!("leave out {name}"), false, move || drop.drop_found(day)),
        ])
    }).collect();
    if showing < many {
        rows.push(kbutton(&format!("show all {many}"), Kind::Quiet, move || all.found.update(|f| {
            if let Some(f) = f {
                f.all = true;
            }
        })));
    }
    #[allow(clippy::cast_possible_truncation)]
    let title = format!("Found {}", plural(many as u32, "holiday"));
    page(app, Screen::Import, vec![
        header(&title, &format!("in {}. Check them, then use them.", found.file)),
        kbutton("use this list", Kind::Solid, move || instead.use_found(true)),
        card(stretch(10.0, rows)),
        kbutton("add to the holidays I have", Kind::Quiet, move || also.use_found(false)),
        kbutton("not this file", Kind::Quiet, move || never.found.set(None)),
    ])
}

// ---- plan ----------------------------------------------------------------------

/// The days of a break in a row: which are free anyway, which are leave.
fn day_row(app: &Rc<App>, window: &Window) -> WidgetNode {
    let holidays = app.saved(|s| s.me.holidays.range(window.start..=window.end).map(|(d, _)| *d).collect::<Vec<_>>());
    let days = (0..window.days()).map(|i| {
        #[allow(clippy::cast_possible_wrap)]
        let day = window.start.plus(i as i32);
        let (fill, ink) = if window.spend.contains(&day) { (CORAL, CARD) } else if holidays.contains(&day) { (TEAL, CARD) } else { (PAPER, INK) };
        SizedBox::width(28.0)
            .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Center).spacing(1.0).children(vec![
                text(&crate::cal::WEEKDAYS[usize::from(day.weekday())][..1], 10.0, FontWeight::Medium, MUTED),
                Container::new().width(25.0).height(25.0).decoration(BoxDecoration::new().color(fill).radius(12.5)).child(Center::new().child(text(&day.civil().2.to_string(), 12.0, FontWeight::Bold, ink))).into(),
            ]))
            .into()
    });
    strip(app, 1, days.collect())
}

/// One break, with what it is made of.
fn break_card(app: &Rc<App>, window: &Window) -> WidgetNode {
    let mut parts = vec![
        row(8.0, vec![
            grow(text(&format!("{} days off", window.days()), 28.0, FontWeight::Bold, INK)),
            text(&cost_label(window), 14.0, FontWeight::Bold, if window.cost == 0 { TEAL } else { CORAL }),
        ]),
        text(&window.label(), 15.0, FontWeight::Medium, INK),
        day_row(app, window),
    ];
    let mut said = when_each_is(&window.holidays);
    if said.len() > 3 {
        let more = said.len() - 2;
        said.truncate(2);
        said.push(small(&format!("and {more} more"), MUTED));
    }
    parts.push(if said.is_empty() { small("A plain weekend, stretched.", MUTED) } else { col(3.0, said) });
    card(stretch(10.0, parts))
}

fn stops_line(trip: &Trip) -> String {
    trip.stops.iter().map(|s| format!("{} {}d", PLACES[s.place].name, s.days)).collect::<Vec<_>>().join("  →  ")
}

/// Planning, one question at a time: when, and then where.
fn plan(app: &Rc<App>) -> WidgetNode {
    let windows = app.windows();
    let step = if windows.is_empty() { 0 } else { app.step.get().min(1) };
    let turn = app.clone();
    let mut parts = vec![
        text("Plan a break", 24.0, FontWeight::Bold, INK),
        segments(&["When", "Where"], step, move |s| turn.step.set(s)),
    ];
    parts.extend(note(app));
    if step == 0 {
        plan_when(app, &windows, &mut parts);
    } else {
        plan_where(app, &windows[app.picked.get().min(windows.len() - 1)], &mut parts);
    }
    page(app, Screen::Plan, parts)
}

/// When: one break at a time, how many leaves it may cost, whose holidays.
fn plan_when(app: &Rc<App>, windows: &[Window], parts: &mut Vec<WidgetNode>) {
    let (budget, together) = (app.budget.get(), app.together.get());
    let picked = app.picked.get().min(windows.len().saturating_sub(1));
    if let Some(window) = windows.get(picked) {
        let (before, after, choose, flick) = (app.clone(), app.clone(), app.clone(), app.clone());
        let arrows = row(8.0, vec![
            round(Icon::Back, "previous break", false, move || before.flick(-1)),
            grow(Center::new().child(small(&format!("{} of {}", picked + 1, windows.len()), MUTED)).into()),
            round(Icon::Forward, "next break", false, move || after.flick(1)),
        ]);
        parts.push(deck(app, break_card(app, window), Some(arrows), move |by| flick.flick(by)));
        parts.push(kbutton("choose these days", Kind::Solid, move || {
            choose.step.set(1);
            choose.note.set(None);
            choose.show_draft();
        }));
    } else {
        parts.push(card(body(
            if together { "Nobody's free days line up for this many leaves. Try one more." } else { "Nothing that long for this many leaves. Try one more." },
            MUTED,
        )));
    }
    let (fewer, more, upload) = (app.clone(), app.clone(), app.clone());
    let (friends, holidays) = app.saved(|s| (s.friends.len(), s.me.holidays.range(app.today..).count()));
    let mut asks = vec![row(8.0, vec![
        grow(col(1.0, vec![
            text(&if budget == 0 { "No leaves".to_owned() } else { format!("Up to {}", plural(budget, "leave")) }, 15.0, FontWeight::Bold, INK),
            small("to spend on one break", MUTED),
        ])),
        round(Icon::Minus, "spend one leave fewer", false, move || fewer.spend(-1)),
        round(Icon::Plus, "spend one leave more", false, move || more.spend(1)),
    ])];
    if friends > 0 {
        let set = app.clone();
        asks.push(row(8.0, vec![
            grow(text("Free together with your crew", 14.0, FontWeight::Medium, INK)),
            pill(if together { "on" } else { "off" }, together, move || {
                set.together.update(|t| *t = !*t);
                set.picked.set(0);
                set.show_draft();
            }),
        ]));
    }
    #[allow(clippy::cast_possible_truncation)]
    asks.push(row(8.0, vec![
        grow(col(1.0, vec![
            text(&format!("{} ahead", plural(holidays as u32, "holiday")), 15.0, FontWeight::Bold, INK),
            small("use your company's: PDF or Excel", MUTED),
        ])),
        pill(if app.can_pick() { "upload" } else { "add yours" }, false, move || upload.pick_file()),
    ]));
    parts.push(card(stretch(12.0, asks)));
}

/// Where: one plan for those days, and another for a swipe.
fn plan_where(app: &Rc<App>, window: &Window, parts: &mut Vec<WidgetNode>) {
    let trip = app.draft(window);
    let home = app.saved(|s| s.home);
    let wishes = app.wishes();
    let (change, shuffle, swiped, keep, own, moods) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let (kept, kept_window, drawn) = (trip.clone(), window.clone(), trip.clone());
    parts.push(row(8.0, vec![
        grow(col(1.0, vec![
            text(&window.label(), 15.0, FontWeight::Bold, INK),
            small(&format!("{} days · {}", window.days(), cost_label(window)), MUTED),
        ])),
        pill("change", false, move || change.step.set(0)),
    ]));
    let mut plan_card: Vec<WidgetNode> = vec![
        row(8.0, vec![
            grow(col(2.0, vec![
                text(&trip.name, 20.0, FontWeight::Bold, INK),
                small(&format!("{:.0} km round trip", trip.km()), MUTED),
            ])),
            round(Icon::Shuffle, "next idea", false, move || shuffle.shuffle()),
        ]),
        text(&stops_line(&trip), 14.0, FontWeight::Medium, INK),
    ];
    // A phone has no room for the map beside the plan, so the plan carries
    // a picture of it; a laptop has the map itself.
    if !app.wide.get() {
        plan_card.insert(1, fitted(app, 34.0, move |w| picture(Chart::of(View::fit(&drawn.points(), Size::new(w, 190.0), 36.0), Some(&drawn), home), Size::new(w, 190.0))));
    }
    if !trip.crew.is_empty() {
        plan_card.push(small(&format!("with {}", trip.crew.join(", ")), TEAL));
    }
    parts.push(deck(app, card(stretch(10.0, plan_card)), None, move |_| swiped.shuffle()));
    parts.push(kbutton(
        &if window.cost == 0 { "keep this trip".to_owned() } else { format!("keep it and take {}", cost_label(window)) },
        Kind::Solid,
        move || {
            let index = keep.keep(kept.clone(), Some(&kept_window));
            keep.open(index);
        },
    ));
    let (start, days) = (window.start, window.days());
    let open = app.moods.get();
    let mood = match wishes.as_slice() {
        [] => "any mood".to_owned(),
        [one] => format!("mood: {}", one.label()),
        some => format!("{} moods", some.len()),
    };
    parts.push(row(8.0, vec![
        pill(&mood, open || !wishes.is_empty(), move || moods.moods.update(|m| *m = !*m)),
        pill("build my own", false, move || {
            let index = own.keep(Trip::new(home, start, days), None);
            own.open(index);
        }),
    ]));
    if open {
        parts.push(strip(app, 2, Vibe::ALL.iter().map(|vibe| {
            let set = app.clone();
            let vibe = *vibe;
            pill(vibe.label(), wishes.contains(&vibe), move || set.toggle_wish(vibe))
        }).collect()));
    }
}

// ---- map -----------------------------------------------------------------------

fn season_label(season: (u8, u8)) -> String {
    format!("{}–{}", &MONTHS[season.0 as usize - 1][..3], &MONTHS[season.1 as usize - 1][..3])
}

fn place_card(app: &Rc<App>, place: usize) -> WidgetNode {
    let p = &PLACES[place];
    let trip = app.saved(|s| s.trips.get(app.open_trip.get()).cloned());
    let (add, close) = (app.clone(), app.clone());
    let in_trip = trip.as_ref().is_some_and(|t| t.has(place));
    let action = match &trip {
        Some(trip) if in_trip => format!("in “{}”", trip.name),
        Some(trip) => format!("add to “{}”", trip.name),
        None => "start a trip here".to_owned(),
    };
    card(stretch(8.0, vec![
        row(8.0, vec![
            grow(col(2.0, vec![
                text(p.name, 19.0, FontWeight::Bold, INK),
                small(&format!("{} · {} · best {}", p.state, plural(p.days, "day"), season_label(p.season)), MUTED),
            ])),
            round(Icon::Close, "close", false, move || close.spot.set(None)),
        ]),
        small(&p.sights.iter().take(3).copied().collect::<Vec<_>>().join(" · "), INK),
        kbutton(&action, if in_trip { Kind::Quiet } else { Kind::Solid }, move || {
            if in_trip {
                return;
            }
            if add.peek(|s| s.trips.get(add.open_trip.peek()).is_some()) {
                add.edit_trip(|t| {
                    t.add(place);
                });
            } else {
                // No trip yet: one for the best break there is.
                let home = add.peek(|s| s.home);
                let window = add.windows().into_iter().next();
                let start = window.as_ref().map_or(add.today.plus(14), |w| w.start);
                let days = window.map_or(PLACES[place].days + 2, |w| w.days());
                let mut trip = Trip::new(home, start, days);
                trip.name = PLACES[place].name.to_owned();
                trip.add(place);
                let index = add.keep(trip, None);
                add.open_trip.set(index);
            }
        }),
    ]))
}

fn map(app: &Rc<App>) -> WidgetNode {
    let spot = app.spot.get();
    let trip = app.saved(|s| s.trips.get(app.open_trip.get()).cloned());
    let (india, framed, offline) = (app.clone(), app.clone(), app.clone());
    let mut tools = vec![
        pill("all India", false, move || india.frame(None)),
        pill("offline maps", false, move || offline.go(Screen::Offline)),
    ];
    if let Some(trip) = trip.filter(|t| !t.stops.is_empty()) {
        tools.insert(1, pill(&trip.name.clone(), false, move || framed.frame(Some(&trip))));
    }
    let bottom: WidgetNode = match spot {
        Some(place) => place_card(app, place),
        None => flat(CARD.with_alpha(235), EDGE, 12.0, EdgeInsets::symmetric(12.0, 8.0),
            small("Tap a place. The shaded ring is half a day by road from home; the dashed one is a night's journey.", MUTED)),
    };
    let tools = strip(app, 3, tools);
    if app.dom.get() {
        // The map is the canvas behind the page: this is what floats on it,
        // and only these two take the pointer.
        return Flex::column()
            .main_axis_size(MainAxisSize::Max)
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .children(vec![
                Styled::css(if app.wide.get() { "pointer-events:auto;max-width:calc(100% - 170px);" } else { "pointer-events:auto;max-width:100%;" }, tools).into(),
                grow(Styled::empty("").into()),
                Styled::css("pointer-events:auto;max-width:430px;width:100%;", Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).children(vec![bottom])).into(),
            ])
            .into();
    }
    let app = app.clone();
    // On a laptop the map is wide: the card keeps a phone's width.
    LayoutBuilder::new(move |c| {
        Stack::new()
            .fit(StackFit::Expand)
            .children(vec![
                WidgetNode::new(MapView { app: app.clone() }),
                Positioned::new().left(12.0).right(if app.wide.get() { 180.0 } else { 12.0 }).top(8.0).child(tools.clone()).into(),
                Positioned::new().left(12.0).bottom(12.0).width((c.max_width - 24.0).clamp(120.0, 430.0)).child(bottom.clone()).into(),
            ])
            .into()
    })
    .into()
}

// ---- crew ----------------------------------------------------------------------

/// One group: who is in it, when they are free, what it is planning.
fn group_card(app: &Rc<App>, group: &crate::account::GroupView, me: &str) -> WidgetNode {
    if group.locked {
        return card(row(12.0, vec![
            icon(Icon::Lock, 20.0, MUTED),
            grow(col(2.0, vec![
                text("A group you were added to", 15.0, FontWeight::Bold, INK),
                small("Its key is on its way from whoever added you. It opens when they are next online.", MUTED),
            ])),
        ]));
    }
    let mut lines: Vec<WidgetNode> = vec![row(8.0, vec![
        icon(Icon::Crew, 22.0, TEAL),
        grow(col(1.0, vec![
            text(&group.name, 17.0, FontWeight::Bold, INK),
            small(&plural(group.members.len() as u32, "member"), MUTED),
        ])),
    ])];
    for member in &group.members {
        let free = group.free.iter().find(|f| f.name == *member);
        let about = match free {
            _ if member == me => "you".to_owned(),
            Some(friend) => format!("free {} days in {} · {} left", friend.free.iter().filter(|f| **f).count(), friend.year, plural(friend.left, "leave")),
            None => "has not opened the group yet".to_owned(),
        };
        let (drop, id, who) = (app.clone(), group.id.clone(), member.clone());
        lines.push(row(8.0, vec![
            grow(col(1.0, vec![text(&format!("@{member}"), 14.0, FontWeight::Medium, INK), small(&about, MUTED)])),
            round(Icon::Close, &if member == me { "leave the group".to_owned() } else { format!("remove {member}") }, false, move || drop.remove_member(&id, &who)),
        ]));
    }
    for (by, trip) in &group.trips {
        let (take, taken) = (app.clone(), trip.clone());
        let mine = app.saved(|s| s.trips.iter().any(|t| t.stops == trip.stops && t.start == trip.start));
        lines.push(flat(PAPER, EDGE, 10.0, EdgeInsets::symmetric(12.0, 8.0), row(8.0, vec![
            icon(Icon::Pin, 18.0, CORAL),
            grow(col(1.0, vec![
                text(&trip.name, 14.0, FontWeight::Bold, INK),
                small(&format!("from @{by} · {}", trip_line(trip)), MUTED),
            ])),
            if mine { icon(Icon::Check, 18.0, TEAL) } else { round(Icon::Plus, "add to my trips", false, move || {
                let index = take.keep(taken.clone(), None);
                take.open(index);
            }) },
        ])));
    }
    let (add, plan) = (app.clone(), app.clone());
    let (id, planned) = (group.id.clone(), group.clone());
    lines.push(row(8.0, vec![
        grow(kbutton("add the username typed above", Kind::Quiet, move || add.add_member(&id))),
    ]));
    if !group.free.is_empty() {
        lines.push(kbutton("find breaks that suit everyone", Kind::Solid, move || plan.plan_with(&planned)));
    }
    card(stretch(10.0, lines))
}

fn crew(app: &Rc<App>) -> WidgetNode {
    let Some(account) = app.account().filter(|a| a.status.get() == crate::account::Status::SignedIn) else {
        // Looking round without an account: nothing to share through.
        return page(app, Screen::Crew, vec![
            header("Crew", "Plan with family and friends."),
            card(row(12.0, vec![
                icon(Icon::Lock, 22.0, MUTED),
                grow(body("Groups need an account: they are shared through it, sealed so that only the group can read them.", MUTED)),
            ])),
        ]);
    };
    let me = account.username().unwrap_or_default();
    let groups = account.groups.get();
    let (make, again) = (app.clone(), app.clone());
    let mut parts = vec![
        header("Crew", "Plan with family and friends. What a group shares, only the group can read."),
        card(stretch(10.0, vec![
            row(10.0, vec![
                icon(Icon::Lock, 20.0, TEAL),
                grow(col(2.0, vec![
                    text(&format!("Signed in as @{me}"), 16.0, FontWeight::Bold, INK),
                    small(&format!("Your key: {}. Somebody adding you can check it matches.", account.fingerprint().unwrap_or_default()), MUTED),
                ])),
            ]),
            kbutton("check for updates", Kind::Quiet, move || again.refresh()),
        ])),
        card(stretch(10.0, vec![
            col(3.0, vec![
                text("Groups", 16.0, FontWeight::Bold, INK),
                small("Type a name to start a group, or somebody's username to add them to one below.", MUTED),
            ]),
            field(app, "paste", Entry::Line, "a group name, or a username"),
            kbutton("start a group with this name", Kind::Primary, move || make.create_group()),
        ])),
    ];
    if let Some(said) = account.said.get() {
        parts.push(flat(TEAL_TINT, TEAL.with_alpha(90), 12.0, EdgeInsets::symmetric(14.0, 10.0), text(&said, 13.0, FontWeight::Medium, INK)));
    }
    parts.extend(note(app));
    if groups.is_empty() {
        parts.push(card(body("No groups yet. Start one, then add people by username: they see each other's free days (not why) and the trips put to the group.", MUTED)));
    }
    for group in &groups {
        parts.push(group_card(app, group, &me));
    }
    page(app, Screen::Crew, parts)
}

pub(crate) fn sign_in(app: &Rc<App>, status: &crate::account::Status) -> WidgetNode {
    let working = match status {
        crate::account::Status::Working(what) => Some(what.clone()),
        _ => None,
    };
    let said = app.account().and_then(|a| a.said.get());
    let joining = app.joining.get();
    let (turn, enter, look) = (app.clone(), app.clone(), app.clone());
    let mut parts: Vec<WidgetNode> = vec![
        row(10.0, vec![icon(Icon::Compass, 34.0, CORAL), grow(text("travelnn", 30.0, FontWeight::Bold, INK))]),
        segments(&["Sign in", "Create account"], usize::from(joining), move |at| turn.show_joining(at == 1)),
        field(app, "username", Entry::Line, if joining { "choose a username" } else { "username" }),
        field(app, "password", Entry::Secret, if joining { "choose a password, 8 characters or more" } else { "password" }),
    ];
    if joining {
        parts.push(field(app, "again", Entry::Secret, "the same password again"));
    }
    if let Some(what) = working {
        parts.push(flat(TEAL_TINT, TEAL.with_alpha(90), 12.0, EdgeInsets::symmetric(14.0, 12.0), text(&format!("{what}…"), 14.0, FontWeight::Medium, INK)));
    } else {
        parts.push(kbutton(if joining { "create my account" } else { "sign in" }, Kind::Solid, move || enter.sign_in(joining)));
    }
    if let Some(said) = said {
        parts.push(flat(crate::skin().danger.0, crate::skin().danger.2, 12.0, EdgeInsets::symmetric(14.0, 10.0), text(&said, 13.0, FontWeight::Medium, INK)));
    }
    if joining {
        // Said where it can still be acted on: before the password is made.
        parts.push(row(8.0, vec![
            icon(Icon::Lock, 16.0, TEAL),
            grow(small("Keep this password safe. It locks your data, and nobody can reset it for you.", TEAL)),
        ]));
    }
    if app.unreachable.get() {
        parts.push(kbutton("no server here: look round without an account", Kind::Quiet, move || look.preview.set(true)));
    }
    stretch(12.0, parts)
}

/// What the home page says about where things are kept.
fn privacy_line(app: &Rc<App>) -> String {
    if app.account().is_some_and(|a| a.status.get() == crate::account::Status::SignedIn) {
        "Encrypted on this device before it is sent. The server keeps your calendar and trips and cannot read them.".to_owned()
    } else {
        format!("Kept {} only. Nothing is sent anywhere; only map tiles ever use the internet.", crate::HERE)
    }
}

// ---- history -------------------------------------------------------------------

/// What somebody's past trips add up to.
#[derive(Debug, Clone, PartialEq)]
pub struct Travelled {
    pub trips: u32,
    pub days: u32,
    pub places: u32,
    pub states: Vec<&'static str>,
    pub km: f32,
}

impl Travelled {
    #[must_use]
    pub fn of(past: &[(usize, Trip)]) -> Self {
        let mut places: Vec<usize> = past.iter().flat_map(|(_, t)| t.stops.iter().map(|s| s.place)).collect();
        places.sort_unstable();
        places.dedup();
        let mut states: Vec<&'static str> = places.iter().map(|p| PLACES[*p].state).collect();
        states.sort_unstable();
        states.dedup();
        Self {
            trips: past.len() as u32,
            days: past.iter().map(|(_, t)| t.days).sum(),
            places: places.len() as u32,
            states,
            km: past.iter().map(|(_, t)| t.km()).sum(),
        }
    }
}

fn stat(value: &str, label: &str) -> WidgetNode {
    grow(Flex::column().cross_axis_alignment(CrossAxisAlignment::Center).spacing(2.0).children(vec![
        text(value, 22.0, FontWeight::Bold, INK),
        text(label, 11.0, FontWeight::Medium, MUTED),
    ]).into())
}

fn history(app: &Rc<App>) -> WidgetNode {
    let past = app.history();
    let stats = Travelled::of(&past);
    let mut parts = vec![header("Travel history", "The trips you have taken.")];
    if past.is_empty() {
        parts.push(card(body("Nothing yet. A trip moves here the day after it ends.", MUTED)));
        return page(app, Screen::History, parts);
    }
    parts.push(card(Flex::row().main_axis_size(MainAxisSize::Max).children(vec![
        stat(&stats.trips.to_string(), "trips"),
        stat(&stats.days.to_string(), "days away"),
        stat(&stats.places.to_string(), "places"),
        stat(&format!("{:.0}", stats.km), "km"),
    ]).into()));
    parts.push(card(col(4.0, vec![
        text(&plural(stats.states.len() as u32, "state"), 15.0, FontWeight::Bold, INK),
        small(&stats.states.join(" · "), MUTED),
    ])));
    // Everywhere been, on one map.
    let home = app.saved(|s| s.home);
    let mut all = Trip::new(home, app.today, 1);
    for (_, trip) in &past {
        for stop in &trip.stops {
            if !all.has(stop.place) {
                all.stops.push(*stop);
            }
        }
    }
    if !app.wide.get() {
        let drawn = all.clone();
        parts.push(fitted(app, 0.0, move |w| {
            let mut chart = Chart::of(View::fit(&drawn.points(), Size::new(w, 220.0), 36.0), Some(&drawn), home);
            // Places, not a route: the trips were not one journey.
            chart.leaps.clear();
            chart.route.clear();
            chart.visited = drawn.stops.iter().map(|s| s.place).collect();
            picture(chart, Size::new(w, 220.0))
        }));
    }
    parts.push(section("trips"));
    for (index, trip) in &past {
        let (open, index) = (app.clone(), *index);
        parts.push(
            Press::new(card(row(12.0, vec![
                icon(Icon::Check, 20.0, TEAL),
                grow(col(2.0, vec![
                    text(&trip.name, 16.0, FontWeight::Bold, INK),
                    small(&format!("{} {} · {}", trip_line(trip), trip.start.year(), stops_line(trip)), MUTED),
                ])),
                text(&format!("{}d", trip.days), 15.0, FontWeight::Bold, TEAL),
            ])))
            .depth(0.02)
            .label(format!("open {}", trip.name))
            .on_tap(move || open.open(index))
            .into(),
        );
    }
    page(app, Screen::History, parts)
}

// ---- trip ----------------------------------------------------------------------

fn stop_card(app: &Rc<App>, trip: &Trip, index: usize, leg: &Leg) -> WidgetNode {
    let stop = trip.stops[index];
    let place = &PLACES[stop.place];
    let from = if index == 0 { HOMES[trip.home].name } else { PLACES[trip.stops[index - 1].place].name };
    let (less, more, drop) = (app.clone(), app.clone(), app.clone());
    card(stretch(8.0, vec![
        row(8.0, vec![
            Container::new()
                .width(26.0)
                .height(26.0)
                .decoration(BoxDecoration::new().color(CORAL).radius(13.0))
                .child(Center::new().child(text(&(index + 1).to_string(), 13.0, FontWeight::Bold, CARD)))
                .into(),
            grow(col(1.0, vec![text(place.name, 17.0, FontWeight::Bold, INK), small(place.state, MUTED)])),
            round(Icon::Close, &format!("remove {}", place.name), false, move || drop.edit_trip(|t| {
                t.remove(stop.place);
            })),
        ]),
        small(&format!("from {from}: {}", leg.label()), MUTED),
        row(10.0, vec![
            round(Icon::Minus, "a day less", false, move || less.edit_trip(|t| t.nudge(stop.place, -1))),
            text(&plural(stop.days, "day"), 15.0, FontWeight::Bold, INK),
            round(Icon::Plus, "a day more", false, move || more.edit_trip(|t| t.nudge(stop.place, 1))),
        ]),
    ]))
}

fn trip(app: &Rc<App>) -> WidgetNode {
    let Some(trip) = app.saved(|s| s.trips.get(app.open_trip.get()).cloned()) else {
        return page(app, Screen::Trip, vec![header("Trip", "This trip is gone.")]);
    };
    let legs = trip.legs();
    let spare = trip.spare_days();
    let mut parts = vec![col(4.0, vec![
        text(&trip.name, 24.0, FontWeight::Bold, INK),
        body(&format!("{} → {} · {}", trip.start.short(), trip.end().short(), plural(trip.days, "day")), MUTED),
    ])];
    if !trip.crew.is_empty() {
        parts.push(row(8.0, vec![icon(Icon::Crew, 18.0, TEAL), grow(small(&format!("with {}", trip.crew.join(", ")), TEAL))]));
    }
    if !trip.stops.is_empty() {
        let (fill, edge, said) = match spare {
            0 => (TEAL_TINT, TEAL, "Fits your days exactly.".to_owned()),
            #[allow(clippy::cast_sign_loss)]
            n if n > 0 => (TEAL_TINT, TEAL, format!("Fits, with {} to spare.", plural(n as u32, "day"))),
            n => (crate::skin().danger.0, crate::skin().danger.2, format!("{} too long for this break. Drop a stop or shorten one.", plural(n.unsigned_abs(), "day"))),
        };
        parts.push(flat(fill, edge.with_alpha(110), 12.0, EdgeInsets::symmetric(14.0, 10.0), text(&said, 13.0, FontWeight::Medium, INK)));
        let (drawn, home) = (trip.clone(), trip.home);
        if !app.wide.get() {
            parts.push(fitted(app, 0.0, move |w| picture(Chart::of(View::fit(&drawn.points(), Size::new(w, 210.0), 40.0), Some(&drawn), home), Size::new(w, 210.0))));
        }
    } else {
        parts.push(card(body("No stops yet. Add places below, or tap one on the map.", MUTED)));
    }

    for (index, leg) in legs.iter().enumerate().take(trip.stops.len()) {
        parts.push(stop_card(app, &trip, index, leg));
    }

    // Places to add: the nearest to where the trip already is.
    let anchor = trip.stops.last().map_or((HOMES[trip.home].lat, HOMES[trip.home].lon), |s| (PLACES[s.place].lat, PLACES[s.place].lon));
    let mut near: Vec<usize> = (0..PLACES.len()).filter(|i| !trip.has(*i)).collect();
    near.sort_by(|a, b| {
        let far = |i: usize| km_between(anchor, (PLACES[i].lat, PLACES[i].lon));
        far(*a).total_cmp(&far(*b))
    });
    parts.push(section("add a place nearby"));
    parts.push(strip(app, 4, near.iter().take(10).map(|place| {
        let (add, place) = (app.clone(), *place);
        pill(&format!("+ {}", PLACES[place].name), false, move || add.edit_trip(|t| {
            t.add(place);
        }))
    }).collect()));

    if trip.stops.len() > 1 {
        let (tidy, show) = (app.clone(), app.clone());
        let shown = trip.clone();
        parts.push(row(8.0, vec![
            grow(kbutton("shortest route", Kind::Quiet, move || tidy.edit_trip(Trip::tidy))),
            grow(kbutton("open on the map", Kind::Quiet, move || {
                show.go(Screen::Map);
                show.frame(Some(&shown));
            })),
        ]));
    }

    let days = trip.itinerary();
    if !days.is_empty() {
        parts.push(section("day by day"));
    }
    for (index, day) in days.iter().enumerate() {
        let late = index as u32 >= trip.days;
        let mut lines = vec![row(8.0, vec![
            grow(text(&day.title, 16.0, FontWeight::Bold, INK)),
            small(&if late { format!("{} · past your break", day.day.short()) } else { day.day.short() }, if late { CORAL } else { MUTED }),
        ])];
        for entry in &day.entries {
            let (mark, color) = match entry.kind {
                EntryKind::Travel => (Icon::Route, CORAL),
                EntryKind::See => (Icon::Pin, TEAL),
                EntryKind::Free => (Icon::Sun, MUTED),
            };
            lines.push(Flex::row().spacing(10.0).main_axis_size(MainAxisSize::Max).cross_axis_alignment(CrossAxisAlignment::Start).children(vec![
                icon(mark, 16.0, color),
                grow(col(1.0, vec![text(entry.when, 11.0, FontWeight::Bold, MUTED), body(&entry.text, INK)])),
            ]).into());
        }
        parts.push(card(stretch(8.0, lines)));
    }

    let code = share::trip_code(&trip);
    let (copy, delete) = (app.clone(), app.clone());
    let copied = code.clone();
    parts.push(card(stretch(10.0, vec![
        col(3.0, vec![
            text("Share this trip", 16.0, FontWeight::Bold, INK),
            small("Send this code in any chat. Whoever pastes it into their Crew tab gets the trip.", MUTED),
        ]),
        code_block(&code),
        kbutton("copy trip code", Kind::Primary, move || copy.copy(&copied)),
    ])));
    if let Some(account) = app.account().filter(|a| a.status.get() == crate::account::Status::SignedIn) {
        let groups: Vec<_> = account.groups.get().into_iter().filter(|g| !g.locked).collect();
        if !groups.is_empty() {
            parts.push(section("put it to a group"));
            parts.push(strip(app, 1, groups.iter().map(|group| {
                let (share, id) = (app.clone(), group.id.clone());
                pill(&group.name, false, move || share.share_trip(&id))
            }).collect()));
        }
        if let Some(said) = account.said.get() {
            parts.push(flat(TEAL_TINT, TEAL.with_alpha(90), 12.0, EdgeInsets::symmetric(14.0, 10.0), text(&said, 13.0, FontWeight::Medium, INK)));
        }
    }
    parts.extend(note(app));
    parts.push(kbutton("delete this trip", Kind::Danger, move || delete.delete_trip()));
    page(app, Screen::Trip, parts)
}

// ---- offline -------------------------------------------------------------------

/// A thin progress bar, `fraction` of whatever width it is given.
fn bar(fraction: f32) -> WidgetNode {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let filled = (fraction.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let mut parts: Vec<WidgetNode> = Vec::new();
    if filled > 0 {
        parts.push(Flexible::expanded(filled).child(Container::new().color(TEAL)).into());
    }
    if filled < 1000 {
        parts.push(Flexible::expanded(1000 - filled).child(Container::new().color(EDGE)).into());
    }
    SizedBox::height(6.0).child(Flex::row().cross_axis_alignment(CrossAxisAlignment::Stretch).children(parts)).into()
}

fn region_card(app: &Rc<App>, region: usize, detail: Detail) -> WidgetNode {
    let r = &REGIONS[region];
    let size = format!("{} tiles · about {} MB", pack_count(r, detail), pack_megabytes(r, detail));
    let (get, drop) = (app.clone(), app.clone());
    match app.pack_state(region, detail) {
        PackState::NotAsked => card(row(10.0, vec![
            grow(col(2.0, vec![text(r.name, 15.0, FontWeight::Bold, INK), small(&size, MUTED)])),
            round(Icon::Download, &format!("download {}", r.name), false, move || {
                get.download(region, detail);
            }),
        ])),
        PackState::Coming(progress) => card(stretch(8.0, vec![
            row(10.0, vec![
                grow(col(2.0, vec![
                    text(r.name, 15.0, FontWeight::Bold, INK),
                    small(&format!("{} of {} tiles", progress.done + progress.failed, progress.total), TEAL),
                ])),
                round(Icon::Close, &format!("stop {}", r.name), false, move || drop.forget(region, detail)),
            ]),
            bar(progress.fraction()),
        ])),
        PackState::Kept(progress) => {
            let said = match progress {
                Some(p) if p.failed > 0 => format!("on this phone · {} tiles could not be fetched", p.failed),
                _ => "on this phone".to_owned(),
            };
            card(row(10.0, vec![
                icon(Icon::Check, 20.0, TEAL),
                grow(col(2.0, vec![text(r.name, 15.0, FontWeight::Bold, INK), small(&said, TEAL)])),
                round(Icon::Close, &format!("remove {}", r.name), false, move || drop.forget(region, detail)),
            ]))
        }
    }
}

fn offline(app: &Rc<App>) -> WidgetNode {
    let detail = Detail::ALL[app.detail.get().min(2)];
    let url = app.saved(|s| s.tile_url.clone());
    let set = app.clone();
    let mut parts = vec![
        header("Offline maps", "What the map can show with no network."),
        flat(TEAL_TINT, TEAL.with_alpha(90), 12.0, EdgeInsets::symmetric(14.0, 12.0), row(10.0, vec![
            icon(Icon::Check, 20.0, TEAL),
            grow(col(2.0, vec![
                text("Built-in map: always on this phone", 14.0, FontWeight::Bold, INK),
                small("India's outline, every place and your routes are part of the app. They need no download and no network.", INK),
            ])),
        ])),
        card(stretch(10.0, vec![
            col(3.0, vec![
                text("Detail tiles", 16.0, FontWeight::Bold, INK),
                small("Streets and terrain come from a tile server you choose, a region at a time. The app ships without one: public OpenStreetMap servers do not allow bulk downloads.", MUTED),
                small(&url.map_or_else(|| "No tile server set.".to_owned(), |u| format!("Using {u}")), TEAL),
            ]),
            field(app, "paste", Entry::Line, "http://your-server/{z}/{x}/{y}.png"),
            kbutton("use this server", Kind::Primary, move || {
                let url = set.paste.peek().text;
                set.set_tile_url(&url);
            }),
        ])),
    ];
    parts.extend(note(app));
    parts.push(section("how much detail"));
    parts.push(strip(app, 5, Detail::ALL.iter().enumerate().map(|(index, d)| {
        let set = app.clone();
        pill(d.label(), *d == detail, move || set.detail.set(index))
    }).collect()));
    parts.push(section("regions"));
    for region in 0..REGIONS.len() {
        parts.push(region_card(app, region, detail));
    }
    page(app, Screen::Offline, parts)
}

// ---- the shell -----------------------------------------------------------------

/// One screen's body.
#[must_use]
pub fn screen_view(app: &Rc<App>, screen: Screen) -> WidgetNode {
    match screen {
        Screen::Home => home(app),
        Screen::Leaves => leaves(app),
        Screen::Plan => plan(app),
        Screen::Map => map(app),
        Screen::Crew => crew(app),
        Screen::Trip => trip(app),
        Screen::Offline => offline(app),
        Screen::Import => import(app),
        Screen::History => history(app),
    }
}

/// A screen that rebuilds itself when what it reads changes, and nothing
/// around it.
#[derive(Debug)]
pub(crate) struct Body {
    pub(crate) app: Rc<App>,
    pub(crate) screen: Screen,
}

impl Widget for Body {
    fn debug_name(&self) -> &'static str {
        "Body"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        screen_view(&self.app, self.screen)
    }
}
vieww::widget::widget_node_from!(Body);

/// The tab bar: five tabs that sink and tick, and a mark that slides to the
/// one showing.
fn tab_bar(app: &Rc<App>, showing: usize, inset: f32) -> WidgetNode {
    let tabs: Vec<WidgetNode> = TABS
        .iter()
        .enumerate()
        .map(|(index, &to)| {
            let go = app.clone();
            let color = if index == showing { CORAL } else { MUTED };
            grow(
                Press::new(Padding::new(EdgeInsets::only(0.0, 3.0, 0.0, 0.0)).child(Center::new().child(Flex::column().main_axis_size(MainAxisSize::Min).spacing(3.0).cross_axis_alignment(CrossAxisAlignment::Center).children(vec![
                    icon(to.icon(), 22.0, color),
                    Text::new(to.name().to_owned()).style(style(11.0, FontWeight::Medium, color, 0.2)).into(),
                ]))))
                .label(to.name())
                .on_tap(move || go.go(to))
                .into(),
            )
        })
        .collect();
    #[allow(clippy::cast_precision_loss)]
    let mark = Sprung::new(showing as f32).feel(Feel::Snappy).build(|at| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let before = (at.clamp(0.0, 4.0) * 1000.0).round() as u16;
        let mut parts: Vec<WidgetNode> = Vec::new();
        if before > 0 {
            parts.push(Flexible::expanded(before).child(SizedBox::shrink()).into());
        }
        parts.push(
            Flexible::expanded(1000)
                .child(Container::new().height(3.0).color(CORAL))
                .into(),
        );
        if before < 4000 {
            parts.push(Flexible::expanded(4000 - before).child(SizedBox::shrink()).into());
        }
        SizedBox::height(3.0).child(Flex::row().children(parts)).into()
    });
    Container::new()
        .decoration(BoxDecoration::new().color(CARD).border(Border::new(EDGE, 1.0)))
        .padding(EdgeInsets::only(0.0, 0.0, 0.0, inset))
        .child(SizedBox::height(62.0).child(Stack::new().fit(StackFit::Expand).children(vec![
            Flex::row().children(tabs).into(),
            Positioned::new().left(0.0).right(0.0).top(0.0).child(mark).into(),
        ])))
        .into()
}

/// A pushed screen: a way back above its body.
fn pushed(app: &Rc<App>, screen: Screen, top: f32, bottom: f32) -> WidgetNode {
    let back = app.clone();
    Container::new()
        .color(PAPER)
        .padding(EdgeInsets::only(0.0, top, 0.0, bottom))
        .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).children(vec![
            Align::new(Alignment::CENTER_LEFT)
                .child(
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
            grow(WidgetNode::new(Body { app: app.clone(), screen })),
        ]))
        .into()
}

/// The laptop's navigation: a rail down the left edge.
pub(crate) fn rail(app: &Rc<App>, showing: usize) -> WidgetNode {
    let mut items: Vec<WidgetNode> = vec![
        Container::new().padding(EdgeInsets::only(0.0, 18.0, 0.0, 14.0)).child(Center::new().child(icon(Icon::Compass, 32.0, CORAL))).into(),
    ];
    for (index, &to) in TABS.iter().enumerate() {
        let go = app.clone();
        let on = index == showing;
        let color = if on { CORAL } else { MUTED };
        let mut plate = BoxDecoration::new().radius(14.0);
        if on {
            plate = plate.color(crate::skin().accent_tint);
        }
        items.push(
            Press::new(Container::new().padding(EdgeInsets::symmetric(10.0, 3.0)).child(
                Container::new().height(62.0).decoration(plate).child(Center::new().child(
                    Flex::column().spacing(4.0).cross_axis_alignment(CrossAxisAlignment::Center).children(vec![
                        icon(to.icon(), 24.0, color),
                        Text::new(to.name().to_owned()).style(style(12.0, FontWeight::Medium, color, 0.2)).into(),
                    ]),
                )),
            ))
            .label(to.name())
            .on_tap(move || go.go(to))
            .into(),
        );
    }
    items.push(grow(SizedBox::shrink().into()));
    items.push(
        Container::new()
            .padding(EdgeInsets::only(6.0, 0.0, 6.0, 16.0))
            .child(Flex::column().spacing(4.0).cross_axis_alignment(CrossAxisAlignment::Center).children(vec![
                icon(Icon::Lock, 18.0, TEAL),
                // Signed in, the data is on the server, sealed; otherwise it never leaves.
                text(if app.account().is_some_and(|a| a.status.get() == crate::account::Status::SignedIn) { "encrypted" } else { "stays here" }, 11.0, FontWeight::Medium, TEAL),
            ]))
            .into(),
    );
    Container::new()
        .decoration(BoxDecoration::new().color(CARD).border(Border::new(EDGE, 1.0)))
        .child(Flex::column().main_axis_size(MainAxisSize::Max).cross_axis_alignment(CrossAxisAlignment::Stretch).children(items))
        .into()
}

/// The width of the laptop's rail, and of the column beside it.
pub(crate) const RAIL: f32 = 96.0;

pub(crate) fn column_width(width: f32) -> f32 {
    (width * 0.32).clamp(400.0, 500.0)
}

/// The laptop layout (16:9 and wider): the rail, the tab showing as a
/// column, and the map beside it all the time — a plan and its map are read
/// together rather than a tab apart. On the Map tab the map takes it all.
/// A pushed screen slides over the column and leaves the map in view.
fn wide(app: &Rc<App>, current: Screen, showing: usize, closing: bool, width: f32) -> WidgetNode {
    let column = column_width(width);
    let tab = TABS[showing];
    let mut panes: Vec<WidgetNode> = vec![SizedBox::width(RAIL).child(rail(app, showing)).into()];
    if tab != Screen::Map {
        panes.push(
            SizedBox::width(column)
                .key(tab.name())
                .child(Container::new().padding(EdgeInsets::only(0.0, 8.0, 0.0, 0.0)).child(WidgetNode::new(Body { app: app.clone(), screen: tab })))
                .into(),
        );
    }
    panes.push(grow(WidgetNode::new(Body { app: app.clone(), screen: Screen::Map })));
    let base: WidgetNode = Container::new()
        .color(PAPER)
        .child(Flex::row().cross_axis_alignment(CrossAxisAlignment::Stretch).children(panes))
        .into();
    let mut layers = vec![base];
    if !current.is_tab() {
        let gone = app.clone();
        layers.push(
            Positioned::new()
                .left(RAIL)
                .top(0.0)
                .bottom(0.0)
                .width(column)
                .key(current.name())
                .child(Clip::rect().child(
                    Swipe::new(Toward::Right, pushed(app, current, 6.0, 0.0))
                        .scrim(Color::rgba(0x1B, 0x2A, 0x41, 60))
                        .closing(closing)
                        .on_dismiss(move || gone.dismissed()),
                ))
                .into(),
        );
    }
    if signed_in(app).is_some() {
        layers.push(Positioned::new().right(12.0).top(10.0).child(log_out(app)).into());
    }
    Stack::new().fit(StackFit::Expand).children(layers).into()
}

/// The phone layout: the tabs as pages side by side, the tab bar under them,
/// and a pushed screen sliding over both.
fn narrow(app: &Rc<App>, current: Screen, showing: usize, closing: bool, metrics: &ViewMetrics) -> WidgetNode {
    let safe = metrics.safe_area;
    let (top, bottom) = (safe.top + 6.0, safe.bottom);
    let typing = metrics.keyboard_is_visible();
    let (for_pages, for_swipe) = (app.clone(), app.clone());
    let pages = Pager::new(TABS.len(), showing, move |index| WidgetNode::new(Body { app: for_pages.clone(), screen: TABS[index] }))
        .on_page(move |index| for_swipe.go(TABS[index]));
    let base: WidgetNode = Container::new()
        .color(PAPER)
        .padding(EdgeInsets::only(0.0, top, 0.0, metrics.view_insets.bottom))
        .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).children(vec![
            signed_in(app).map_or_else(|| SizedBox::shrink().into(), |who| account_bar(app, &who)),
            grow(pages.into()),
            if typing { SizedBox::shrink().into() } else { tab_bar(app, showing, bottom) },
        ]))
        .into();
    let mut layers = vec![base];
    if !current.is_tab() {
        let gone = app.clone();
        layers.push(
            Positioned::fill()
                .key(current.name())
                .child(
                    Swipe::new(Toward::Right, pushed(app, current, top, bottom.max(metrics.view_insets.bottom)))
                        .scrim(Color::rgba(0x1B, 0x2A, 0x41, 110))
                        .closing(closing)
                        .on_dismiss(move || gone.dismissed()),
                )
                .into(),
        );
    }
    Stack::new().fit(StackFit::Expand).children(layers).into()
}

/// Whether a surface this size gets the laptop layout: wide, and wider than
/// it is tall by a margin, so a tablet held upright stays a big phone.
#[must_use]
pub fn is_wide(size: Size) -> bool {
    size.width >= 900.0 && size.width >= size.height * 1.25
}

/// The shell: the phone layout or the laptop one, by the room there is.
#[derive(Debug)]
struct Shell {
    app: Rc<App>,
}

impl Widget for Shell {
    fn debug_name(&self) -> &'static str {
        "TravelnnShell"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let app = self.app.clone();
        let current = app.screen.get();
        let showing = match TABS.iter().position(|t| *t == current) {
            Some(index) => {
                app.set_tab(index);
                index
            }
            None => app.tab(),
        };
        let closing = app.is_closing();
        let metrics = ctx.inherit_or(ViewMetrics::default());
        // Nothing of the app until the person has signed in.
        if let Some(status) = app.gate() {
            return Container::new()
                .color(PAPER)
                .padding(EdgeInsets::only(20.0, metrics.safe_area.top + 48.0, 20.0, 20.0))
                .child(Align::new(Alignment::TOP_CENTER).child(
                    Constrained::new(vieww::foundation::Constraints::loose(Size::new(400.0, f32::INFINITY))).child(sign_in(&app, &status)),
                ))
                .into();
        }
        LayoutBuilder::new(move |c| {
            let wide_now = is_wide(Size::new(c.max_width, c.max_height));
            app.wide.set(wide_now);
            if wide_now {
                wide(&app, current, showing, closing, c.max_width)
            } else {
                narrow(&app, current, showing, closing, &metrics)
            }
        })
        .into()
    }
}
vieww::widget::widget_node_from!(Shell);

pub(crate) fn shell(app: &Rc<App>) -> WidgetNode {
    WidgetNode::new(Shell { app: app.clone() })
}
