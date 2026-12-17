//! Small building blocks: the palette, text, icons drawn from paths,
//! avatars, reactive regions, scrolling, and pixels → images.

use std::rc::Rc;
use vieww::ImageData;

use three_core::RgbImage;
use vieww::prelude::*;
use vieww::widget::BuildContext as Ctx;

// ── palette ──────────────────────────────────────────────────────

pub mod pal {
    use vieww::prelude::Color;
    pub const GROUND: Color = Color::rgb(10, 10, 13);
    pub const SURFACE: Color = Color::rgb(22, 22, 28);
    pub const SURFACE2: Color = Color::rgb(34, 34, 42);
    pub const LINE: Color = Color::rgb(46, 46, 56);
    pub const INK: Color = Color::rgb(242, 242, 246);
    pub const MUTED: Color = Color::rgb(142, 142, 154);
    /// The brand: an electric violet.
    pub const ACCENT: Color = Color::rgb(124, 92, 255);
    pub const ACCENT_INK: Color = Color::rgb(170, 150, 255);
    pub const LIKE: Color = Color::rgb(255, 64, 96);
    pub const GOOD: Color = Color::rgb(64, 214, 140);
    pub const WARN: Color = Color::rgb(255, 196, 64);
}

pub mod size {
    pub const SMALL: f32 = 12.0;
    pub const BODY: f32 = 14.0;
    pub const UI: f32 = 15.0;
    pub const TITLE: f32 = 18.0;
    pub const HEAD: f32 = 24.0;
    pub const DISPLAY: f32 = 34.0;
}

// ── text ─────────────────────────────────────────────────────────

pub fn t(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    Text::new(s).size(size).color(color).into()
}

pub fn b(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    Text::new(s)
        .size(size)
        .color(color)
        .weight(FontWeight::Bold)
        .into()
}

pub fn line(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    Text::new(s)
        .size(size)
        .color(color)
        .max_lines(1)
        .overflow(vieww::text::TextOverflow::Ellipsis)
        .into()
}

pub fn row(gap: f32, children: Vec<WidgetNode>) -> WidgetNode {
    Flex::row()
        .spacing(gap)
        .cross_axis_alignment(CrossAxisAlignment::Center)
        .children(children)
        .into()
}

pub fn column(gap: f32, children: Vec<WidgetNode>) -> WidgetNode {
    Flex::column()
        .spacing(gap)
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .children(children)
        .into()
}

pub fn stretch_column(gap: f32, children: Vec<WidgetNode>) -> WidgetNode {
    Flex::column()
        .spacing(gap)
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .children(children)
        .into()
}

pub fn expanded(child: impl Into<WidgetNode>) -> WidgetNode {
    Flexible::expanded(1).child(child).into()
}

pub fn gap(w: f32, h: f32) -> WidgetNode {
    SizedBox::from_size(Size::new(w, h)).into()
}

pub fn pad(insets: EdgeInsets, child: impl Into<WidgetNode>) -> WidgetNode {
    Padding::new(insets).child(child).into()
}

pub fn tap(child: impl Into<WidgetNode>, f: impl Fn() + 'static) -> WidgetNode {
    let child: WidgetNode = child.into();
    Pressable::new(move |press| Opacity::new(1.0 - 0.35 * press).child(child.clone()).into())
        .on_tap(f)
        .into()
}

/// A pill button.
pub fn button(label: &str, primary: bool, enabled: bool, f: impl Fn() + 'static) -> WidgetNode {
    let (bg, fg) = if primary {
        (pal::ACCENT, Color::WHITE)
    } else {
        (pal::SURFACE2, pal::INK)
    };
    let body: WidgetNode = Container::new()
        .color(bg)
        .radius(22.0)
        .padding(EdgeInsets::symmetric(20.0, 11.0))
        .alignment(Alignment::CENTER)
        .child(b(label.to_string(), size::UI, fg))
        .into();
    if enabled {
        tap(body, f)
    } else {
        Opacity::new(0.4).child(body).into()
    }
}

pub fn chip(label: impl Into<String>, fg: Color, bg: Color) -> WidgetNode {
    Container::new()
        .color(bg)
        .radius(12.0)
        .padding(EdgeInsets::symmetric(9.0, 4.0))
        .child(b(label, size::SMALL, fg))
        .into()
}

/// A round avatar: the first letter of the name on a colour from the handle.
pub fn avatar(handle: &str, name: &str, side: f32) -> WidgetNode {
    let h = handle
        .bytes()
        .fold(7u32, |a, c| a.wrapping_mul(31).wrapping_add(c as u32));
    let hues = [
        Color::rgb(124, 92, 255),
        Color::rgb(255, 92, 140),
        Color::rgb(40, 180, 160),
        Color::rgb(255, 150, 60),
        Color::rgb(70, 140, 255),
        Color::rgb(190, 90, 220),
    ];
    let c = hues[(h % hues.len() as u32) as usize];
    let letter = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    Container::new()
        .width(side)
        .height(side)
        .radius(side / 2.0)
        .gradient(
            Gradient::linear(Offset::new(0.0, 0.0), Offset::new(1.0, 1.0))
                .with_stops(&[(0.0, c), (1.0, c.lerp(Color::BLACK, 0.35))]),
        )
        .alignment(Alignment::CENTER)
        .child(b(letter, side * 0.42, Color::WHITE))
        .into()
}

/// "4m", "3h", "2d", "Mar 3"-ish — short relative times.
pub fn ago(then: u64, now: u64) -> String {
    let s = now.saturating_sub(then);
    match s {
        0..=59 => "now".into(),
        60..=3599 => format!("{}m", s / 60),
        3600..=86_399 => format!("{}h", s / 3600),
        86_400..=604_799 => format!("{}d", s / 86_400),
        _ => format!("{}w", s / 604_800),
    }
}

pub fn count(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n if n >= 10_000 => format!("{:.1}k {many}", n as f32 / 1000.0),
        n => format!("{n} {many}"),
    }
}

// ── icons ────────────────────────────────────────────────────────

fn p(x: f32, y: f32) -> Offset {
    Offset::new(x, y)
}

pub mod icon {
    use super::p;
    use vieww::prelude::*;

    pub fn heart() -> IconData {
        let mut path = Path::new();
        path.move_to(p(12.0, 21.0))
            .cubic_to(p(4.0, 15.0), p(1.5, 11.5), p(2.0, 8.0))
            .cubic_to(p(2.5, 4.5), p(5.5, 3.0), p(7.8, 3.2))
            .cubic_to(p(9.6, 3.3), p(11.1, 4.4), p(12.0, 6.0))
            .cubic_to(p(12.9, 4.4), p(14.4, 3.3), p(16.2, 3.2))
            .cubic_to(p(18.5, 3.0), p(21.5, 4.5), p(22.0, 8.0))
            .cubic_to(p(22.5, 11.5), p(20.0, 15.0), p(12.0, 21.0))
            .close();
        IconData::square24(path)
    }

    pub fn bubble() -> IconData {
        let mut path = Path::new();
        path.move_to(p(12.0, 3.0))
            .cubic_to(p(17.5, 3.0), p(21.5, 6.6), p(21.5, 11.0))
            .cubic_to(p(21.5, 15.4), p(17.5, 19.0), p(12.0, 19.0))
            .cubic_to(p(10.8, 19.0), p(9.6, 18.8), p(8.6, 18.5))
            .line_to(p(3.5, 21.0))
            .line_to(p(5.0, 16.6))
            .cubic_to(p(3.4, 15.2), p(2.5, 13.2), p(2.5, 11.0))
            .cubic_to(p(2.5, 6.6), p(6.5, 3.0), p(12.0, 3.0))
            .close();
        IconData::square24(path)
    }

    pub fn bookmark() -> IconData {
        let mut path = Path::new();
        path.move_to(p(6.0, 3.0))
            .line_to(p(18.0, 3.0))
            .line_to(p(18.0, 21.0))
            .line_to(p(12.0, 16.5))
            .line_to(p(6.0, 21.0))
            .close();
        IconData::square24(path)
    }

    pub fn home() -> IconData {
        let mut path = Path::new();
        path.move_to(p(12.0, 3.0))
            .line_to(p(21.0, 10.5))
            .line_to(p(19.0, 10.5))
            .line_to(p(19.0, 20.5))
            .line_to(p(14.5, 20.5))
            .line_to(p(14.5, 14.5))
            .line_to(p(9.5, 14.5))
            .line_to(p(9.5, 20.5))
            .line_to(p(5.0, 20.5))
            .line_to(p(5.0, 10.5))
            .line_to(p(3.0, 10.5))
            .close();
        IconData::square24(path)
    }

    /// A magnifier: a ring (as a thick arc) with a handle.
    pub fn search() -> IconData {
        let mut path = Path::arc_ring(p(10.0, 10.0), 5.5, 2.4, 0.0, std::f32::consts::TAU);
        path.move_to(p(14.0, 15.6))
            .line_to(p(15.6, 14.0))
            .line_to(p(21.0, 19.4))
            .line_to(p(19.4, 21.0))
            .close();
        IconData::square24(path)
    }

    pub fn plus() -> IconData {
        let mut path = Path::new();
        path.move_to(p(10.6, 4.0))
            .line_to(p(13.4, 4.0))
            .line_to(p(13.4, 10.6))
            .line_to(p(20.0, 10.6))
            .line_to(p(20.0, 13.4))
            .line_to(p(13.4, 13.4))
            .line_to(p(13.4, 20.0))
            .line_to(p(10.6, 20.0))
            .line_to(p(10.6, 13.4))
            .line_to(p(4.0, 13.4))
            .line_to(p(4.0, 10.6))
            .line_to(p(10.6, 10.6))
            .close();
        IconData::square24(path)
    }

    pub fn bell() -> IconData {
        let mut path = Path::new();
        path.move_to(p(12.0, 3.0))
            .cubic_to(p(15.6, 3.0), p(18.0, 5.8), p(18.0, 9.5))
            .line_to(p(18.0, 14.5))
            .line_to(p(20.5, 17.5))
            .line_to(p(3.5, 17.5))
            .line_to(p(6.0, 14.5))
            .line_to(p(6.0, 9.5))
            .cubic_to(p(6.0, 5.8), p(8.4, 3.0), p(12.0, 3.0))
            .close();
        path.move_to(p(9.5, 18.8))
            .line_to(p(14.5, 18.8))
            .cubic_to(p(14.3, 20.3), p(13.3, 21.2), p(12.0, 21.2))
            .cubic_to(p(10.7, 21.2), p(9.7, 20.3), p(9.5, 18.8))
            .close();
        IconData::square24(path)
    }

    pub fn person() -> IconData {
        let mut path = Path::arc(p(12.0, 8.0), 4.2, 0.0, std::f32::consts::TAU);
        path.move_to(p(3.5, 21.0))
            .cubic_to(p(3.5, 16.0), p(7.5, 13.5), p(12.0, 13.5))
            .cubic_to(p(16.5, 13.5), p(20.5, 16.0), p(20.5, 21.0))
            .close();
        IconData::square24(path)
    }

    /// An isometric cube: the 3D mark.
    pub fn cube() -> IconData {
        let mut path = Path::new();
        path.move_to(p(12.0, 2.5))
            .line_to(p(20.5, 7.0))
            .line_to(p(12.0, 11.5))
            .line_to(p(3.5, 7.0))
            .close();
        path.move_to(p(3.0, 8.3))
            .line_to(p(11.3, 12.8))
            .line_to(p(11.3, 21.8))
            .line_to(p(3.0, 17.3))
            .close();
        path.move_to(p(12.7, 12.8))
            .line_to(p(21.0, 8.3))
            .line_to(p(21.0, 17.3))
            .line_to(p(12.7, 21.8))
            .close();
        IconData::square24(path)
    }

    pub fn back() -> IconData {
        let mut path = Path::new();
        path.move_to(p(15.4, 4.0))
            .line_to(p(17.0, 5.6))
            .line_to(p(10.6, 12.0))
            .line_to(p(17.0, 18.4))
            .line_to(p(15.4, 20.0))
            .line_to(p(7.4, 12.0))
            .close();
        IconData::square24(path)
    }

    /// Two curved arrows round a point: "turn it around".
    pub fn orbit() -> IconData {
        let mut path = Path::arc_ring(p(12.0, 12.0), 7.5, 2.0, 3.6, 2.4);
        path.move_to(p(18.8, 13.6))
            .line_to(p(22.0, 10.0))
            .line_to(p(16.5, 9.5))
            .close();
        let mut other = Path::arc_ring(p(12.0, 12.0), 7.5, 2.0, 0.45, 2.4);
        other
            .move_to(p(5.2, 10.4))
            .line_to(p(2.0, 14.0))
            .line_to(p(7.5, 14.5))
            .close();
        path.extend(&other);
        IconData::square24(path)
    }
}

pub fn ic(data: IconData, side: f32, color: Color) -> WidgetNode {
    Icon::new(data).size(side).color(color).into()
}

// ── reactive regions ─────────────────────────────────────────────

/// A region that rebuilds when the signals it read change (only it).
pub struct Live {
    name: &'static str,
    f: Rc<dyn Fn() -> WidgetNode>,
}

impl Live {
    pub fn new(name: &'static str, f: impl Fn() -> WidgetNode + 'static) -> Self {
        Live {
            name,
            f: Rc::new(f),
        }
    }
}

impl std::fmt::Debug for Live {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Live({})", self.name)
    }
}

impl Widget for Live {
    fn debug_name(&self) -> &'static str {
        self.name
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, _ctx: &Ctx) -> WidgetNode {
        (self.f)()
    }
}
vieww::widget::widget_node_from!(Live);

// ── scrolling ────────────────────────────────────────────────────

/// A vertical scroll area over `child`, its offset kept in `offset`.
pub fn scroll(offset: Signal<f32>, extent: Signal<(f32, f32)>, child: WidgetNode) -> WidgetNode {
    Live::new("scroll", move || {
        let (view, content) = extent.get();
        let max = (content - view).max(0.0);
        let at = offset.get().clamp(0.0, max);
        let (o1, o2, e1) = (offset.clone(), offset.clone(), extent.clone());
        let e2 = extent.clone();
        GestureDetector::new()
            .on_scroll(move |s: vieww::foundation::ScrollEvent| {
                let (v, c) = e2.get();
                let m = (c - v).max(0.0);
                o2.set((o2.get() + s.delta.dy).clamp(0.0, m));
            })
            .child(
                Scrollable::vertical(at)
                    .on_drag(Rc::new(move |d: vieww::foundation::DragDetails| {
                        let (v, c) = e1.get();
                        let m = (c - v).max(0.0);
                        o1.set((o1.get() - d.delta.dy).clamp(0.0, m));
                    }))
                    .on_extents(Rc::new({
                        let ext = extent.clone();
                        move |e: ScrollExtents| {
                            if ext.get() != (e.viewport, e.content) {
                                ext.set((e.viewport, e.content));
                            }
                        }
                    }))
                    .child(child.clone()),
            )
            .into()
    })
    .into()
}

// ── pixels ───────────────────────────────────────────────────────

/// An RGB image as the framework's RGBA image data.
pub fn image_data(img: &RgbImage) -> ImageData {
    let mut rgba = Vec::with_capacity((img.width * img.height * 4) as usize);
    for px in img.data.as_chunks::<3>().0 {
        rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    ImageData::from_rgba8(rgba, img.width, img.height)
}

/// Scale-and-crop an image to fill `w × h` exactly (centre crop), bilinear.
pub fn cover(img: &RgbImage, w: u32, h: u32) -> RgbImage {
    let s = (w as f32 / img.width as f32).max(h as f32 / img.height as f32);
    let (ox, oy) = (
        (img.width as f32 * s - w as f32) * 0.5,
        (img.height as f32 * s - h as f32) * 0.5,
    );
    let mut out = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let c = img.sample((x as f32 + 0.5 + ox) / s, (y as f32 + 0.5 + oy) / s);
            let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            out.set(x, y, [f(c.x), f(c.y), f(c.z)]);
        }
    }
    out
}

/// An image widget sized to its pixels.
pub fn picture(img: ImageData, w: f32, h: f32) -> WidgetNode {
    SizedBox::from_size(Size::new(w, h))
        .child(Image::new(img))
        .into()
}
