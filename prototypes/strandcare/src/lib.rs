//! Strandcare: a home care prototype built on vieww.
//!
//! One widget tree for every screen size, drawn by vieww's own rasteriser.
//! All data is sample data held in one `Signal<Model>`.

use std::time::Duration;

use vieww::foundation::{
    Axis, Border, Color, FontWeight, Gradient, Offset, Size, TextEditingValue,
};
use vieww::prelude::*;
use vieww::ScrollController;

#[cfg(feature = "dom")]
pub mod dom;
mod login;
mod model;
mod pages;
pub use model::Model;

// ---------- palette ----------
pub const BG: Color = Color::rgb(0xF1, 0xF4, 0xF3);
pub const PANEL: Color = Color::rgb(0xFF, 0xFF, 0xFF);
pub const INK: Color = Color::rgb(0x16, 0x21, 0x1F);
pub const MUTED: Color = Color::rgb(0x5C, 0x6B, 0x68);
pub const LINE: Color = Color::rgb(0xD9, 0xE0, 0xDE);
pub const ACCENT: Color = Color::rgb(0x0F, 0x6B, 0x62);
pub const ACCENT_DOWN: Color = Color::rgb(0x0A, 0x4F, 0x49);
pub const SOFT: Color = Color::rgb(0xE2, 0xEF, 0xEC);
pub const WHITE: Color = Color::rgb(0xFF, 0xFF, 0xFF);

/// Status colours: (background, text).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Plain,
    Good,
    Warn,
    Bad,
    Info,
}

impl Tone {
    const fn colors(self) -> (Color, Color) {
        match self {
            Self::Plain => (SOFT, INK),
            Self::Good => (Color::rgb(0xDF, 0xF3, 0xE6), Color::rgb(0x1D, 0x7A, 0x46)),
            Self::Warn => (Color::rgb(0xFD, 0xEE, 0xC8), Color::rgb(0x8A, 0x5A, 0x00)),
            Self::Bad => (Color::rgb(0xFB, 0xDE, 0xDB), Color::rgb(0xA8, 0x26, 0x1D)),
            Self::Info => (Color::rgb(0xDF, 0xE9, 0xF6), Color::rgb(0x28, 0x50, 0x7F)),
        }
    }
}

pub const PAGES: [&str; 13] = [
    "Dashboard",
    "Client intake",
    "Scheduling",
    "Visit verification",
    "Clinical notes",
    "Clinical photos",
    "Care plans",
    "Family portal",
    "Billing",
    "Workforce compliance",
    "Assistant",
    "Client records",
    "Audit log",
];

// ---------- shared state ----------
#[derive(Clone)]
pub struct St {
    pub m: Signal<Model>,
    pub page: Signal<usize>,
    pub dir: Signal<f32>,
    pub scroll: ScrollController,
    pub strip: ScrollController,
    pub signed: Signal<bool>,
    pub email: Signal<TextEditingValue>,
    pub pass: Signal<TextEditingValue>,
    pub nudge: Signal<i32>,
    /// Bumped when the browser translates the page, so every string is
    /// looked up again.
    pub language: Signal<u32>,
    /// How many times the section has changed; HTML page transitions key
    /// off it.
    pub moves: Signal<u32>,
}

impl std::fmt::Debug for St {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("St")
    }
}

impl St {
    /// A tap handler that edits the model.
    pub fn act(&self, f: impl Fn(&mut Model) + 'static) -> impl Fn() + 'static {
        let m = self.m.clone();
        move || m.update(|x| f(x))
    }

    pub fn go(&self, to: usize) {
        let cur = self.page.peek();
        if to == cur || to >= PAGES.len() {
            return;
        }
        self.dir.set(if to > cur { 1.0 } else { -1.0 });
        self.page.set(to);
        self.moves.update(|n| *n += 1);
        #[cfg(all(target_arch = "wasm32", feature = "dom"))]
        if let Some(window) = web_sys::window() {
            window.scroll_to_with_x_and_y(0.0, 0.0);
        }
        self.scroll.jump_to(0.0);
        self.strip.jump_to((to as f32 * 118.0 - 120.0).max(0.0));
        self.m.update(|m| m.msg = None);
    }
}

// ---------- small building blocks ----------
pub fn txt(s: impl Into<String>, size: f32, color: Color) -> Text {
    Text::new(shown(s.into())).size(size).color(color)
}

/// The string as the reader's browser has translated it, if it has.
#[cfg(all(target_arch = "wasm32", not(feature = "dom")))]
fn shown(s: String) -> String {
    vieww_platform_web::translated(&s)
}

#[cfg(not(all(target_arch = "wasm32", not(feature = "dom"))))]
fn shown(s: String) -> String {
    s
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

#[cfg(not(feature = "dom"))]
pub fn fill(child: impl Into<WidgetNode>) -> WidgetNode {
    Flexible::expanded(1).child(child).into()
}

/// In HTML the flexible cell is an element of its own, so that what is put
/// in it keeps its own sizing rules.
#[cfg(feature = "dom")]
pub fn fill(child: impl Into<WidgetNode>) -> WidgetNode {
    use vieww_platform_web_dom::Styled;
    Flexible::expanded(1)
        .child(Styled::css(
            "min-width:0",
            Styled::block("display:flex;flex-direction:column;min-width:0", child),
        ))
        .into()
}

/// A control that keeps its natural width in a row. On the canvas vieww's
/// layout already does this; in HTML it is `flex:none`.
#[cfg(not(feature = "dom"))]
fn control(node: WidgetNode, _class: &'static str) -> WidgetNode {
    node
}

#[cfg(feature = "dom")]
fn control(node: WidgetNode, class: &'static str) -> WidgetNode {
    vieww_platform_web_dom::Styled::css("flex:none;white-space:nowrap", node)
        .with(class)
        .into()
}

/// A class for the stylesheet's motion and states. Nothing on the canvas.
#[cfg(not(feature = "dom"))]
fn classed(node: impl Into<WidgetNode>, _class: &'static str) -> WidgetNode {
    node.into()
}

#[cfg(feature = "dom")]
fn classed(node: impl Into<WidgetNode>, class: &'static str) -> WidgetNode {
    vieww_platform_web_dom::Styled::class(class, node).into()
}

pub fn card(children: Vec<WidgetNode>) -> WidgetNode {
    let node = Container::new()
        .color(PANEL)
        .radius(14.0)
        .border(Border::new(LINE, 1.0))
        .padding(EdgeInsets::all(16.0))
        .child(col(children, 12.0));
    classed(node, "vw-card")
}

pub fn heading(s: &str) -> WidgetNode {
    txt(s, 17.0, INK).weight(FontWeight::Bold).into()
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
    let node = Container::new()
        .color(bg)
        .radius(10.0)
        .padding(EdgeInsets::symmetric(14.0, 10.0))
        .child(txt(s, 14.0, fg));
    classed(node, "vw-banner")
}

pub fn btn(label: &str, primary: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let label = label.to_owned();
    let node: WidgetNode = Pressable::new(move |p: f32| {
        let (bg, fg) = if primary {
            (ACCENT.lerp(ACCENT_DOWN, p), WHITE)
        } else {
            (PANEL.lerp(SOFT, p), INK)
        };
        Container::new()
            .color(bg)
            .radius(10.0)
            .border(Border::new(if primary { ACCENT } else { LINE }, 1.0))
            .padding(EdgeInsets::symmetric(14.0, 8.0))
            .child(txt(label.clone(), 14.0, fg).weight(FontWeight::Medium))
            .into()
    })
    .on_tap(on_tap)
    .into();
    control(node, "vw-btn")
}

pub fn chip(label: &str, on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let label = label.to_owned();
    let node: WidgetNode = Pressable::new(move |p: f32| {
        Container::new()
            .color(if on { ACCENT } else { SOFT.lerp(LINE, p) })
            .radius(99.0)
            .padding(EdgeInsets::symmetric(13.0, 7.0))
            .child(
                txt(label.clone(), 13.0, if on { WHITE } else { INK }).weight(FontWeight::Medium),
            )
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
    classed(row(cells, 10.0), "vw-item")
}

/// An on/off switch, drawn from boxes: the framework's animated switch has
/// no clock to run on in HTML.
#[cfg(not(feature = "dom"))]
pub fn toggle(on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    Pressable::new(move |_p: f32| {
        Container::new()
            .size(46.0, 26.0)
            .radius(13.0)
            .color(if on { ACCENT } else { LINE })
            .padding(EdgeInsets::all(3.0))
            .alignment(if on {
                Alignment::CENTER_RIGHT
            } else {
                Alignment::CENTER_LEFT
            })
            .child(Container::new().size(20.0, 20.0).radius(10.0).color(WHITE))
            .into()
    })
    .on_tap(on_tap)
    .into()
}

/// The same switch in HTML, where the knob slides with a CSS transition.
#[cfg(feature = "dom")]
pub fn toggle(on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    use vieww_platform_web_dom::Styled;
    Pressable::new(move |_p: f32| {
        Styled::block("", Styled::empty(""))
            .with(if on { "vw-toggle on" } else { "vw-toggle" })
            .into()
    })
    .on_tap(on_tap)
    .into()
}

/// A task row with a tick box the whole row toggles.
pub fn tick(label: &str, on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let label = label.to_owned();
    Pressable::new(move |p: f32| {
        let mark = Container::new()
            .size(22.0, 22.0)
            .radius(6.0)
            .color(if on { ACCENT } else { PANEL.lerp(SOFT, p) })
            .border(Border::new(if on { ACCENT } else { MUTED }, 1.5))
            .alignment(Alignment::CENTER)
            .child(txt(if on { "✓" } else { "" }, 14.0, WHITE).weight(FontWeight::Bold));
        Container::new()
            .padding(EdgeInsets::symmetric(0.0, 5.0))
            .child(row(
                vec![mark.into(), fill(txt(label.clone(), 15.0, INK))],
                10.0,
            ))
            .into()
    })
    .on_tap(on_tap)
    .into()
}

pub fn divider() -> WidgetNode {
    Container::new().color(LINE).height(1.0).into()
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

/// A usage bar: `ratio` of the width filled.
pub fn bar(ratio: f32, tone: Tone) -> WidgetNode {
    let a = (ratio.clamp(0.01, 1.0) * 1000.0) as u16;
    let b = 1001 - a;
    let fg = if tone == Tone::Plain || tone == Tone::Good {
        ACCENT
    } else {
        tone.colors().1
    };
    Clip::rounded(99.0)
        .child(Flex::row().children(children![
            Flexible::expanded(a).child(classed(Container::new().color(fg).height(8.0), "vw-fill")),
            Flexible::expanded(b).child(Container::new().color(SOFT).height(8.0)),
        ]))
        .into()
}

pub fn sample_image(a: Color, b: Color) -> WidgetNode {
    Container::new()
        .gradient(Gradient::vertical().with_stops(&[(0.0, a), (1.0, b)]))
        .radius(10.0)
        .height(92.0)
        .alignment(Alignment::CENTER)
        .child(txt("SAMPLE IMAGE", 11.0, WHITE).weight(FontWeight::Bold))
        .into()
}

// ---------- shell ----------
#[derive(Debug)]
pub struct Shell {
    pub st: St,
}

#[widget]
impl Shell {
    fn build(&self, _ctx: &BuildContext) -> impl Into<WidgetNode> {
        let signed = self.st.signed.get();
        let _ = self.st.language.get();
        if signed {
            app(&self.st)
        } else {
            login::view(&self.st)
        }
    }
}

fn app(st: &St) -> WidgetNode {
    {
        let m = st.m.get();
        let page = st.page.get();
        let dir = st.dir.get();
        let st = st.clone();
        LayoutBuilder::new(move |c: Constraints| {
            let wide = c.max_width >= 880.0;
            let content = pages::view(&m, &st, page, wide);
            let pad = if wide { 24.0 } else { 14.0 };
            let padded: WidgetNode = Container::new()
                .padding(EdgeInsets::only(pad, pad, pad, 48.0))
                .child(
                    Constrained::new(Constraints::new(0.0, 1040.0, 0.0, f32::INFINITY))
                        .child(content),
                )
                .into();
            // Each page slides and fades in from the side it was reached from.
            let moving: WidgetNode = Animated::new(1.0)
                .from(0.0)
                .duration(Duration::from_millis(340))
                .curve(Curve::EASE_OUT)
                .key(format!("page-{page}"))
                .build(move |t: f32| {
                    Transformed::translate(Offset::new((1.0 - t) * 56.0 * dir, 0.0))
                        .child(padded.clone())
                        .into()
                })
                .into();
            let scroll = st.scroll.clone();
            let pane = LayoutBuilder::new(move |c: Constraints| {
                ScrollPane {
                    scroll: scroll.clone(),
                    height: c.max_height,
                    child: moving.clone(),
                }
                .into()
            });
            // Swipe sideways anywhere on the page to move between sections.
            let (prev, next) = (st.clone(), st.clone());
            let swipe = GestureDetector::new()
                .drag_axis(Axis::Horizontal)
                .on_drag_end(move |d| {
                    if d.velocity.dx < -350.0 {
                        next.go(page + 1);
                    } else if d.velocity.dx > 350.0 && page > 0 {
                        prev.go(page - 1);
                    }
                })
                .child(pane);

            let mut stack = vec![top_bar(&m, &st, wide)];
            if !wide {
                stack.push(
                    LayoutBuilder::new({
                        let st = st.clone();
                        move |c: Constraints| {
                            NavStrip {
                                st: st.clone(),
                                page,
                                width: c.max_width,
                            }
                            .into()
                        }
                    })
                    .into(),
                );
            }
            stack.push(fill(swipe));
            let body: WidgetNode = Flex::column()
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .children(stack)
                .into();
            if wide {
                Flex::row()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .children(children![rail(&st, page), fill(body)])
                    .into()
            } else {
                body
            }
        })
        .into()
    }
}

pub(crate) fn top_bar(m: &Model, st: &St, wide: bool) -> WidgetNode {
    let waiting = m.waiting();
    let net = if m.online {
        "Online".to_owned()
    } else {
        format!("Offline, {waiting} waiting")
    };
    let mut cells: Vec<WidgetNode> = vec![fill(
        txt("Strandcare", 18.0, INK)
            .weight(FontWeight::Bold)
            .max_lines(1),
    )];
    if wide {
        cells.push(txt("Saguaro Home Care, Mesa AZ", 13.0, MUTED).into());
        cells.push(pill("Sample data", Tone::Info));
    }
    cells.push(chip(&net, !m.online, st.act(Model::toggle_online)));
    let (out, top) = (st.signed.clone(), st.scroll.clone());
    cells.push(chip("Sign out", false, move || {
        top.jump_to(0.0);
        out.set(false);
    }));
    Container::new()
        .color(PANEL)
        .border(Border::new(LINE, 1.0))
        .padding(EdgeInsets::symmetric(16.0, 10.0))
        .child(row(cells, 12.0))
        .into()
}

pub(crate) fn nav_item(st: &St, i: usize, on: bool) -> WidgetNode {
    let s = st.clone();
    let node: WidgetNode = Pressable::new(move |p: f32| {
        Container::new()
            .color(if on { ACCENT } else { PANEL.lerp(SOFT, p) })
            .radius(9.0)
            .padding(EdgeInsets::symmetric(12.0, 8.0))
            .child(txt(PAGES[i], 14.0, if on { WHITE } else { INK }).weight(FontWeight::Medium))
            .into()
    })
    .on_tap(move || s.go(i))
    .into();
    control(node, if on { "vw-nav on" } else { "vw-nav" })
}

pub(crate) fn rail(st: &St, page: usize) -> WidgetNode {
    let mut items: Vec<WidgetNode> = Vec::new();
    for i in 0..PAGES.len() {
        if i == 11 {
            items.push(SizedBox::height(6.0).into());
            items.push(txt("RECORDS", 11.0, MUTED).weight(FontWeight::Bold).into());
        }
        items.push(nav_item(st, i, i == page));
    }
    Container::new()
        .width(232.0)
        .color(PANEL)
        .border(Border::new(LINE, 1.0))
        .padding(EdgeInsets::all(10.0))
        .child(col(items, 3.0))
        .into()
}

/// The section list on a phone: a strip you drag sideways.
#[derive(Debug)]
struct NavStrip {
    st: St,
    page: usize,
    width: f32,
}

#[widget]
impl NavStrip {
    fn build(&self, _ctx: &BuildContext) -> impl Into<WidgetNode> {
        let s = &self.st.strip;
        let items: Vec<WidgetNode> = (0..PAGES.len())
            .map(|i| nav_item(&self.st, i, i == self.page))
            .collect();
        Container::new()
            .color(PANEL)
            .border(Border::new(LINE, 1.0))
            .child(
                Scrollable::horizontal(s.offset())
                    .viewport(self.width)
                    .on_drag(s.on_drag())
                    .on_drag_end(s.on_drag_end())
                    .on_extents(s.on_extents())
                    .child(
                        Container::new()
                            .padding(EdgeInsets::symmetric(10.0, 8.0))
                            .child(
                                Flex::row()
                                    .main_axis_size(MainAxisSize::Min)
                                    .spacing(4.0)
                                    .children(items),
                            ),
                    ),
            )
    }
}

/// The only widget that reads the scroll offset, so a scroll rebuilds this
/// wrapper and not the page inside it.
#[derive(Debug)]
pub(crate) struct ScrollPane {
    pub scroll: ScrollController,
    pub height: f32,
    pub child: WidgetNode,
}

#[widget]
impl ScrollPane {
    fn build(&self, _ctx: &BuildContext) -> impl Into<WidgetNode> {
        let s = &self.scroll;
        Scrollable::vertical(s.offset())
            .viewport(self.height)
            .on_drag(s.on_drag())
            .on_drag_end(s.on_drag_end())
            .on_extents(s.on_extents())
            .child(self.child.clone())
    }
}

// ---------- start-up ----------
const GEIST: &[u8] = include_bytes!("../assets/vw-Geist-Regular.ttf");
const GEIST_MEDIUM: &[u8] = include_bytes!("../assets/vw-Geist-Medium.ttf");
const GEIST_BOLD: &[u8] = include_bytes!("../assets/vw-Geist-Bold.ttf");

#[must_use]
pub fn fonts() -> vieww::text::FontStore {
    vieww::text::FontStore::with_application_faces(
        [GEIST.to_vec(), GEIST_MEDIUM.to_vec(), GEIST_BOLD.to_vec()],
        Some("Geist"),
        None,
    )
}

#[must_use]
pub fn theme() -> ThemeData {
    let mut colors = ColorScheme::light();
    colors.primary = ACCENT;
    colors.on_primary = WHITE;
    colors.surface = BG;
    colors.on_surface = INK;
    colors.surface_variant = SOFT;
    colors.on_surface_variant = MUTED;
    colors.outline = LINE;
    ThemeData::from_colors(colors)
}

/// The application's state, made in `rt`, opening on `page`.
pub fn state(rt: &vieww::Runtime, page: usize) -> St {
    St {
        m: rt.signal(Model::seed()),
        page: rt.signal(page),
        dir: rt.signal(1.0_f32),
        scroll: ScrollController::new(rt, ScrollPhysics::android()),
        strip: ScrollController::horizontal(rt, ScrollPhysics::android()),
        signed: rt.signal(false),
        email: rt.signal(TextEditingValue::new("demo@strandcare.example")),
        pass: rt.signal(TextEditingValue::new("demo")),
        nudge: rt.signal(0_i32),
        language: rt.signal(0_u32),
        moves: rt.signal(0_u32),
    }
}

/// Mount the canvas application, opening on `page`.
pub fn mount_at(driver: &mut FrameDriver, page: usize) -> St {
    driver.set_fonts(fonts());
    let rt = driver.elements().runtime().clone();
    let st = state(&rt, page);
    st.scroll.attach(driver.tickers());
    st.strip.attach(driver.tickers());
    driver.set_root(Theme::new(theme()).child(Shell { st: st.clone() }));
    st
}

pub fn mount(driver: &mut FrameDriver) {
    let _ = mount_at(driver, 0);
}

#[must_use]
pub const fn window() -> Size {
    Size::new(1280.0, 800.0)
}

#[cfg(all(target_arch = "wasm32", not(feature = "dom")))]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() -> Result<(), wasm_bindgen::JsValue> {
    use vieww_platform_web::{WebApp, WebSurface};
    let surface = WebSurface::by_id("vieww-canvas")
        .map_err(|e| wasm_bindgen::JsValue::from_str(&e.to_string()))?;
    use wasm_bindgen::{closure::Closure, JsCast};
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let keep = slot.clone();
    // Frames are drawn on the graphics card wherever the browser has a
    // hardware WebGPU adapter. The first GPU frame is checked against the
    // CPU's — both the frame and what actually lands on the canvas — before
    // it is shown, and any failure hands the loop to the CPU rasteriser.
    // `?gpu=off` keeps everything on the CPU; `?gpu=software` also accepts a
    // software adapter, for testing.
    let query = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    let mut app = WebApp::new(surface);
    if !query.contains("gpu=off") {
        app = app.gpu(query.contains("gpu=software"));
    }
    let app = app
        .fill_window(true)
        .background(BG)
        // Always sharp: no reduced-resolution frames, on the GPU or the CPU.
        // `?soft=on` brings them back on the CPU path, to compare.
        .adaptive_resolution(query.contains("soft=on"))
        // Stay sharp under browser zoom.
        .max_scale(8.0)
        // Real HTML behind the canvas: selection, find, screen readers,
        // the phone keyboard, autofill, font size, translation, pinch zoom.
        .browser_bridge(true)
        .mount_with(move |driver| *keep.borrow_mut() = Some(mount_at(driver, 0)))
        .map_err(|e| wasm_bindgen::JsValue::from_str(&e.to_string()))?;
    std::mem::forget(app);
    if let Some(st) = slot.borrow().clone() {
        vieww_platform_web::on_translated(move || st.language.update(|n| *n += 1));
    }
    // Advance the sign-in slideshow every five seconds. A timer, not a
    // per-frame animation: the canvas is only redrawn when a slide changes.
    if let (Some(st), Some(window)) = (slot.borrow().clone(), web_sys::window()) {
        let tick = Closure::<dyn FnMut()>::new(move || {
            if !st.signed.peek() {
                st.nudge.update(|n| *n += 1);
            }
        });
        window.set_interval_with_callback_and_timeout_and_arguments_0(
            tick.as_ref().unchecked_ref(),
            5000,
        )?;
        tick.forget();
    }
    Ok(())
}
