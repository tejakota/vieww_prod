//! The shared shell and design system of the Strand prototypes' websites.
//!
//! A prototype is a model and a set of screens. Everything around them lives
//! here: the building blocks the screens are made of (panels, pills, charts,
//! avatars, icons, draggable and slidable pieces), the sign-in screen with
//! its live preview, the navigation, the light and dark themes, and the
//! start-up code. It is built on vieww's DOM backend, so the browser lays out
//! and draws real HTML; the look is in `web/strand.css`, the pointer gestures
//! in `web/strand.js`.
//!
//! A prototype supplies a [`Spec`] and calls [`start`].

use std::rc::Rc;

use vieww::foundation::{Color, FontWeight};
use vieww::prelude::*;
use vieww_platform_web_dom::{Styled, Tag};

// ---------- colour tokens ----------
// Each constant is the light theme's value. In the page every one of them is
// written as a CSS variable (see `install_tokens`), which the stylesheet
// redefines for the dark theme.
pub const INK: Color = Color::rgb(0x15, 0x1B, 0x33);
pub const MUTED: Color = Color::rgb(0x5A, 0x63, 0x82);
pub const BRAND: Color = Color::rgb(0x33, 0x40, 0xD8);
/// Text on the brand colour.
pub const ON_BRAND: Color = Color::rgb(0xFF, 0xFF, 0xFF);
pub const GOOD: Color = Color::rgb(0x1E, 0x9E, 0x62);
pub const WARN: Color = Color::rgb(0xB8, 0x74, 0x00);
pub const BAD: Color = Color::rgb(0xD1, 0x34, 0x45);
/// Three category colours; a prototype decides what they stand for.
pub const C1: Color = Color::rgb(0x2F, 0x6B, 0xEB);
pub const C2: Color = Color::rgb(0x0E, 0x9F, 0x9A);
pub const C3: Color = Color::rgb(0x5E, 0x8C, 0x2A);
/// Text on the navigation rail and the sign-in stage, which stay dark in
/// both themes.
pub const RAIL_INK: Color = Color::rgb(0xC9, 0xCF, 0xEE);
pub const RAIL_HI: Color = Color::rgb(0xFF, 0xFF, 0xFD);

/// Tell the DOM backend which colours are theme variables. Call once before
/// building any widget.
pub fn install_tokens() {
    vieww_platform_web_dom::set_color_tokens(&[
        (INK, "ink"),
        (MUTED, "muted"),
        (BRAND, "brand"),
        (ON_BRAND, "on-brand"),
        (GOOD, "good"),
        (WARN, "warn"),
        (BAD, "bad"),
        (C1, "c1"),
        (C2, "c2"),
        (C3, "c3"),
        (RAIL_INK, "rail-ink"),
        (RAIL_HI, "rail-hi"),
    ]);
}

/// A status or category, as a colour pair the stylesheet defines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Good,
    Warn,
    Bad,
    Info,
    C1,
    C2,
    C3,
}

impl Tone {
    #[must_use]
    pub const fn class(self) -> &'static str {
        match self {
            Self::Plain => "tone-plain",
            Self::Good => "tone-good",
            Self::Warn => "tone-warn",
            Self::Bad => "tone-bad",
            Self::Info => "tone-info",
            Self::C1 => "tone-c1",
            Self::C2 => "tone-c2",
            Self::C3 => "tone-c3",
        }
    }

    #[must_use]
    pub const fn ink(self) -> Color {
        match self {
            Self::Plain => INK,
            Self::Good => GOOD,
            Self::Warn => WARN,
            Self::Bad => BAD,
            Self::Info => BRAND,
            Self::C1 => C1,
            Self::C2 => C2,
            Self::C3 => C3,
        }
    }
}

// ---------- layout ----------
pub fn txt(s: impl Into<String>, size: f32, color: Color) -> Text {
    Text::new(s).size(size).color(color)
}

/// A heading: the text face, bold and slightly tightened.
pub fn display(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    Styled::class("display", txt(s, size, color).weight(FontWeight::Bold)).into()
}

pub fn strong(s: impl Into<String>, size: f32) -> WidgetNode {
    txt(s, size, INK).weight(FontWeight::Medium).into()
}

pub fn muted(s: impl Into<String>) -> WidgetNode {
    txt(s, 13.5, MUTED).into()
}

pub fn col(children: Vec<WidgetNode>, gap: f32) -> WidgetNode {
    Flex::column()
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .main_axis_size(MainAxisSize::Min)
        .spacing(gap)
        .children(children)
        .into()
}

pub fn row(children: Vec<WidgetNode>, gap: f32) -> WidgetNode {
    Flex::row().spacing(gap).children(children).into()
}

/// A row of controls that wraps onto further lines when it runs out of room.
pub fn wrap(children: Vec<WidgetNode>, gap: f32) -> WidgetNode {
    Styled::css(
        format!("flex-wrap:wrap;row-gap:{gap}px"),
        row(children, gap),
    )
    .into()
}

/// A flexible cell: an element of its own, so that what is put in it keeps
/// its own sizing rules.
pub fn fill(child: impl Into<WidgetNode>) -> WidgetNode {
    Flexible::expanded(1)
        .child(Styled::css(
            "min-width:0;display:flex;flex-direction:column",
            Styled::block(
                "flex:1 1 auto;display:flex;flex-direction:column;min-width:0",
                child,
            ),
        ))
        .into()
}

/// An element of its own, with a class from the stylesheet, around `child`.
pub fn boxed(class: impl Into<String>, child: impl Into<WidgetNode>) -> WidgetNode {
    Styled::block("", child).with(class).into()
}

/// The same, with inline declarations too (a position, a custom property).
pub fn boxed_css(
    class: impl Into<String>,
    css: impl Into<String>,
    child: impl Into<WidgetNode>,
) -> WidgetNode {
    Styled::block(css, child).with(class).into()
}

/// A class added to `child`'s own element.
pub fn cls(class: impl Into<String>, child: impl Into<WidgetNode>) -> WidgetNode {
    Styled::class(class, child).into()
}

/// An element with nothing in it: a dot, a line, a picture from the stylesheet.
pub fn leaf(class: impl Into<String>) -> WidgetNode {
    Styled::empty_class(class).into()
}

pub fn leaf_css(class: impl Into<String>, css: impl Into<String>) -> WidgetNode {
    Styled::empty(css).with(class).into()
}

/// An icon from the set in `web/icons.css`, in the colour of the text around it.
pub fn icon(name: &str) -> WidgetNode {
    leaf(format!("ic ic-{name}"))
}

pub fn icon_sized(name: &str, px: f32, color: Color) -> WidgetNode {
    leaf_css(
        format!("ic ic-{name}"),
        format!(
            "font-size:{px}px;color:{}",
            vieww_platform_web_dom::style::css_color(color)
        ),
    )
}

fn control(node: WidgetNode, class: impl Into<String>) -> WidgetNode {
    Styled::css("flex:none", node).with(class).into()
}

// ---------- components ----------

/// A surface that groups related content.
pub fn panel(children: Vec<WidgetNode>) -> WidgetNode {
    boxed("panel", col(children, 14.0))
}

/// A panel with a heading and something at the right of it.
pub fn section(
    title: &str,
    trailing: Vec<WidgetNode>,
    mut children: Vec<WidgetNode>,
) -> WidgetNode {
    let mut head = vec![fill(display(title, 18.0, INK))];
    head.extend(trailing);
    children.insert(0, row(head, 10.0));
    panel(children)
}

pub fn pill(s: &str, tone: Tone) -> WidgetNode {
    control(
        boxed(
            format!("pill {}", tone.class()),
            txt(s, 12.5, tone.ink()).weight(FontWeight::Medium),
        ),
        "",
    )
}

/// A pill with a dot that pulses: something happening now.
pub fn live_pill(s: &str, tone: Tone) -> WidgetNode {
    control(
        boxed(
            format!("pill live {}", tone.class()),
            row(
                vec![
                    leaf("dot"),
                    txt(s, 12.5, tone.ink()).weight(FontWeight::Medium).into(),
                ],
                6.0,
            ),
        ),
        "",
    )
}

/// The result of an action, with an icon that says how it went.
pub fn banner(s: &str, tone: Tone) -> WidgetNode {
    let glyph = match tone {
        Tone::Good => "circle-check",
        Tone::Bad => "triangle-alert",
        Tone::Warn => "clock",
        _ => "sparkles",
    };
    boxed(
        format!("banner {}", tone.class()),
        row(
            vec![icon_sized(glyph, 18.0, tone.ink()), fill(txt(s, 14.5, INK))],
            10.0,
        ),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Quiet,
}

pub fn btn(
    text: &str,
    glyph: Option<&'static str>,
    kind: Kind,
    on_tap: impl Fn() + 'static,
) -> WidgetNode {
    let text = text.to_owned();
    let node: WidgetNode = Pressable::new(move |_p: f32| {
        let fg = if kind == Kind::Primary { ON_BRAND } else { INK };
        let mut cells = Vec::new();
        if let Some(g) = glyph {
            cells.push(icon_sized(g, 16.0, fg));
        }
        cells.push(
            txt(text.clone(), 14.0, fg)
                .weight(FontWeight::Medium)
                .into(),
        );
        boxed(
            if kind == Kind::Primary {
                "btn btn-primary"
            } else {
                "btn btn-quiet"
            },
            row(cells, 7.0),
        )
    })
    .on_tap(on_tap)
    .into();
    control(node, "press")
}

pub fn chip(text: &str, on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let text = text.to_owned();
    let node: WidgetNode = Pressable::new(move |_p: f32| {
        boxed(
            if on { "chip on" } else { "chip" },
            txt(text.clone(), 13.0, if on { ON_BRAND } else { INK }).weight(FontWeight::Medium),
        )
    })
    .on_tap(on_tap)
    .into();
    control(node, "press")
}

/// A list row: title and detail on the left, status or actions on the right.
pub fn item(title: &str, detail: &str, trailing: Vec<WidgetNode>) -> WidgetNode {
    let mut left = vec![strong(title, 15.0)];
    if !detail.is_empty() {
        left.push(muted(detail));
    }
    let mut cells = vec![fill(col(left, 2.0))];
    cells.extend(trailing);
    cls("item", row(cells, 10.0))
}

/// The same with something in front: an avatar, an icon.
pub fn item_led(
    lead: WidgetNode,
    title: &str,
    detail: &str,
    trailing: Vec<WidgetNode>,
) -> WidgetNode {
    let mut left = vec![strong(title, 15.0)];
    if !detail.is_empty() {
        left.push(muted(detail));
    }
    let mut cells = vec![lead, fill(col(left, 2.0))];
    cells.extend(trailing);
    cls("item", row(cells, 12.0))
}

pub fn divider() -> WidgetNode {
    leaf("rule")
}

/// Rows of `cols` equal cells.
pub fn grid(items: Vec<WidgetNode>, cols: usize, gap: f32) -> WidgetNode {
    let mut rows = Vec::new();
    let mut it = items.into_iter().peekable();
    while it.peek().is_some() {
        let mut cells = Vec::new();
        for _ in 0..cols {
            cells.push(fill(it.next().unwrap_or_else(|| SizedBox::shrink().into())));
        }
        rows.push(
            Flex::row()
                .spacing(gap)
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .children(cells)
                .into(),
        );
    }
    col(rows, gap)
}

/// A number in the display face. It counts up when its screen opens.
pub fn count(value: &str, size: f32, color: Color) -> WidgetNode {
    Styled::class(
        "display count",
        txt(value, size, color).weight(FontWeight::Bold),
    )
    .into()
}

/// Initials on a disc whose colour is picked from the name.
pub fn avatar(name: &str, px: f32) -> WidgetNode {
    let initials: String = name
        .split(' ')
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect();
    let hue = name
        .bytes()
        .fold(0_u32, |h, b| (h * 31 + u32::from(b)) % 360);
    boxed_css(
        "avatar",
        format!("--h:{hue};width:{px}px;height:{px}px"),
        txt(initials, px * 0.38, ON_BRAND).weight(FontWeight::Bold),
    )
}

/// A meter: `ratio` of the width filled.
pub fn bar(ratio: f32, tone: Tone) -> WidgetNode {
    let width = (ratio.clamp(0.0, 1.0) * 100.0).round();
    boxed(
        "meter",
        leaf_css(
            format!("meter-fill {}", tone.class()),
            format!("width:{width}%"),
        ),
    )
}

/// A ring filled to `ratio`, with something in the middle.
pub fn ring(ratio: f32, tone: Tone, px: f32, middle: WidgetNode) -> WidgetNode {
    boxed_css(
        format!("ring {}", tone.class()),
        format!(
            "--p:{:.1};width:{px}px;height:{px}px",
            ratio.clamp(0.0, 1.0) * 100.0
        ),
        boxed("ring-hole", middle),
    )
}

/// A column chart. `highlight` is the column drawn in the brand colour.
pub fn columns(values: &[(&str, f32)], highlight: usize, height: f32) -> WidgetNode {
    let top = values.iter().map(|v| v.1).fold(1.0_f32, f32::max);
    let cells: Vec<WidgetNode> = values
        .iter()
        .enumerate()
        .map(|(i, (name, v))| {
            fill(col(
                vec![
                    boxed_css(
                        "col-well",
                        format!("height:{height}px"),
                        leaf_css(
                            if i == highlight {
                                "col-bar on"
                            } else {
                                "col-bar"
                            },
                            format!(
                                "height:{:.1}%;animation-delay:{}ms",
                                v / top * 100.0,
                                i * 45
                            ),
                        ),
                    ),
                    cls("center", txt(*name, 12.0, MUTED)),
                ],
                6.0,
            ))
        })
        .collect();
    cls("columns", row(cells, 8.0))
}

/// An area chart of evenly spaced values.
pub fn area(values: &[f32], height: f32) -> WidgetNode {
    let top = values.iter().copied().fold(1.0_f32, f32::max) * 1.12;
    let n = (values.len().max(2) - 1) as f32;
    let mut poly = String::from("0% 100%");
    for (i, v) in values.iter().enumerate() {
        poly.push_str(&format!(
            ", {:.2}% {:.2}%",
            i as f32 / n * 100.0,
            100.0 - v / top * 100.0
        ));
    }
    poly.push_str(", 100% 100%");
    boxed_css(
        "area",
        format!("height:{height}px"),
        leaf_css("area-fill", format!("clip-path:polygon({poly})")),
    )
}

/// A donut of shares, with something in the hole.
pub fn donut(parts: &[(f32, Tone)], px: f32, middle: WidgetNode) -> WidgetNode {
    let total: f32 = parts.iter().map(|p| p.0).sum::<f32>().max(0.001);
    let mut at = 0.0;
    let mut stops = Vec::new();
    for (v, tone) in parts {
        let to = at + v / total * 100.0;
        let color = vieww_platform_web_dom::style::css_color(tone.ink());
        stops.push(format!("{color} {at:.2}% {to:.2}%"));
        at = to;
    }
    boxed_css(
        "donut",
        format!(
            "background:conic-gradient({});width:{px}px;height:{px}px",
            stops.join(",")
        ),
        boxed("ring-hole", middle),
    )
}

/// A key for a chart: a dot of the tone's colour and a label.
pub fn legend(label: &str, tone: Tone) -> WidgetNode {
    row(
        vec![
            leaf(format!("key {}", tone.class())),
            txt(label, 13.0, MUTED).into(),
        ],
        6.0,
    )
}

/// A task row with a tick box the whole row toggles.
pub fn tick(text: &str, on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let text = text.to_owned();
    let node: WidgetNode = Pressable::new(move |_p: f32| {
        row(
            vec![
                boxed(if on { "tick on" } else { "tick" }, icon("check")),
                fill(cls(
                    if on { "struck on" } else { "struck" },
                    txt(text.clone(), 15.0, if on { MUTED } else { INK }),
                )),
            ],
            12.0,
        )
    })
    .on_tap(on_tap)
    .into();
    cls("tick-row press", node)
}

/// An on/off switch; the knob slides with a CSS transition.
pub fn toggle(on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    Pressable::new(move |_p: f32| boxed(if on { "toggle on" } else { "toggle" }, leaf("knob")))
        .on_tap(on_tap)
        .into()
}

/// Something the reader can pick up and drop on a [`drop_zone`]. The page's
/// script reports the pair to [`Spec::action`] as `("drop", id, zone)`.
pub fn draggable(id: usize, child: impl Into<WidgetNode>) -> WidgetNode {
    Tag::new("div", Styled::block("", child).with("draggable"))
        .attr("data-drag", id.to_string())
        .into()
}

pub fn drop_zone(id: usize, class: &str, child: impl Into<WidgetNode>) -> WidgetNode {
    Tag::new(
        "div",
        Styled::block("", child).with(format!("drop {class}")),
    )
    .attr("data-drop", id.to_string())
    .into()
}

/// A track with a knob to drag to the far end; reported to [`Spec::action`]
/// as `("slide", id, 0)`. Enter or Space on it does the same.
pub fn slider(id: usize, text: &str) -> WidgetNode {
    Tag::new(
        "div",
        Styled::block(
            "",
            Stack::new().children(children![
                Styled::class(
                    "slide-label",
                    txt(text, 15.0, MUTED).weight(FontWeight::Medium)
                ),
                boxed("slide-knob", icon("arrow-right")),
            ]),
        )
        .with("slide"),
    )
    .label(text)
    .attr("data-slide", id.to_string())
    .attr("tabindex", "0")
    .attr("role", "button")
    .into()
}

/// What an empty list says: an icon and a sentence about what fills it.
pub fn empty(glyph: &str, text: &str) -> WidgetNode {
    boxed(
        "empty",
        row(
            vec![icon_sized(glyph, 20.0, MUTED), fill(muted(text))],
            10.0,
        ),
    )
}

// ---------- navigation state ----------

/// Where the reader is: signed in or not, which section, which theme.
#[derive(Clone)]
pub struct Nav {
    pub page: Signal<usize>,
    pub dir: Signal<f32>,
    /// How many times the section has changed; page transitions key off it.
    pub moves: Signal<u32>,
    pub signed: Signal<bool>,
    /// The sign-in preview's step.
    pub slide: Signal<i32>,
    /// Whether the window is wide enough for the sidebar layout.
    pub wide: Signal<bool>,
    /// 0 follows the device, 1 is light, 2 is dark.
    pub theme: Signal<u8>,
    pages: usize,
    on_leave: Rc<dyn Fn()>,
}

impl std::fmt::Debug for Nav {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Nav")
    }
}

impl Nav {
    /// `on_leave` runs whenever the section changes — to clear a message
    /// that belonged to the section being left, say.
    pub fn new(
        rt: &vieww::Runtime,
        pages: usize,
        wide: bool,
        on_leave: impl Fn() + 'static,
    ) -> Self {
        Self {
            page: rt.signal(0_usize),
            dir: rt.signal(1.0_f32),
            moves: rt.signal(0_u32),
            signed: rt.signal(false),
            slide: rt.signal(0_i32),
            wide: rt.signal(wide),
            theme: rt.signal(0_u8),
            pages,
            on_leave: Rc::new(on_leave),
        }
    }

    pub fn go(&self, to: usize) {
        let cur = self.page.peek();
        if to == cur || to >= self.pages {
            return;
        }
        self.dir.set(if to > cur { 1.0 } else { -1.0 });
        self.page.set(to);
        self.moves.update(|n| *n += 1);
        (self.on_leave)();
        #[cfg(target_arch = "wasm32")]
        if let Some(window) = web_sys::window() {
            window.scroll_to_with_x_and_y(0.0, 0.0);
        }
    }

    /// Switch between light and dark, starting from what is showing now.
    pub fn flip_theme(&self) {
        let dark_now = match self.theme.peek() {
            1 => false,
            2 => true,
            _ => device_is_dark(),
        };
        self.theme.set(if dark_now { 1 } else { 2 });
    }
}

#[cfg(target_arch = "wasm32")]
fn device_is_dark() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
        .is_some_and(|m| m.matches())
}

#[cfg(not(target_arch = "wasm32"))]
const fn device_is_dark() -> bool {
    false
}

// ---------- the shell ----------

/// One section: its name, a line saying what it is for, and its icon.
#[derive(Clone, Copy, Debug)]
pub struct Page {
    pub name: &'static str,
    pub lede: &'static str,
    pub icon: &'static str,
}

/// A gesture handler: the kind of gesture and the two things it joined.
pub type Action = Rc<dyn Fn(&str, usize, usize)>;

/// What makes one prototype different from another.
#[derive(Clone)]
pub struct Spec {
    /// The product's name and its mark (an icon name).
    pub name: &'static str,
    pub mark: &'static str,
    /// The stylesheet's colour scheme for this product: `brand-field`,
    /// `brand-care`.
    pub theme: &'static str,
    /// The fictional customer whose data this is, and where they are.
    pub tenant: &'static str,
    pub place: &'static str,
    pub pages: &'static [Page],
    /// The index of the first section below the rule in the sidebar.
    pub records_from: usize,
    /// The sign-in screen's headline and the sentence under it.
    pub pitch: (&'static str, &'static str),
    pub demo_email: &'static str,
    /// The sign-in screen's live preview, given its step and the layout.
    pub preview: Rc<dyn Fn(i32, bool) -> WidgetNode>,
    /// A section's widgets, given whether the layout is wide.
    pub view: Rc<dyn Fn(usize, bool) -> Vec<WidgetNode>>,
    /// Extra controls beside Sign out: a connection switch, say.
    pub tools: Rc<dyn Fn() -> Vec<WidgetNode>>,
    /// How many things in a section are waiting for someone, and whether
    /// any is urgent; shown as a count beside the section's name.
    pub badge: Rc<dyn Fn(usize) -> Option<(usize, bool)>>,
    /// A message to show under the section's title, if there is one.
    pub message: Rc<dyn Fn() -> Option<(Tone, String)>>,
    /// A gesture from the page's script: `("drop", what, where)` or
    /// `("slide", what, 0)`.
    pub action: Action,
}

/// The root widget of a prototype's website.
pub struct Site {
    pub spec: Spec,
    pub nav: Nav,
}

impl std::fmt::Debug for Site {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Site")
    }
}

#[widget]
impl Site {
    fn build(&self, _ctx: &BuildContext) -> impl Into<WidgetNode> {
        let wide = self.nav.wide.get();
        let signed = self.nav.signed.get();
        let screen = if signed {
            self.app(wide)
        } else {
            self.door(wide)
        };
        let theme = match self.nav.theme.get() {
            1 => "t-light",
            2 => "t-dark",
            _ => "t-auto",
        };
        // The class restarts the entrance animation when the reader signs in
        // or out, and carries the theme.
        Styled::block("", screen).with(format!(
            "strand {theme} {} {} {}",
            self.spec.theme,
            if signed { "screen-app" } else { "screen-door" },
            if wide { "is-wide" } else { "is-narrow" }
        ))
    }
}

impl Site {
    fn nav_item(&self, i: usize, on: bool, rail: bool) -> WidgetNode {
        let nav = self.nav.clone();
        let page = self.spec.pages[i];
        let badge = (self.spec.badge)(i);
        let node: WidgetNode = Pressable::new(move |_p: f32| {
            let fg = match (rail, on) {
                (true, true) => RAIL_HI,
                (true, false) => RAIL_INK,
                (false, true) => ON_BRAND,
                (false, false) => INK,
            };
            let name: WidgetNode = txt(page.name, 14.0, fg)
                .weight(FontWeight::Medium)
                .max_lines(1)
                .into();
            let mut cells = vec![icon(page.icon), if rail { fill(name) } else { name }];
            if let Some((count, urgent)) = &badge {
                cells.push(boxed(
                    if *urgent {
                        "nav-badge urgent"
                    } else {
                        "nav-badge"
                    },
                    txt(count.to_string(), 11.5, RAIL_HI).weight(FontWeight::Bold),
                ));
            }
            boxed(if on { "nav on" } else { "nav" }, row(cells, 10.0))
        })
        .on_tap(move || nav.go(i))
        .into();
        control(node, "press")
    }

    fn theme_button(&self) -> WidgetNode {
        let nav = self.nav.clone();
        // One icon for each theme; the stylesheet shows the one that applies.
        let node: WidgetNode = Tag::new(
            "div",
            Pressable::new(move |_p: f32| {
                boxed(
                    "icon-btn theme-btn",
                    row(vec![icon("moon"), icon("sun")], 0.0),
                )
            })
            .on_tap(move || nav.flip_theme()),
        )
        .id("theme")
        .label("Switch between light and dark")
        .into();
        control(node, "press")
    }

    fn app(&self, wide: bool) -> WidgetNode {
        let (spec, nav) = (&self.spec, &self.nav);
        let page = nav.page.get().min(spec.pages.len() - 1);
        let here = spec.pages[page];
        let mut content: Vec<WidgetNode> = vec![col(
            vec![
                display(here.name, if wide { 28.0 } else { 24.0 }, INK),
                txt(here.lede, 15.0, MUTED).into(),
            ],
            4.0,
        )];
        if let Some((tone, text)) = (spec.message)() {
            content.push(banner(&text, tone));
        }
        content.extend((spec.view)(page, wide));
        // The class changes on every move between sections, which restarts
        // the entrance; an edit within a section leaves it alone.
        let class = format!(
            "page {}-{}",
            if nav.dir.get() >= 0.0 {
                "from-right"
            } else {
                "from-left"
            },
            if nav.moves.get().is_multiple_of(2) {
                "a"
            } else {
                "b"
            }
        );
        let body = boxed(class, col(content, 18.0));
        let out = nav.signed.clone();
        // A labelled control: an icon alone is easy to miss.
        let sign_out: WidgetNode = {
            let fg = if wide { RAIL_HI } else { INK };
            let node: WidgetNode = Tag::new(
                "div",
                Pressable::new(move |_p: f32| {
                    boxed(
                        "signout",
                        row(
                            vec![
                                icon_sized("log-out", 16.0, fg),
                                txt("Sign out", 13.5, fg).weight(FontWeight::Medium).into(),
                            ],
                            7.0,
                        ),
                    )
                })
                .on_tap(move || out.set(false)),
            )
            .id("signout")
            .into();
            control(node, "press")
        };

        if wide {
            let mut items: Vec<WidgetNode> = vec![
                leaf("nav-glide"),
                row(
                    vec![
                        boxed("mark", icon(spec.mark)),
                        display(spec.name, 21.0, RAIL_HI),
                    ],
                    10.0,
                ),
                SizedBox::height(14.0).into(),
            ];
            for i in 0..spec.pages.len() {
                if i == spec.records_from {
                    items.push(leaf("rail-rule"));
                }
                items.push(self.nav_item(i, i == page, true));
            }
            items.push(Styled::empty("flex:1 1 auto;min-height:16px").into());
            let tools = (spec.tools)();
            if !tools.is_empty() {
                items.push(boxed("rail-tools", row(tools, 8.0)));
            }
            items.push(boxed(
                "rail-foot",
                col(
                    vec![
                        row(
                            vec![
                                avatar(spec.tenant, 34.0),
                                fill(col(
                                    vec![
                                        txt(spec.tenant, 13.5, RAIL_HI)
                                            .weight(FontWeight::Medium)
                                            .max_lines(1)
                                            .into(),
                                        txt(spec.place, 12.5, RAIL_INK).max_lines(1).into(),
                                    ],
                                    1.0,
                                )),
                            ],
                            10.0,
                        ),
                        row(
                            vec![
                                fill(txt("Sample data", 12.5, RAIL_INK)),
                                self.theme_button(),
                                sign_out,
                            ],
                            6.0,
                        ),
                    ],
                    10.0,
                ),
            ));
            // Full height of the row, so the rail has room to stay put while
            // the page scrolls past it.
            let rail: WidgetNode =
                Styled::css("align-self:stretch", boxed("rail", col(items, 3.0))).into();
            return Flex::row()
                .cross_axis_alignment(CrossAxisAlignment::Start)
                .children(children![rail, fill(boxed("main", body))])
                .into();
        }

        let items: Vec<WidgetNode> = (0..spec.pages.len())
            .map(|i| self.nav_item(i, i == page, false))
            .collect();
        let header = boxed(
            "topbar",
            col(
                vec![
                    cls(
                        "topbar-row",
                        row(
                            {
                                let mut cells = vec![
                                    boxed("mark", icon(spec.mark)),
                                    fill(display(spec.name, 19.0, INK)),
                                ];
                                cells.extend((spec.tools)());
                                cells.push(self.theme_button());
                                cells.push(sign_out);
                                cells
                            },
                            10.0,
                        ),
                    ),
                    boxed(
                        "strip",
                        Flex::row()
                            .main_axis_size(MainAxisSize::Min)
                            .spacing(6.0)
                            .children(items),
                    ),
                ],
                0.0,
            ),
        );
        col(vec![header, boxed("main", body)], 0.0)
    }

    fn form(&self) -> WidgetNode {
        let spec = &self.spec;
        let signed = self.nav.signed.clone();
        let input = |id: &'static str,
                     kind: &'static str,
                     value: &'static str,
                     auto: &'static str,
                     name: &'static str|
         -> WidgetNode {
            Tag::new("input", Styled::empty_class("input"))
                .id(id)
                .label(name)
                .attr("type", kind)
                .attr("name", auto)
                .attr("autocomplete", auto)
                .attr("value", value)
                .into()
        };
        let button: WidgetNode = Tag::new(
            "button",
            Styled::class(
                "press signin",
                Pressable::new(move |_p: f32| {
                    boxed(
                        "btn btn-primary btn-big",
                        row(
                            vec![
                                txt("Sign in", 15.5, ON_BRAND)
                                    .weight(FontWeight::Medium)
                                    .into(),
                                icon_sized("arrow-right", 17.0, ON_BRAND),
                            ],
                            8.0,
                        ),
                    )
                })
                .on_tap(move || signed.set(true)),
            ),
        )
        .id("signin")
        .attr("type", "button")
        .into();
        let field = |name: &'static str, control: WidgetNode| {
            col(
                vec![
                    txt(name, 13.0, MUTED).weight(FontWeight::Medium).into(),
                    control,
                ],
                6.0,
            )
        };
        boxed(
            "door-form",
            col(
                vec![
                    display("Sign in", 28.0, INK),
                    txt(
                        "This is a demonstration. Any email and password will sign you in.",
                        15.0,
                        MUTED,
                    )
                    .into(),
                    SizedBox::height(8.0).into(),
                    field(
                        "Email",
                        input("email", "email", spec.demo_email, "username", "Email"),
                    ),
                    field(
                        "Password",
                        input(
                            "password",
                            "password",
                            "demo",
                            "current-password",
                            "Password",
                        ),
                    ),
                    SizedBox::height(4.0).into(),
                    button,
                    row(
                        vec![
                            icon_sized("shield-check", 15.0, MUTED),
                            fill(txt(
                                "Sample data only. Nothing you type is stored or sent.",
                                13.0,
                                MUTED,
                            )),
                            self.theme_button(),
                        ],
                        8.0,
                    ),
                ],
                12.0,
            ),
        )
    }

    fn door(&self, wide: bool) -> WidgetNode {
        let spec = &self.spec;
        let step = self.nav.slide.get();
        let stage = boxed(
            "stage",
            col(
                vec![
                    row(
                        vec![
                            boxed("mark", icon(spec.mark)),
                            display(spec.name, 22.0, RAIL_HI),
                        ],
                        10.0,
                    ),
                    col(
                        vec![
                            display(spec.pitch.0, if wide { 36.0 } else { 24.0 }, RAIL_HI),
                            cls(
                                "pitch-sub",
                                txt(spec.pitch.1, if wide { 17.0 } else { 14.5 }, RAIL_INK),
                            ),
                        ],
                        10.0,
                    ),
                    (spec.preview)(step, wide),
                ],
                if wide { 28.0 } else { 16.0 },
            ),
        );
        let form = boxed("door-side", self.form());
        if wide {
            cls(
                "door",
                Flex::row()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .children(children![
                        Flexible::expanded(13).child(stage),
                        Flexible::expanded(9).child(form),
                    ]),
            )
        } else {
            cls("door", col(vec![stage, form], 0.0))
        }
    }
}

/// One screen as an HTML string, on the host: for looking at the output
/// without a browser build. `page` past the last section is the sign-in.
#[must_use]
pub fn render_html(runtime: vieww::Runtime, spec: Spec, nav: Nav, page: usize) -> String {
    install_tokens();
    nav.signed.set(page < spec.pages.len());
    nav.page.set(page.min(spec.pages.len() - 1));
    let mut tree = vieww::ElementTree::with_runtime(runtime);
    let root = tree.set_root(Site { spec, nav });
    let body: String = vieww_platform_web_dom::tree::walk(&tree, root)
        .iter()
        .map(vieww_platform_web_dom::VNode::to_html)
        .collect();
    let css = concat!(
        include_str!("../web/strand.css"),
        include_str!("../web/icons.css")
    );
    format!("<!DOCTYPE html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><style>{css}</style><div id=app>{body}</div>")
}

// ---------- start-up (browser only) ----------

#[cfg(target_arch = "wasm32")]
mod boot {
    use std::cell::RefCell;

    use wasm_bindgen::prelude::*;
    use wasm_bindgen::{closure::Closure, JsCast};

    use super::{Nav, Site, Spec};

    thread_local! {
        static LIVE: RefCell<Option<(Nav, Spec)>> = const { RefCell::new(None) };
    }

    /// Whether the window is wide enough for the sidebar layout.
    #[must_use]
    pub fn is_wide() -> bool {
        web_sys::window()
            .and_then(|w| w.inner_width().ok())
            .and_then(|w| w.as_f64())
            .is_some_and(|w| w >= 960.0)
    }

    /// Mount the website in the element with id `app` and keep it running.
    ///
    /// # Errors
    ///
    /// When there is no browser, no such element, or the DOM refuses.
    pub fn start(runtime: vieww::Runtime, spec: Spec, nav: Nav) -> Result<(), JsValue> {
        super::install_tokens();
        let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;

        // The layout has two shapes; switch when the window crosses between.
        let on_resize = {
            let wide = nav.wide.clone();
            Closure::<dyn FnMut()>::new(move || {
                let now = is_wide();
                if wide.peek() != now {
                    wide.set(now);
                }
            })
        };
        window.add_event_listener_with_callback("resize", on_resize.as_ref().unchecked_ref())?;
        on_resize.forget();

        // The sign-in preview plays a step every few seconds.
        let tick = {
            let nav = nav.clone();
            Closure::<dyn FnMut()>::new(move || {
                if !nav.signed.peek() {
                    nav.slide.update(|n| *n += 1);
                }
            })
        };
        window.set_interval_with_callback_and_timeout_and_arguments_0(
            tick.as_ref().unchecked_ref(),
            2600,
        )?;
        tick.forget();

        LIVE.with(|slot| *slot.borrow_mut() = Some((nav.clone(), spec.clone())));
        vieww_platform_web_dom::DomApp::mount_in("app", runtime, Site { spec, nav })
            .map(std::mem::forget)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// A sideways swipe, reported by the page: `1` moves on, `-1` moves back.
    #[wasm_bindgen]
    pub fn strand_swipe(direction: i32) {
        let Some((nav, _)) = LIVE.with(|slot| slot.borrow().clone()) else {
            return;
        };
        if !nav.signed.peek() {
            return;
        }
        let page = nav.page.peek();
        if direction > 0 {
            nav.go(page + 1);
        } else if direction < 0 && page > 0 {
            nav.go(page - 1);
        }
    }

    /// A drag-and-drop or a slide, reported by the page's script.
    #[wasm_bindgen]
    pub fn strand_action(kind: &str, a: u32, b: u32) {
        let Some((_, spec)) = LIVE.with(|slot| slot.borrow().clone()) else {
            return;
        };
        (spec.action)(kind, a as usize, b as usize);
    }
}

#[cfg(target_arch = "wasm32")]
pub use boot::{is_wide, start};
