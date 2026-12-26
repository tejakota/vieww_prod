//! The shared shell of the Strand prototypes' websites.
//!
//! A prototype is a model and a set of screens. Everything around them is
//! the same from one to the next and lives here: the building blocks the
//! screens are made of, the sign-in screen with its slideshow, the sidebar
//! and section strip, the transitions, and the start-up code. It is built on
//! vieww's DOM backend, so the browser lays out and draws real HTML.
//!
//! A prototype supplies a [`Spec`] — its name, its sections and a function
//! from a section to widgets — and calls [`start`].

use std::rc::Rc;

use vieww::foundation::{Border, Color, FontWeight, Gradient};
use vieww::prelude::*;
use vieww_platform_web_dom::{Styled, Tag};

// ---------- palette ----------
pub const BG: Color = Color::rgb(0xF1, 0xF4, 0xF3);
pub const PANEL: Color = Color::rgb(0xFF, 0xFF, 0xFF);
pub const INK: Color = Color::rgb(0x16, 0x21, 0x1F);
pub const MUTED: Color = Color::rgb(0x5C, 0x6B, 0x68);
pub const LINE: Color = Color::rgb(0xD9, 0xE0, 0xDE);
pub const SOFT: Color = Color::rgb(0xE9, 0xEE, 0xED);
pub const WHITE: Color = Color::rgb(0xFF, 0xFF, 0xFF);

/// Status colours: (background, text).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Good,
    Warn,
    Bad,
    Info,
}

impl Tone {
    #[must_use]
    pub const fn colors(self) -> (Color, Color) {
        match self {
            Self::Plain => (SOFT, INK),
            Self::Good => (Color::rgb(0xDF, 0xF3, 0xE6), Color::rgb(0x1D, 0x7A, 0x46)),
            Self::Warn => (Color::rgb(0xFD, 0xEE, 0xC8), Color::rgb(0x8A, 0x5A, 0x00)),
            Self::Bad => (Color::rgb(0xFB, 0xDE, 0xDB), Color::rgb(0xA8, 0x26, 0x1D)),
            Self::Info => (Color::rgb(0xDF, 0xE9, 0xF6), Color::rgb(0x28, 0x50, 0x7F)),
        }
    }
}

/// A prototype's two brand colours: the accent, and the deep shade the
/// sign-in panel's gradient ends in.
#[derive(Clone, Copy, Debug)]
pub struct Brand {
    pub accent: Color,
    pub deep: Color,
    pub mist: Color,
}

// ---------- building blocks ----------
pub fn txt(s: impl Into<String>, size: f32, color: Color) -> Text {
    Text::new(s).size(size).color(color)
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
            "min-width:0",
            Styled::block("display:flex;flex-direction:column;min-width:0", child),
        ))
        .into()
}

fn control(node: WidgetNode, class: &'static str) -> WidgetNode {
    Styled::css("flex:none;white-space:nowrap", node)
        .with(class)
        .into()
}

pub fn card(children: Vec<WidgetNode>) -> WidgetNode {
    Styled::class(
        "vw-card",
        Container::new()
            .color(PANEL)
            .radius(14.0)
            .border(Border::new(LINE, 1.0))
            .padding(EdgeInsets::all(16.0))
            .child(col(children, 12.0)),
    )
    .into()
}

pub fn heading(s: &str) -> WidgetNode {
    txt(s, 17.0, INK).weight(FontWeight::Bold).into()
}

pub fn label(s: &str) -> WidgetNode {
    txt(s, 13.0, MUTED).weight(FontWeight::Medium).into()
}

pub fn pill(s: &str, tone: Tone) -> WidgetNode {
    let (bg, fg) = tone.colors();
    let node: WidgetNode = Container::new()
        .color(bg)
        .radius(99.0)
        .padding(EdgeInsets::symmetric(10.0, 3.0))
        .child(txt(s, 12.0, fg).weight(FontWeight::Medium))
        .into();
    control(node, "vw-pill")
}

pub fn banner(s: &str, tone: Tone) -> WidgetNode {
    let (bg, fg) = tone.colors();
    Styled::class(
        "vw-banner",
        Container::new()
            .color(bg)
            .radius(10.0)
            .padding(EdgeInsets::symmetric(14.0, 10.0))
            .child(txt(s, 14.0, fg)),
    )
    .into()
}

pub fn btn(brand: Brand, text: &str, primary: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let text = text.to_owned();
    let node: WidgetNode = Pressable::new(move |_p: f32| {
        let (bg, fg, edge) = if primary {
            (brand.accent, WHITE, brand.accent)
        } else {
            (PANEL, INK, LINE)
        };
        Container::new()
            .color(bg)
            .radius(10.0)
            .border(Border::new(edge, 1.0))
            .padding(EdgeInsets::symmetric(14.0, 8.0))
            .child(txt(text.clone(), 14.0, fg).weight(FontWeight::Medium))
            .into()
    })
    .on_tap(on_tap)
    .into();
    control(node, "vw-btn")
}

pub fn chip(brand: Brand, text: &str, on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let text = text.to_owned();
    let node: WidgetNode = Pressable::new(move |_p: f32| {
        Container::new()
            .color(if on { brand.accent } else { SOFT })
            .radius(99.0)
            .padding(EdgeInsets::symmetric(13.0, 7.0))
            .child(txt(text.clone(), 13.0, if on { WHITE } else { INK }).weight(FontWeight::Medium))
            .into()
    })
    .on_tap(on_tap)
    .into();
    control(node, "vw-chip")
}

/// A list row: title and detail on the left, status or actions on the right.
pub fn item(title: &str, detail: &str, trailing: Vec<WidgetNode>) -> WidgetNode {
    let mut left = vec![txt(title, 15.0, INK).weight(FontWeight::Medium).into()];
    if !detail.is_empty() {
        left.push(txt(detail, 13.0, MUTED).into());
    }
    let mut cells = vec![fill(col(left, 2.0))];
    cells.extend(trailing);
    Styled::class("vw-item", row(cells, 10.0)).into()
}

pub fn divider() -> WidgetNode {
    Styled::empty("height:1px;background:#d9e0de").into()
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
                .cross_axis_alignment(CrossAxisAlignment::Start)
                .children(cells)
                .into(),
        );
    }
    col(rows, gap)
}

/// A big number with a caption, for the top of a dashboard.
pub fn stat(value: &str, caption: &str) -> WidgetNode {
    card(vec![
        Styled::class("vw-stat", txt(value, 30.0, INK).weight(FontWeight::Bold)).into(),
        txt(caption, 13.0, MUTED).into(),
    ])
}

/// A usage bar: `ratio` of the width filled. The fill grows in from the left.
pub fn bar(brand: Brand, ratio: f32, tone: Tone) -> WidgetNode {
    let fg = if matches!(tone, Tone::Plain | Tone::Good) {
        brand.accent
    } else {
        tone.colors().1
    };
    let width = (ratio.clamp(0.0, 1.0) * 100.0).round();
    Styled::block(
        "height:8px;border-radius:99px;background:#e2efec;overflow:hidden",
        Styled::empty(format!(
            "height:100%;width:{width}%;border-radius:99px;background:rgb({},{},{})",
            fg.r, fg.g, fg.b
        ))
        .with("vw-fill"),
    )
    .into()
}

/// A task row with a tick box the whole row toggles.
pub fn tick(text: &str, on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let text = text.to_owned();
    let node: WidgetNode = Pressable::new(move |_p: f32| {
        row(
            vec![
                Styled::block(
                    "",
                    txt(if on { "✓" } else { "" }, 14.0, WHITE).weight(FontWeight::Bold),
                )
                .with(if on { "vw-tick on" } else { "vw-tick" })
                .into(),
                fill(txt(text.clone(), 15.0, INK)),
            ],
            10.0,
        )
    })
    .on_tap(on_tap)
    .into();
    Styled::css("padding:5px 0", node).with("vw-row").into()
}

/// An on/off switch; the knob slides with a CSS transition.
pub fn toggle(on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    Pressable::new(move |_p: f32| {
        Styled::block("", Styled::empty(""))
            .with(if on { "vw-toggle on" } else { "vw-toggle" })
            .into()
    })
    .on_tap(on_tap)
    .into()
}

// ---------- navigation state ----------

/// Where the reader is: signed in or not, which section, and which way they
/// last moved.
#[derive(Clone)]
pub struct Nav {
    pub page: Signal<usize>,
    pub dir: Signal<f32>,
    /// How many times the section has changed; page transitions key off it.
    pub moves: Signal<u32>,
    pub signed: Signal<bool>,
    /// The sign-in slideshow's position.
    pub slide: Signal<i32>,
    /// Whether the window is wide enough for the sidebar layout.
    pub wide: Signal<bool>,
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
}

// ---------- the shell ----------

/// What makes one prototype different from another.
#[derive(Clone)]
pub struct Spec {
    /// The product's name, in the top bar and on the sign-in screen.
    pub name: &'static str,
    /// The fictional customer whose data this is.
    pub tenant: &'static str,
    pub brand: Brand,
    /// The sign-in slideshow: a headline and a sentence each.
    pub slides: &'static [(&'static str, &'static str)],
    /// The sections, in order: a name and a line saying what it is for.
    pub pages: &'static [(&'static str, &'static str)],
    /// The index of the first section listed under "Records" in the sidebar.
    pub records_from: usize,
    /// The demo sign-in's prefilled email.
    pub demo_email: &'static str,
    /// A section's widgets, given whether the layout is wide.
    pub view: Rc<dyn Fn(usize, bool) -> Vec<WidgetNode>>,
    /// Extra controls for the right of the top bar.
    pub top: Rc<dyn Fn() -> Vec<WidgetNode>>,
    /// A message to show under the section's title, if there is one.
    pub message: Rc<dyn Fn() -> Option<(Tone, String)>>,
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
            self.sign_in(wide)
        };
        // A grid item fills its cell both ways, so either screen is at least
        // as tall as the window. The class restarts the entrance animation
        // when the reader signs in or out.
        let accent = self.spec.brand.accent;
        Styled::block(
            format!(
                "min-height:100vh;display:grid;--accent:rgb({},{},{})",
                accent.r, accent.g, accent.b
            ),
            screen,
        )
        .with(if signed {
            "screen screen-app"
        } else {
            "screen screen-door"
        })
    }
}

impl Site {
    fn nav_item(&self, i: usize, on: bool) -> WidgetNode {
        let nav = self.nav.clone();
        let brand = self.spec.brand;
        let name = self.spec.pages[i].0;
        let node: WidgetNode = Pressable::new(move |_p: f32| {
            Container::new()
                .color(if on { brand.accent } else { PANEL })
                .radius(9.0)
                .padding(EdgeInsets::symmetric(12.0, 8.0))
                .child(txt(name, 14.0, if on { WHITE } else { INK }).weight(FontWeight::Medium))
                .into()
        })
        .on_tap(move || nav.go(i))
        .into();
        control(node, if on { "vw-nav on" } else { "vw-nav" })
    }

    fn app(&self, wide: bool) -> WidgetNode {
        let (spec, nav) = (&self.spec, &self.nav);
        let page = nav.page.get().min(spec.pages.len() - 1);
        let (title, lede) = spec.pages[page];
        let mut content: Vec<WidgetNode> = vec![
            txt(title, 26.0, INK).weight(FontWeight::Bold).into(),
            txt(lede, 15.0, MUTED).into(),
        ];
        if let Some((tone, text)) = (spec.message)() {
            content.push(banner(&text, tone));
        }
        content.extend((spec.view)(page, wide));
        // The class changes on every move between sections, which restarts
        // the slide-in; an edit within a section leaves it alone.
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
        let pad = if wide { 24 } else { 14 };
        let body: WidgetNode = Styled::block(
            format!("padding:{pad}px {pad}px 64px;max-width:1040px"),
            col(content, 16.0),
        )
        .with(class)
        .into();

        // Top bar.
        let mut cells: Vec<WidgetNode> = vec![fill(
            txt(spec.name, 18.0, INK)
                .weight(FontWeight::Bold)
                .max_lines(1),
        )];
        if wide {
            cells.push(txt(spec.tenant, 13.0, MUTED).into());
            cells.push(pill("Sample data", Tone::Info));
        }
        cells.extend((spec.top)());
        let out = nav.signed.clone();
        cells.push(chip(spec.brand, "Sign out", false, move || out.set(false)));
        let top: WidgetNode = Container::new()
            .color(PANEL)
            .border(Border::new(LINE, 1.0))
            .padding(EdgeInsets::symmetric(16.0, 10.0))
            .child(row(cells, 12.0))
            .into();

        let mut header = vec![top];
        if !wide {
            let items: Vec<WidgetNode> = (0..spec.pages.len())
                .map(|i| self.nav_item(i, i == page))
                .collect();
            header.push(
                Styled::block(
                    "overflow-x:auto;min-width:0;max-width:100vw;background:#fff;border-bottom:1px solid #d9e0de;padding:8px 10px",
                    Flex::row().main_axis_size(MainAxisSize::Min).spacing(4.0).children(items),
                )
                .with("strip")
                .into(),
            );
        }
        let header: WidgetNode = Styled::block(
            "position:sticky;top:0;z-index:5;min-width:0;max-width:100vw",
            col(header, 0.0),
        )
        .with("vw-header")
        .into();
        let main = col(vec![header, body], 0.0);
        if !wide {
            return main;
        }
        let mut items: Vec<WidgetNode> = Vec::new();
        for i in 0..spec.pages.len() {
            if i == spec.records_from {
                items.push(SizedBox::height(6.0).into());
                items.push(txt("RECORDS", 11.0, MUTED).weight(FontWeight::Bold).into());
            }
            items.push(self.nav_item(i, i == page));
        }
        let rail: WidgetNode = Container::new()
            .width(232.0)
            .color(PANEL)
            .border(Border::new(LINE, 1.0))
            .padding(EdgeInsets::all(10.0))
            .child(col(items, 3.0))
            .into();
        Flex::row()
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .children(children![
                Styled::css(
                    "position:sticky;top:0;height:100vh;overflow-y:auto;flex:none",
                    rail
                ),
                fill(main),
            ])
            .into()
    }

    fn slideshow(&self, wide: bool) -> WidgetNode {
        let (spec, nav) = (&self.spec, &self.nav);
        let brand = spec.brand;
        let count = spec.slides.len().max(1);
        let index = nav.slide.get().rem_euclid(count as i32) as usize;
        let (title, body) = spec.slides[index];
        let even = index.is_multiple_of(2);
        let slide: WidgetNode = Styled::class(
            if even {
                "slide slide-a"
            } else {
                "slide slide-b"
            },
            col(
                vec![
                    txt(format!("{} of {count}", index + 1), 13.0, brand.mist)
                        .weight(FontWeight::Medium)
                        .into(),
                    txt(title, if wide { 38.0 } else { 24.0 }, WHITE)
                        .weight(FontWeight::Bold)
                        .into(),
                    txt(body, if wide { 18.0 } else { 15.0 }, brand.mist).into(),
                ],
                if wide { 14.0 } else { 8.0 },
            ),
        )
        .into();
        let dots: Vec<WidgetNode> = (0..count)
            .map(|i| {
                Styled::empty("")
                    .with(if i == index { "vw-dot on" } else { "vw-dot" })
                    .into()
            })
            .collect();
        let ghost = |text: &'static str, by: i32| -> WidgetNode {
            let slide = nav.slide.clone();
            let node: WidgetNode = Pressable::new(move |_p: f32| {
                Container::new()
                    .radius(99.0)
                    .border(Border::new(brand.mist, 1.0))
                    .padding(EdgeInsets::symmetric(14.0, 7.0))
                    .child(txt(text, 13.0, WHITE).weight(FontWeight::Medium))
                    .into()
            })
            .on_tap(move || slide.update(|n| *n += by))
            .into();
            control(node, "vw-btn")
        };
        let controls = col(
            vec![
                // Fills over the five seconds a slide is shown.
                Styled::block(
                    "height:3px;border-radius:2px;background:rgba(255,255,255,.22);overflow:hidden",
                    Styled::empty("").with(if even {
                        "vw-timer vw-timer-a"
                    } else {
                        "vw-timer vw-timer-b"
                    }),
                )
                .into(),
                row(
                    vec![
                        fill(Flex::row().spacing(6.0).children(dots)),
                        ghost("Previous", -1),
                        ghost("Next", 1),
                    ],
                    8.0,
                ),
            ],
            14.0,
        );
        let pad = if wide { 56.0 } else { 20.0 };
        Container::new()
            .gradient(Gradient::vertical().with_stops(&[(0.0, brand.accent), (1.0, brand.deep)]))
            .padding(EdgeInsets::all(pad))
            .child(
                Flex::column()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .main_axis_alignment(MainAxisAlignment::SpaceBetween)
                    .spacing(24.0)
                    .children(children![
                        txt(spec.name, 22.0, WHITE).weight(FontWeight::Bold),
                        slide,
                        controls,
                    ]),
            )
            .into()
    }

    fn form(&self) -> WidgetNode {
        let spec = &self.spec;
        let brand = spec.brand;
        let signed = self.nav.signed.clone();
        let input = |id: &'static str,
                     kind: &'static str,
                     value: &'static str,
                     auto: &'static str,
                     name: &'static str|
         -> WidgetNode {
            Tag::new("input", Styled::empty_class("vw-input"))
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
                "vw-btn vw-primary",
                Pressable::new(move |_p: f32| {
                    Container::new()
                        .color(brand.accent)
                        .radius(10.0)
                        .height(44.0)
                        .alignment(Alignment::CENTER)
                        .child(txt("Sign in", 15.0, WHITE).weight(FontWeight::Medium))
                        .into()
                })
                .on_tap(move || signed.set(true)),
            ),
        )
        .id("signin")
        .attr("type", "button")
        .into();
        let body = col(
            vec![
                txt("Sign in", 28.0, INK).weight(FontWeight::Bold).into(),
                txt(
                    "This is a demonstration. Any email and password will sign you in.",
                    15.0,
                    MUTED,
                )
                .into(),
                SizedBox::height(6.0).into(),
                label("Email"),
                input("email", "email", spec.demo_email, "username", "Email"),
                label("Password"),
                input(
                    "password",
                    "password",
                    "demo",
                    "current-password",
                    "Password",
                ),
                SizedBox::height(6.0).into(),
                button,
                txt(
                    "Sample data only. Nothing you type is stored or sent.",
                    13.0,
                    MUTED,
                )
                .into(),
            ],
            9.0,
        );
        Container::new()
            .color(BG)
            .padding(EdgeInsets::symmetric(20.0, 28.0))
            .alignment(Alignment::CENTER)
            .child(Styled::block("width:100%;max-width:340px", body).with("vw-form"))
            .into()
    }

    fn sign_in(&self, wide: bool) -> WidgetNode {
        if wide {
            Flex::row()
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .children(children![
                    Flexible::expanded(11).child(self.slideshow(wide)),
                    Flexible::expanded(9).child(self.form()),
                ])
                .into()
        } else {
            Flex::column()
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .children(children![
                    Styled::css("min-height:38vh", self.slideshow(wide)),
                    Flexible::expanded(1).child(self.form()),
                ])
                .into()
        }
    }
}

/// One screen as an HTML string, on the host: for looking at the output
/// without a browser build. `page` past the last section is the sign-in.
#[must_use]
pub fn render_html(runtime: vieww::Runtime, spec: Spec, nav: Nav, page: usize) -> String {
    nav.signed.set(page < spec.pages.len());
    nav.page.set(page.min(spec.pages.len() - 1));
    let mut tree = vieww::ElementTree::with_runtime(runtime);
    let root = tree.set_root(Site { spec, nav });
    let body: String = vieww_platform_web_dom::tree::walk(&tree, root)
        .iter()
        .map(vieww_platform_web_dom::VNode::to_html)
        .collect();
    let css = include_str!("../web/site.css");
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
        static NAV: RefCell<Option<Nav>> = const { RefCell::new(None) };
    }

    /// Whether the window is wide enough for the sidebar layout.
    #[must_use]
    pub fn is_wide() -> bool {
        web_sys::window()
            .and_then(|w| w.inner_width().ok())
            .and_then(|w| w.as_f64())
            .is_some_and(|w| w >= 880.0)
    }

    /// Mount the website in the element with id `app` and keep it running.
    ///
    /// # Errors
    ///
    /// When there is no browser, no such element, or the DOM refuses.
    pub fn start(runtime: vieww::Runtime, spec: Spec, nav: Nav) -> Result<(), JsValue> {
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

        // The sign-in slideshow advances every five seconds.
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
            5000,
        )?;
        tick.forget();

        NAV.with(|slot| *slot.borrow_mut() = Some(nav.clone()));
        vieww_platform_web_dom::DomApp::mount_in("app", runtime, Site { spec, nav })
            .map(std::mem::forget)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// A sideways swipe, reported by the page: `1` moves on, `-1` moves back.
    /// Between sections when signed in, between slides when not.
    #[wasm_bindgen]
    pub fn strand_swipe(direction: i32) {
        let Some(nav) = NAV.with(|slot| slot.borrow().clone()) else {
            return;
        };
        if !nav.signed.peek() {
            nav.slide.update(|n| *n += direction.signum());
            return;
        }
        let page = nav.page.peek();
        if direction > 0 {
            nav.go(page + 1);
        } else if direction < 0 && page > 0 {
            nav.go(page - 1);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use boot::{is_wide, start};
