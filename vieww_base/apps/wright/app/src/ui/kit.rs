//! Small building blocks every screen uses: text, buttons, cards, the
//! stroke icons, a reactive region ([`Live`]) and the keyboard layer
//! ([`Keys`]).
//!
//! Rule of the house: a screen function reads like a description of the
//! screen. Anything that would make it read like layout arithmetic lives
//! here instead.

use std::rc::Rc;
use std::time::Duration;

use vieww::foundation::KeyEvent;
use vieww::prelude::*;
use vieww::render::{LayoutCtx, RenderObject};
use vieww::widget::BuildContext as Ctx;

use super::theme::Pal;

// ── scales ───────────────────────────────────────────────────────

/// Type sizes, by role. Every text size on screen is one of these; a size
/// between two of them is a sign that a new role is wanted, not a new
/// number. (The splash wordmark is the one exception: it is the logo's
/// lettering, not text.)
pub mod size {
    /// Overlines and fine print: "SAVED", hashes, counters.
    pub const CAPTION: f32 = 11.0;
    /// Secondary lines: hints, metadata, the status bar.
    pub const SMALL: f32 = 12.0;
    /// Controls: button and tab labels, chips, list rows.
    pub const UI: f32 = 13.0;
    /// Descriptions and dense paragraphs inside cards.
    pub const BODY: f32 = 14.0;
    /// Reading text and card names: the conversation, the composer.
    pub const LEAD: f32 = 16.0;
    /// Panel and sheet titles.
    pub const TITLE: f32 = 20.0;
    /// A page's own heading.
    pub const HEADLINE: f32 = 32.0;
    /// The one question on Home.
    pub const DISPLAY: f32 = 46.0;
}

/// Gaps between siblings, on a 4px grid (with a 2px step for the hairline
/// gap between an icon and its label). Same rule as [`size`]: pick the
/// role, not the number.
pub mod space {
    pub const HAIR: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const S: f32 = 8.0;
    pub const M: f32 = 12.0;
    pub const L: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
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

/// One line that ends in an ellipsis instead of overflowing.
pub fn line(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    Text::new(s)
        .size(size)
        .color(color)
        .max_lines(1)
        .overflow(vieww::text::TextOverflow::Ellipsis)
        .into()
}

/// Takes the rest of its row, one line, ellipsis.
pub fn fill(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    grow(line(s, size, color))
}

/// Wrapping paragraph text.
pub fn para(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    Text::new(s).size(size).color(color).into()
}

pub fn mono(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    Text::new(s)
        .style(
            TextStyle::new(size)
                .family(vieww::foundation::FontFamily::Monospace)
                .color(color),
        )
        .max_lines(1)
        .overflow(vieww::text::TextOverflow::Ellipsis)
        .into()
}

// ── layout ───────────────────────────────────────────────────────

pub fn column(spacing: f32, items: Vec<WidgetNode>) -> WidgetNode {
    Flex::column()
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .spacing(spacing)
        .children(items)
        .into()
}

/// A column whose children are as wide as it is.
pub fn stretch(spacing: f32, items: Vec<WidgetNode>) -> WidgetNode {
    Flex::column()
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .spacing(spacing)
        .children(items)
        .into()
}

pub fn row(spacing: f32, items: Vec<WidgetNode>) -> WidgetNode {
    Flex::row()
        .cross_axis_alignment(CrossAxisAlignment::Center)
        .spacing(spacing)
        .children(items)
        .into()
}

pub fn grow(child: impl Into<WidgetNode>) -> WidgetNode {
    Flexible::expanded(1).child(child).into()
}

/// Things in a line that goes onto the next when it runs out of room: a
/// question with its answers, a set of choices. A `row` that can break.
pub fn flow(spacing: f32, items: Vec<WidgetNode>) -> WidgetNode {
    Wrap::new()
        .spacing(spacing)
        .run_spacing(space::S)
        .cross_alignment(WrapCrossAlignment::Center)
        .children(items)
        .into()
}

/// A title with what can be done to it: `leading` at the reading edge and
/// `trailing` pushed to the far one while there is room for both on a line,
/// and `trailing` on a line of its own under it where there is not. Each
/// side wraps within itself too, so three badges or three buttons in a
/// narrow card go onto more lines rather than under its edge.
///
/// What `row(.., [title, gap(), buttons])` was for, without the overflow: a
/// row cannot break, so in a window narrower than its children the last
/// button was cut off.
pub fn spread(leading: Vec<WidgetNode>, trailing: Vec<WidgetNode>) -> WidgetNode {
    let side = |spacing: f32, items: Vec<WidgetNode>| -> WidgetNode {
        Wrap::new()
            .spacing(spacing)
            .run_spacing(space::S)
            .cross_alignment(WrapCrossAlignment::Center)
            .children(items)
            .into()
    };
    Wrap::new()
        .spacing(space::M)
        .run_spacing(space::S)
        .alignment(WrapAlignment::SpaceBetween)
        .cross_alignment(WrapCrossAlignment::Center)
        .children(vec![side(space::M, leading), side(space::S, trailing)])
        .into()
}

pub fn gap() -> WidgetNode {
    grow(SizedBox::new())
}

/// `child` at exactly this width, as tall as it needs to be.
pub fn sized_width(w: f32, child: impl Into<WidgetNode>) -> WidgetNode {
    SizedBox::width(w).child(child).into()
}

pub fn sized(w: f32, h: f32, child: impl Into<WidgetNode>) -> WidgetNode {
    SizedBox::from_size(Size::new(w, h)).child(child).into()
}

pub fn pad(insets: EdgeInsets, child: impl Into<WidgetNode>) -> WidgetNode {
    Container::new().padding(insets).child(child).into()
}

/// Centre `child` horizontally at most `max` wide (the reading column).
pub fn reading(max: f32, child: impl Into<WidgetNode>) -> WidgetNode {
    Align::new(Alignment::TOP_CENTER)
        .child(Constrained::new(Constraints::new(0.0, max, 0.0, f32::INFINITY)).child(child))
        .into()
}

/// How much of the room the chat takes: a chat app's share of the pane,
/// not a reading column's.
const CHAT_FILL: f32 = 0.86;
/// The ceiling on that share: past it a line of prose runs too long to
/// follow, however wide the window grows.
const CHAT_MAX: f32 = 1160.0;

/// The chat column — the thread and the composer under it — at the
/// width a chat app uses: most of the window, not a fixed reading
/// measure floating in margins. A [`LayoutBuilder`] asks the pane how
/// much room it has and sizes the column from the answer, so the
/// conversation widens with the window and stops at the ceiling. No
/// breakpoints: the width is geometry, used exactly, which is the case
/// the builder rebuilds on every change by design.
pub fn chat_column(child: impl Into<WidgetNode>) -> WidgetNode {
    let child = child.into();
    LayoutBuilder::new(move |c: Constraints| {
        reading((c.max_width * CHAT_FILL).min(CHAT_MAX), child.clone())
    })
    .into()
}

pub fn fade(alpha: f32, child: impl Into<WidgetNode>) -> WidgetNode {
    Opacity::new(alpha).child(child).into()
}

thread_local! {
    /// Device pixels in a point, on the screen the window is on.
    static DENSITY: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// Told by [`Ui::pump`](super::Ui::pump), before every frame.
pub fn set_density(ratio: f32) {
    if ratio.is_finite() && ratio > 0.0 {
        DENSITY.set(ratio);
    }
}

/// `v` on a whole device pixel, so that what a page in flight draws is what
/// it drew last frame, somewhere else (`vieww::ui_kit::layer::on_pixel`,
/// for the parts of Wright that are functions rather than widgets).
fn on_pixel(v: f32) -> f32 {
    let ratio = DENSITY.get();
    (v * ratio).round() / ratio
}

pub fn shift(dx: f32, dy: f32, child: impl Into<WidgetNode>) -> WidgetNode {
    Transformed::translate(Offset::new(on_pixel(dx), on_pixel(dy)))
        .child(child)
        .into()
}

pub fn at(left: f32, top: f32, w: f32, h: f32, child: impl Into<WidgetNode>) -> WidgetNode {
    Positioned::new()
        .left(left)
        .top(top)
        .width(w)
        .height(h)
        .child(child)
        .into()
}

/// [`at`] with a reconciliation key, for a stack whose children come and
/// go. Unkeyed, a stack's children are matched to the last frame's by
/// index, so inserting one shifts every slot after it: a page can be laid
/// out for a frame in the slot (and size) of the caption that used to be
/// there. Keyed, each layer keeps its own slot whatever is inserted.
pub fn at_keyed(
    key: impl Into<String>,
    left: f32,
    top: f32,
    w: f32,
    h: f32,
    child: impl Into<WidgetNode>,
) -> WidgetNode {
    Positioned::new()
        .key(key.into())
        .left(on_pixel(left))
        .top(on_pixel(top))
        .width(w)
        .height(h)
        .child(child)
        .into()
}

pub fn layer(child: impl Into<WidgetNode>) -> WidgetNode {
    Positioned::fill().child(child).into()
}

pub fn stack(items: Vec<WidgetNode>) -> WidgetNode {
    Stack::new().fit(StackFit::Expand).children(items).into()
}

/// `child` with clicks passing through it (`ignore == true`).
pub fn inert(ignore: bool, child: impl Into<WidgetNode>) -> WidgetNode {
    IgnorePointer::new().ignoring(ignore).child(child).into()
}

/// Ease from `from` to `to` as `t` goes 0..1, clamped.
pub fn mix(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t.clamp(0.0, 1.0)
}

/// `t` remapped so `a..b` becomes `0..1` (clamped): one phase of a timeline.
pub fn phase(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

pub fn ease(t: f32) -> f32 {
    // Smoothstep: gentle in, gentle out.
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ── surfaces ─────────────────────────────────────────────────────

/// Corner radii, Google-style: generous on surfaces, fully round on controls.
pub mod corner {
    /// Cards, panels, menus.
    pub const CARD: f32 = 16.0;
    /// Large surfaces: dialogs, the settings panel, overview cards.
    pub const PANEL: f32 = 22.0;
    /// Text inputs and boxes inside cards.
    pub const FIELD: f32 = 12.0;
    /// Small fills: rows in a menu, tabs, status-bar buttons.
    pub const SMALL: f32 = 10.0;
    /// Pill-shaped controls (buttons, the composer): half their height.
    pub const PILL: f32 = 18.0;
    /// Chips and badges, about 20 px tall.
    pub const CHIP: f32 = 11.0;
}

/// Rule of the house for every box: **nothing it holds is drawn outside
/// it.** Text that can be long is one line with an ellipsis (`line`,
/// `fill`, `pill`) or wraps inside its width (`para`); a slot is never a
/// fixed size around text; and cards clip as a last resort, so a row that
/// is wider than the card is cut at the card's edge, never painted over
/// its neighbours.
pub fn card(p: &Pal, child: impl Into<WidgetNode>) -> WidgetNode {
    Clip::rounded(corner::CARD)
        .child(
            Container::new()
                .color(p.surface)
                .radius(corner::CARD)
                .border(Border::new(p.line, 1.0))
                .padding(EdgeInsets::symmetric(space::XL, space::L))
                .child(child),
        )
        .into()
}

/// A card that lights a little, in the accent, as the pointer comes to it and
/// under the pointer while it is on it: what can be opened answers before it
/// is touched. Exactly `child` where the device has no effects to spare, and
/// for a finger, which has no approach to read (`vieww::ui_kit::near`).
pub fn lit(p: &Pal, child: impl Into<WidgetNode>) -> WidgetNode {
    vieww::ui_kit::near::Spotlight::new(child)
        .color(p.accent.with_alpha(34))
        .radius(150.0)
        .reach(28.0)
        .corner(corner::CARD)
        .into()
}

pub fn tinted(fill: Color, edge: Color, child: impl Into<WidgetNode>) -> WidgetNode {
    Clip::rounded(corner::CARD)
        .child(
            Container::new()
                .color(fill)
                .radius(corner::CARD)
                .border(Border::new(edge, 1.0))
                .padding(EdgeInsets::symmetric(space::XL, space::L))
                .child(child),
        )
        .into()
}

/// How serious a [`notice`] is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// Something to do before this works (a missing key, a failed download).
    Warn,
    /// Something that went wrong.
    Error,
}

/// A problem, said as a problem: a tinted callout with a mark in the
/// severity's colour and the words in ink, so a long explanation stays
/// readable instead of being a paragraph of yellow or red text. The words
/// stay selectable — they usually contain the command that fixes it.
pub fn notice(p: &Pal, severity: Severity, text: impl Into<String>) -> WidgetNode {
    let hue = match severity {
        Severity::Warn => p.wait,
        Severity::Error => p.bad,
    };
    let fill = match severity {
        Severity::Warn => p.wait_soft,
        Severity::Error => p.surface.lerp(p.bad, 0.12),
    };
    Container::new()
        .color(fill)
        .radius(corner::SMALL)
        .border(Border::new(hue.with_alpha(90), 1.0))
        .padding(EdgeInsets::symmetric(space::M, space::S))
        .child(
            Flex::row()
                .cross_axis_alignment(CrossAxisAlignment::Start)
                .spacing(space::S)
                .children(vec![
                    pad(
                        EdgeInsets::only(0.0, 5.0, 0.0, 0.0),
                        Container::new()
                            .width(6.0)
                            .height(6.0)
                            .radius(3.0)
                            .color(hue),
                    ),
                    grow(copyable(text, size::SMALL, p.ink)),
                ]),
        )
        .into()
}

/// A chip: one line, never wrapping — a pill sizes to its words, and when
/// the room is smaller than the words it ends in an ellipsis instead of
/// growing a second line out of its rounded box.
pub fn pill(label: impl Into<String>, fg: Color, bg: Color) -> WidgetNode {
    Container::new()
        .color(bg)
        .radius(corner::CHIP)
        .padding(EdgeInsets::symmetric(10.0, 3.0))
        .child(line(label, size::CAPTION, fg))
        .into()
}

/// A box at least `min` wide, as wide as its content otherwise — the
/// right way to line up a column of marks or labels (a fixed-size box
/// lets anything longer than the guess spill out of it).
pub fn at_least(min: f32, child: impl Into<WidgetNode>) -> WidgetNode {
    Constrained::new(Constraints::new(min, f32::INFINITY, 0.0, f32::INFINITY))
        .child(child)
        .into()
}

/// A thin progress bar that fills `share` (0..1) of whatever width it
/// is given — the fill is a share of the track, never a guessed width.
pub fn meter_bar(track: Color, fill: Color, share: f32, height: f32) -> WidgetNode {
    let done = (share.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let mut parts: Vec<WidgetNode> = Vec::new();
    if done > 0 {
        parts.push(
            Flexible::expanded(done)
                .child(
                    Container::new()
                        .height(height)
                        .radius(height / 2.0)
                        .color(fill),
                )
                .into(),
        );
    }
    if done < 1000 {
        parts.push(
            Flexible::expanded(1000 - done)
                .child(SizedBox::height(height))
                .into(),
        );
    }
    Container::new()
        .height(height)
        .radius(height / 2.0)
        .color(track)
        .child(Flex::row().children(parts))
        .into()
}

// ── copyable text ────────────────────────────────────────────────

/// Which text is selected (its hash) and where.
type Selected = Option<(u64, vieww::foundation::TextSelection)>;

thread_local! {
    /// The one text selection in the window (like a browser: selecting in
    /// one place clears the other), keyed by the selected text's hash.
    static SELECTION: std::cell::RefCell<Option<Signal<Selected>>> = const { std::cell::RefCell::new(None) };
    /// The pasteboard the window was given (the system one; a memory one
    /// headless), for the Copy buttons.
    static PASTEBOARD: std::cell::RefCell<Option<Rc<dyn vieww::foundation::Clipboard>>> = const { std::cell::RefCell::new(None) };
}

/// Set up copyable text for this thread's window.
pub fn init_copy(rt: &vieww::element::Runtime, clipboard: Rc<dyn vieww::foundation::Clipboard>) {
    SELECTION.with_borrow_mut(|s| *s = Some(rt.signal(None)));
    PASTEBOARD.with_borrow_mut(|c| *c = Some(clipboard));
}

/// Put `text` on the pasteboard. False when there is none.
pub fn copy_text(text: &str) -> bool {
    PASTEBOARD.with_borrow(|c| c.as_ref().is_some_and(|c| c.write_text(text).is_ok()))
}

fn text_key(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Wrapping text a person can select with the pointer and copy (Ctrl/Cmd+C,
/// or Ctrl/Cmd+A then C). Use it for anything worth keeping — replies,
/// plans, errors, paths, results. Not inside something that is itself
/// tapped or dragged: the text takes the pointer.
pub fn copyable(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    let text: String = s.into();
    let Some(sel) = SELECTION.with_borrow(|s| s.clone()) else {
        return para(text, size, color);
    };
    let key = text_key(&text);
    Live::new("copyable", move || {
        let mut value = TextEditingValue::new(text.clone());
        value.selection = match sel.get() {
            Some((k, range)) if k == key => range,
            _ => vieww::foundation::TextSelection::collapsed(0),
        };
        let (on_change, on_select, same) = (sel.clone(), sel.clone(), text.clone());
        TextField::new(value)
            .read_only()
            .show_cursor(false)
            .size(size)
            .color(color)
            .cursor(color, 0.0)
            .selection_color(color.with_alpha(60))
            .on_changed(Rc::new(move |v: TextEditingValue| {
                // Selection and caret moves only: the field is read-only.
                if v.text == same {
                    on_change.set(Some((key, v.selection)));
                }
            }))
            .on_selection(Rc::new(move |range: vieww::foundation::TextSelection| {
                on_select.set(Some((key, range)))
            }))
            .into()
    })
    .into()
}

/// One line of copyable monospace (a path, a hash, a command).
pub fn copyable_mono(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    let text: String = s.into();
    row(
        space::S,
        vec![
            grow(mono(text.clone(), size, color)),
            copy_icon(color, text),
        ],
    )
}

// ── rendered markdown ────────────────────────────────────────────

/// A reply's words, rendered: **bold**, `code`, headings, lists, quotes
/// and fenced blocks — the framework's own [`Markdown`] widget, wearing
/// Wright's palette.
///
/// Smaller models answer in markdown whether or not they were asked to,
/// and a wall of `**asterisks**` where a sentence should be reads as a
/// machine talking at you. This renders what they meant. Plain prose
/// renders exactly as [`para`] would — same size, same ink — so nothing
/// changes for the models that already write plainly.
///
/// The framework's widget reads its colours from the theme it is built
/// under, and the app carries its own palette rather than a
/// [`ThemeData`](vieww_widget::ThemeData) — so the one place the two
/// meet, this function publishes the app's palette as the theme for the
/// markdown's subtree. Inside it, `on_surface` *is* `p.ink` and
/// `surface_variant` *is* `p.surface2`; the two systems cannot drift
/// because this is the only bridge.
pub fn markdown(p: &Pal, text: impl Into<String>) -> WidgetNode {
    let scheme = ColorScheme {
        primary: p.accent,
        on_primary: p.on_accent,
        surface: p.ground,
        on_surface: p.ink,
        surface_variant: p.surface2,
        on_surface_variant: p.muted,
        outline: p.line,
        error: p.bad,
        on_error: Color::WHITE,
        success: p.good,
        on_success: Color::BLACK,
    };
    // The body style the thread's replies already wore: 15 px, the
    // paragraph's own line height, in the theme's ink.
    let mut data = ThemeData::from_colors(scheme);
    data.text = Typography::scale(p.ink);
    data.text.body = TextStyle::new(size::LEAD).color(p.ink).line_height(1.45);
    Theme::new(data).child(Markdown::new(text)).into()
}

/// A small "copy" affordance: puts `text` on the pasteboard.
pub fn copy_icon(color: Color, text: String) -> WidgetNode {
    Semantics::new()
        .label("Copy".to_string())
        .child(
            Pressable::sensed(move |s: Sense| {
                Container::new()
                    .padding(EdgeInsets::symmetric(6.0, 2.0))
                    .radius(corner::SMALL)
                    .color(color.with_alpha((s.hover * 30.0) as u8))
                    .child(line("Copy", size::CAPTION, color))
                    .into()
            })
            .on_tap(move || {
                copy_text(&text);
            }),
        )
        .into()
}

pub fn divider(p: &Pal) -> WidgetNode {
    Container::new().height(1.0).color(p.line).into()
}

// ── buttons ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Primary,
    Secondary,
    Quiet,
}

/// A labelled button. `enabled == false` draws it faded and ignores taps.
pub fn button(
    p: &Pal,
    label: &str,
    look: Look,
    enabled: bool,
    on_tap: impl Fn() + 'static,
) -> WidgetNode {
    let p = *p;
    let label = label.to_string();
    let body = Pressable::sensed(move |s: Sense| {
        let (bg, fg, edge) = match look {
            Look::Primary => (p.accent, p.on_accent, p.accent),
            Look::Secondary => (p.surface2, p.ink, p.line_strong),
            Look::Quiet => (Color::rgba(0, 0, 0, 0), p.muted, Color::rgba(0, 0, 0, 0)),
        };
        let bg = if s.hover > 0.0 && look != Look::Primary {
            p.surface2.lerp(p.line_strong, 0.35 * s.hover)
        } else {
            bg
        };
        let bg = if look == Look::Primary {
            bg.lerp(Color::hex(0x000000), 0.12 * s.press)
        } else {
            bg
        };
        Container::new()
            .color(bg)
            .radius(corner::PILL)
            .border(Border::new(edge, 1.0))
            .padding(EdgeInsets::symmetric(space::L, 8.0))
            .child(t(label.clone(), size::UI, fg))
            .into()
    });
    let node: WidgetNode = if enabled {
        body.on_tap(on_tap).into()
    } else {
        body.into()
    };
    fade(if enabled { 1.0 } else { 0.45 }, inert(!enabled, node))
}

/// A square icon button with a tooltip-ish label for screen readers.
pub fn icon_button(
    p: &Pal,
    glyph: Glyph,
    label: &str,
    active: bool,
    on_tap: impl Fn() + 'static,
) -> WidgetNode {
    let p = *p;
    let label = label.to_string();
    Semantics::new()
        .label(label)
        .child(
            Pressable::sensed(move |s: Sense| {
                let (bg, fg) = if active {
                    (p.accent, p.on_accent)
                } else {
                    (
                        p.surface2
                            .lerp(p.line_strong, 0.4 * s.hover)
                            .with_alpha((s.hover * 255.0) as u8),
                        p.ink,
                    )
                };
                Container::new()
                    .width(32.0)
                    .height(32.0)
                    .radius(16.0)
                    .color(bg)
                    .alignment(Alignment::CENTER)
                    .child(glyph.draw(16.0, fg))
                    .into()
            })
            .on_tap(on_tap),
        )
        .into()
}

/// A labelled toolbar button: icon, word, optional badge.
pub fn tool_button(
    p: &Pal,
    glyph: Glyph,
    label: &str,
    badge: Option<String>,
    active: bool,
    on_tap: impl Fn() + 'static,
) -> WidgetNode {
    let p = *p;
    let label = label.to_string();
    Pressable::sensed(move |s: Sense| {
        let (bg, fg, edge) = if active {
            (p.accent, p.on_accent, p.accent)
        } else {
            (p.surface.lerp(p.surface2, s.hover), p.ink, p.line)
        };
        let mut items = vec![glyph.draw(15.0, fg), t(label.clone(), size::SMALL, fg)];
        if let Some(n) = &badge {
            items.push(
                Container::new()
                    .color(if active {
                        p.on_accent.with_alpha(60)
                    } else {
                        p.accent_soft
                    })
                    .radius(9.0)
                    .padding(EdgeInsets::symmetric(7.0, 1.0))
                    .child(t(
                        n.clone(),
                        size::CAPTION,
                        if active { p.on_accent } else { p.accent_ink },
                    ))
                    .into(),
            );
        }
        Container::new()
            .color(bg)
            .radius(16.0)
            .border(Border::new(edge, 1.0))
            .padding(EdgeInsets::symmetric(space::L, 7.0))
            .child(row(space::S, items))
            .into()
    })
    .on_tap(on_tap)
    .into()
}

/// A tappable region with no look of its own.
pub fn tap(
    child: impl Into<WidgetNode> + Clone + 'static,
    on_tap: impl Fn() + 'static,
) -> WidgetNode {
    let child: WidgetNode = child.into();
    Pressable::new(move |_| child.clone()).on_tap(on_tap).into()
}

// ── icons ────────────────────────────────────────────────────────

/// Stroke icons on a 24-unit grid, drawn (no font, no asset).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Plus,
    Close,
    Send,
    Mic,
    Stop,
    Gear,
    Sessions,
    Engine,
    Done,
    Waiting,
    Queued,
    Skipped,
    Failed,
    Cached,
    File,
    Folder,
    Theme,
    Help,
    Restore,
    Down,
}

impl Glyph {
    pub fn draw(self, side: f32, color: Color) -> WidgetNode {
        CustomPaint::sized(
            Size::new(side, side),
            GlyphPainter {
                glyph: self,
                color,
                turn: 0.0,
            },
        )
        .into()
    }
    /// A spinner arc, rotated by `turn` (0..1).
    pub fn spinner(side: f32, color: Color, turn: f32) -> WidgetNode {
        CustomPaint::sized(
            Size::new(side, side),
            GlyphPainter {
                glyph: Glyph::Queued,
                color,
                turn: turn + 10.0,
            },
        )
        .into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct GlyphPainter {
    glyph: Glyph,
    color: Color,
    /// >= 10 means "spinner at turn - 10".
    turn: f32,
}

fn arc(cx: f32, cy: f32, r: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    let n = 28;
    (0..=n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn circle(r: f32) -> Vec<(f32, f32)> {
    arc(12.0, 12.0, r, 0.0, std::f32::consts::TAU)
}

impl GlyphPainter {
    fn strokes(&self) -> Vec<Vec<(f32, f32)>> {
        use std::f32::consts::{PI, TAU};
        if self.turn >= 10.0 {
            let start = (self.turn - 10.0) * TAU;
            return vec![arc(12.0, 12.0, 8.0, start, start + 1.5 * PI)];
        }
        match self.glyph {
            Glyph::Plus => vec![
                vec![(12.0, 5.0), (12.0, 19.0)],
                vec![(5.0, 12.0), (19.0, 12.0)],
            ],
            Glyph::Close => vec![
                vec![(6.0, 6.0), (18.0, 18.0)],
                vec![(18.0, 6.0), (6.0, 18.0)],
            ],
            Glyph::Send => vec![
                vec![(5.0, 12.0), (19.0, 12.0)],
                vec![(13.0, 6.0), (19.0, 12.0), (13.0, 18.0)],
            ],
            Glyph::Mic => {
                let mut capsule = arc(12.0, 7.0, 3.0, PI, TAU);
                capsule.extend(arc(12.0, 12.0, 3.0, 0.0, PI));
                capsule.push(capsule[0]);
                vec![
                    capsule,
                    arc(12.0, 12.0, 6.5, 0.15, PI - 0.15),
                    vec![(12.0, 18.5), (12.0, 21.0)],
                ]
            }
            Glyph::Stop => vec![vec![
                (7.0, 7.0),
                (17.0, 7.0),
                (17.0, 17.0),
                (7.0, 17.0),
                (7.0, 7.0),
            ]],
            Glyph::Down => vec![vec![(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]],
            Glyph::Gear => {
                let mut v = vec![circle(3.2), circle(7.0)];
                for k in 0..8 {
                    let a = k as f32 * TAU / 8.0;
                    v.push(vec![
                        (12.0 + 7.0 * a.cos(), 12.0 + 7.0 * a.sin()),
                        (12.0 + 9.5 * a.cos(), 12.0 + 9.5 * a.sin()),
                    ]);
                }
                v
            }
            Glyph::Sessions => vec![
                vec![
                    (3.0, 5.0),
                    (10.0, 5.0),
                    (10.0, 19.0),
                    (3.0, 19.0),
                    (3.0, 5.0),
                ],
                vec![
                    (14.0, 5.0),
                    (21.0, 5.0),
                    (21.0, 19.0),
                    (14.0, 19.0),
                    (14.0, 5.0),
                ],
            ],
            Glyph::Engine => vec![
                arc(5.0, 12.0, 2.5, 0.0, TAU),
                arc(19.0, 6.0, 2.5, 0.0, TAU),
                arc(19.0, 18.0, 2.5, 0.0, TAU),
                vec![(7.3, 11.0), (16.7, 7.0)],
                vec![(7.3, 13.0), (16.7, 17.0)],
            ],
            Glyph::Done => vec![circle(9.0), vec![(8.0, 12.5), (10.6, 15.0), (16.0, 9.5)]],
            Glyph::Waiting => vec![circle(9.0), vec![(12.0, 7.5), (12.0, 12.0), (15.0, 14.0)]],
            Glyph::Queued => vec![circle(9.0)],
            Glyph::Skipped => vec![circle(9.0), vec![(8.0, 12.0), (16.0, 12.0)]],
            Glyph::Failed => vec![
                circle(9.0),
                vec![(9.0, 9.0), (15.0, 15.0)],
                vec![(15.0, 9.0), (9.0, 15.0)],
            ],
            Glyph::Cached => vec![
                arc(12.0, 12.0, 8.0, -PI * 0.25, PI * 1.5),
                vec![(17.0, 2.5), (17.7, 6.4), (13.8, 6.9)],
            ],
            Glyph::File => vec![
                vec![
                    (6.0, 3.0),
                    (14.0, 3.0),
                    (18.0, 7.0),
                    (18.0, 21.0),
                    (6.0, 21.0),
                    (6.0, 3.0),
                ],
                vec![(14.0, 3.0), (14.0, 7.0), (18.0, 7.0)],
            ],
            Glyph::Folder => vec![vec![
                (3.0, 6.0),
                (9.0, 6.0),
                (11.0, 8.5),
                (21.0, 8.5),
                (21.0, 19.0),
                (3.0, 19.0),
                (3.0, 6.0),
            ]],
            Glyph::Theme => vec![circle(8.0), vec![(12.0, 4.0), (12.0, 20.0)]],
            Glyph::Help => vec![
                circle(9.0),
                arc(12.0, 9.8, 2.6, PI, TAU + 0.6),
                vec![(13.6, 11.7), (12.0, 13.4), (12.0, 14.4)],
                vec![(12.0, 17.0), (12.0, 17.3)],
            ],
            Glyph::Restore => vec![
                arc(12.0, 12.0, 8.0, PI * 0.75, PI * 2.6),
                vec![(3.5, 9.0), (6.3, 12.6), (9.6, 10.0)],
            ],
        }
    }
}

impl CustomPainter for GlyphPainter {
    fn paint(&self, size: Size) -> Vec<DrawInstruction> {
        let s = size.width.min(size.height) / 24.0;
        let w = 1.9 * s;
        let mut out = Vec::new();
        for path in self.strokes() {
            let pts: Vec<Offset> = path
                .iter()
                .map(|&(x, y)| Offset::new(x * s, y * s))
                .collect();
            for seg in pts.windows(2) {
                out.push(DrawInstruction::DrawLine {
                    from: seg[0],
                    to: seg[1],
                    color: self.color,
                    width: w,
                });
            }
            for p in &pts {
                out.push(DrawInstruction::FillCircle {
                    center: *p,
                    radius: w / 2.0,
                    color: self.color,
                });
            }
        }
        out
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn should_repaint(&self, previous: &dyn CustomPainter) -> bool {
        previous.as_any().downcast_ref::<GlyphPainter>() != Some(self)
    }
}

// ── reactive regions ─────────────────────────────────────────────

/// A region that rebuilds on its own.
///
/// Every signal read inside `f` subscribes **this** element, not the screen
/// around it — so a spinner reading the clock repaints a 16-pixel square,
/// not the window. Wrap anything that reads a fast-changing signal in one.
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

// ── springs ──────────────────────────────────────────────────────

/// A value that moves like a physical thing towards `target`.
///
/// What makes motion feel fluid rather than animated is continuity: a
/// curve restarts from rest every time its target changes, so a card that
/// is redirected mid-flight stops dead and sets off again. A spring keeps
/// its velocity — redirected, it bends towards the new target; released by
/// a finger, it carries on at the finger's speed ([`kick`](Self::kick)) and
/// settles. Every new motion in Wright (the question cards, the agent
/// sheet, the edit bar, chips) is one of these.
pub struct Spring {
    target: f32,
    from: Option<f32>,
    stiffness: f32,
    damping: f32,
    /// (sequence, velocity): a new sequence sets the velocity once.
    kick: Option<(u64, f32)>,
    /// Follow the target exactly (a finger is on it).
    held: bool,
    /// This spring carries a whole page or pane (see [`travel`](Self::travel)).
    travel: bool,
    key: Option<Key>,
    builder: Rc<dyn Fn(f32) -> WidgetNode>,
}

impl Spring {
    /// A lively spring: arrives in ~250 ms with a hint of overshoot.
    pub fn new(target: f32) -> Spring {
        Spring {
            target,
            from: None,
            stiffness: 420.0,
            damping: 2.0 * 420f32.sqrt() * 0.78,
            kick: None,
            held: false,
            travel: false,
            key: None,
            builder: Rc::new(|_| SizedBox::shrink().into()),
        }
    }
    /// Calmer: no overshoot, for things that should not bounce (text, bars).
    pub fn calm(target: f32) -> Spring {
        Spring {
            damping: 2.0 * 420f32.sqrt(),
            ..Spring::new(target)
        }
    }
    /// Where a freshly mounted one starts (an entrance).
    pub fn from(mut self, start: f32) -> Spring {
        self.from = Some(start);
        self
    }
    /// Set the velocity (units per second) once per new `seq`: a fling.
    pub fn kick(mut self, seq: u64, velocity: f32) -> Spring {
        self.kick = Some((seq, velocity));
        self
    }
    /// Track the target exactly while `held` (a finger dragging it).
    pub fn held(mut self, held: bool) -> Spring {
        self.held = held;
        self
    }
    /// This spring moves a whole page or pane, not a control. Such a move
    /// redraws most of the window every frame, so on a computer that was
    /// measured dropping frames through it (the quality governor's "still"
    /// level) the page arrives in place instead of travelling late.
    pub fn travel(mut self) -> Spring {
        self.travel = true;
        self
    }
    pub fn key(mut self, key: impl Into<Key>) -> Spring {
        self.key = Some(key.into());
        self
    }
    pub fn build(mut self, f: impl Fn(f32) -> WidgetNode + 'static) -> Spring {
        self.builder = Rc::new(f);
        self
    }
    /// As a node (where `.into()` cannot infer its target).
    pub fn into_node(self) -> WidgetNode {
        self.into()
    }
}

impl std::fmt::Debug for Spring {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Spring({})", self.target)
    }
}

/// Where a [`Spring`] is, across rebuilds.
#[derive(Debug)]
pub struct SpringState {
    x: f32,
    v: f32,
    to: f32,
    k: f32,
    c: f32,
    held: bool,
    last: Option<Duration>,
    kick_seen: Option<u64>,
    moving: bool,
}

impl SpringState {
    /// Close enough to call it still (scaled to the distance travelled).
    fn settled(&self) -> bool {
        let scale = self.to.abs().max(1.0);
        (self.x - self.to).abs() < 1e-3 * scale && self.v.abs() < 1e-2 * scale
    }
}

impl vieww::widget::ElementState for SpringState {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn widget_updated(&mut self, widget: &WidgetNode) {
        let Some(w) = widget.downcast_ref::<Spring>() else {
            return;
        };
        self.k = w.stiffness;
        self.c = w.damping;
        self.held = w.held;
        if let Some((seq, vel)) = w.kick {
            if self.kick_seen != Some(seq) {
                self.kick_seen = Some(seq);
                self.v = vel;
                self.moving = true;
            }
        }
        if (w.target - self.to).abs() > f32::EPSILON {
            self.to = w.target;
            self.moving = true;
        }
        if self.held {
            self.x = self.to;
            self.v = 0.0;
            self.moving = false;
            self.last = None;
        }
    }
    fn tick(&mut self, now: Duration) -> bool {
        if !self.moving {
            self.last = None;
            return false;
        }
        let dt = match self.last {
            // A frame that took long (a stall, a debugger) moves at most one
            // 30 fps step: motion stays smooth instead of teleporting.
            Some(t) => now.saturating_sub(t).as_secs_f32().min(1.0 / 30.0),
            None => 1.0 / 120.0,
        };
        self.last = Some(now);
        // Semi-implicit Euler in 2 ms steps: stable at any stiffness used here.
        let steps = (dt / 0.002).ceil().max(1.0) as u32;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let a = -self.k * (self.x - self.to) - self.c * self.v;
            self.v += a * h;
            self.x += self.v * h;
        }
        if self.settled() {
            self.x = self.to;
            self.v = 0.0;
            self.moving = false;
        }
        true
    }
    fn is_animating(&self) -> bool {
        self.moving
    }
}

impl Widget for Spring {
    fn debug_name(&self) -> &'static str {
        "Spring"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }
    fn create_state(&self) -> Option<Box<dyn vieww::widget::ElementState>> {
        let start = if self.held {
            self.target
        } else {
            self.from.unwrap_or(self.target)
        };
        let (kick_seen, v) = match self.kick {
            Some((seq, vel)) => (Some(seq), vel),
            None => (None, 0.0),
        };
        Some(Box::new(SpringState {
            x: start,
            v,
            to: self.target,
            k: self.stiffness,
            c: self.damping,
            held: self.held,
            last: None,
            kick_seen,
            moving: (start - self.target).abs() > f32::EPSILON || v != 0.0,
        }))
    }
    fn build(&self, ctx: &Ctx) -> WidgetNode {
        // Reduce Motion: no travel, no bounce — the thing is where it is
        // going. The framework settles its own animations through its
        // ticker registry; a spring keeps its own state, so it reads the
        // preference here (it is inherited, and the driver re-publishes it
        // the moment the person changes it). A spring that carries a page
        // also lands at once where the device may not travel.
        let reduce = vieww::widget::AccessibilityOf::of(ctx).reduce_motion;
        if reduce || (self.travel && !vieww::ui_kit::layer::travels(ctx)) {
            if let Some(h) = ctx.state_handle() {
                if let Some(st) = h.borrow_mut().as_any_mut().downcast_mut::<SpringState>() {
                    st.x = self.target;
                    st.to = self.target;
                    st.v = 0.0;
                    st.moving = false;
                    st.last = None;
                    st.kick_seen = self.kick.map(|(seq, _)| seq);
                }
            }
            return (self.builder)(self.target);
        }
        let x = ctx.state(|s: &SpringState| s.x).unwrap_or(self.target);
        (self.builder)(x)
    }
}
vieww::widget::widget_node_from!(Spring);

/// Springs in from below and fades in: how new cards arrive. `key` makes
/// each arrival its own (a new key = a new entrance).
pub fn arrive(key: impl Into<Key>, child: impl Into<WidgetNode>) -> WidgetNode {
    let child: WidgetNode = child.into();
    Spring::new(1.0)
        .from(0.0)
        .key(key)
        .build(move |k| {
            let k = k.clamp(0.0, 1.2);
            fade(k.min(1.0), shift(0.0, (1.0 - k) * 18.0, child.clone()))
        })
        .into()
}

/// Moves smoothly to `target`; `snap` jumps instead (a finger is dragging).
///
/// Every glide in Wright carries something large — the page track, the
/// postcard, a reply card turning over — so it also jumps where the device
/// may not travel ([`vieww::ui_kit::layer::travels`]).
pub fn glide(
    target: f32,
    ms: u64,
    snap: bool,
    build: impl Fn(f32) -> WidgetNode + 'static,
) -> WidgetNode {
    Glide {
        target,
        ms,
        snap,
        build: Rc::new(build),
    }
    .into()
}

struct Glide {
    target: f32,
    ms: u64,
    snap: bool,
    build: Rc<dyn Fn(f32) -> WidgetNode>,
}

impl std::fmt::Debug for Glide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Glide({})", self.target)
    }
}

impl Widget for Glide {
    fn debug_name(&self) -> &'static str {
        "Glide"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, ctx: &Ctx) -> WidgetNode {
        let still = self.snap || !vieww::ui_kit::layer::travels(ctx);
        let build = Rc::clone(&self.build);
        Animated::new(self.target)
            .duration(Duration::from_millis(if still { 0 } else { self.ms }))
            .curve(Curve::EASE_OUT)
            .build(move |v| build(v))
            .into()
    }
}
vieww::widget::widget_node_from!(Glide);

// ── scrolling ────────────────────────────────────────────────────

/// Where a scroll area is, and how long its window and content are.
///
/// The offset may be set past the end (`to_end`): it is clamped where it is
/// drawn, so "stay at the bottom" survives content arriving later.
#[derive(Clone)]
pub struct ScrollState {
    pub offset: Signal<f32>,
    /// (window, content) lengths, reported by layout.
    pub extent: Signal<(f32, f32)>,
    /// Release velocity of a fling, px/s (positive scrolls down). Decays in
    /// [`step_flings`].
    velocity: Rc<std::cell::Cell<f32>>,
}

thread_local! {
    /// Every scroll area's fling state, so one per-frame call can carry them
    /// all (weak: a closed session's area just drops out).
    static FLINGS: std::cell::RefCell<Vec<(std::rc::Weak<std::cell::Cell<f32>>, ScrollState)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Per-second multiplier on a fling's speed: it loses ~95% in a second, the
/// feel of a phone's list rather than a flywheel.
const FLING_FRICTION: f32 = 0.05;
/// Below this speed (px/s) a fling is over.
const FLING_STOP: f32 = 24.0;
/// A page key moves this much of the window, leaving a line of context.
const PAGE_FRACTION: f32 = 0.9;

/// Advance every fling by `dt` seconds. Returns whether any is still moving,
/// which is what keeps the frame loop awake.
pub fn step_flings(dt: f32) -> bool {
    let live: Vec<ScrollState> = FLINGS.with(|f| {
        let mut f = f.borrow_mut();
        f.retain(|(w, _)| w.strong_count() > 0);
        f.iter().map(|(_, s)| s.clone()).collect()
    });
    let mut moving = false;
    for s in live {
        moving |= s.step(dt);
    }
    moving
}

impl ScrollState {
    pub fn new(rt: &vieww::element::Runtime) -> ScrollState {
        let state = ScrollState {
            offset: rt.signal(0.0),
            extent: rt.signal((0.0, 0.0)),
            velocity: Rc::new(std::cell::Cell::new(0.0)),
        };
        FLINGS.with(|f| {
            f.borrow_mut()
                .push((Rc::downgrade(&state.velocity), state.clone()))
        });
        state
    }
    /// Start a fling at `v` px/s (positive = towards the end).
    pub fn fling(&self, v: f32) {
        self.velocity.set(v);
    }
    /// Stop any fling (a finger or wheel has taken over).
    pub fn halt(&self) {
        self.velocity.set(0.0);
    }
    /// One frame of fling physics; whether it is still moving.
    pub fn step(&self, dt: f32) -> bool {
        let v = self.velocity.get();
        if v.abs() < FLING_STOP {
            self.velocity.set(0.0);
            return false;
        }
        let before = self.at();
        self.by(v * dt);
        // Hitting an end ends the fling there rather than pushing on it.
        if (self.at() - before).abs() < 0.01 {
            self.velocity.set(0.0);
            return false;
        }
        self.velocity.set(v * FLING_FRICTION.powf(dt));
        true
    }
    /// PageUp / PageDown: a window less a line, up (`-1`) or down (`1`).
    pub fn page(&self, dir: f32) {
        self.halt();
        let (view, _) = self.extent.get();
        self.by(dir * view * PAGE_FRACTION);
    }
    pub fn to_start(&self) {
        self.halt();
        self.offset.set(0.0);
    }
    fn max(&self) -> f32 {
        let (view, content) = self.extent.get();
        (content - view).max(0.0)
    }
    /// Where it really is (the stored offset may be past the end).
    pub fn at(&self) -> f32 {
        self.offset.get().clamp(0.0, self.max())
    }
    pub fn by(&self, dy: f32) {
        self.offset.set((self.at() + dy).clamp(0.0, self.max()));
    }
    pub fn to_end(&self) {
        self.offset.set(f32::MAX);
    }
}

/// A vertical scroll area: wheel, trackpad or drag moves it, and a thin
/// scroll bar on the right shows where you are and can be dragged — for
/// everyone without a trackpad.
pub fn scroll_area(ui: &super::Ui, state: &ScrollState, child: WidgetNode) -> WidgetNode {
    let (ui, state) = (ui.clone(), state.clone());
    Live::new("scroll-area", move || {
        let p = ui.pal();
        let (view, content) = state.extent.get();
        let at = state.at();
        let (wheel, release, ext) = (state.clone(), state.clone(), state.extent.clone());
        let body: WidgetNode = Scrollable::vertical(at)
            .on_drag(Rc::new(move |d: vieww::foundation::DragDetails| {
                wheel.halt();
                wheel.by(-d.delta.dy)
            }))
            .on_drag_end(Rc::new(move |d: vieww::foundation::DragDetails| {
                // The finger lifts moving: carry on (kinetic scroll).
                release.fling(-d.velocity.dy)
            }))
            .on_extents(Rc::new(move |e: ScrollExtents| {
                if ext.get() != (e.viewport, e.content) {
                    ext.set((e.viewport, e.content));
                }
            }))
            .child(child.clone())
            .into();
        if content <= view + 1.0 || view <= 0.0 {
            return body;
        }
        // Content scrolled up under the top edge fades into the page
        // instead of being cut by a hard line: a card half under the edge
        // (or under the stop banner just above it) once read as a drawing
        // fault — a stray hairline of a bubble, a header sliced in two.
        let edge: Option<WidgetNode> = (at > 0.5).then(|| {
            Positioned::new()
                .left(0.0)
                .right(0.0)
                .top(0.0)
                .child(
                    IgnorePointer::new().child(
                        Container::new().height(TOP_FADE).gradient(
                            Gradient::vertical()
                                .with_stops(&[(0.0, p.ground), (1.0, p.ground.with_alpha(0))]),
                        ),
                    ),
                )
                .into()
        });
        // The thumb: as tall as the window is of the content, never tiny.
        let track = view - 8.0;
        let thumb = (track * view / content).clamp(36.0, track);
        let top = 4.0 + (track - thumb) * at / (content - view);
        let (drag, per_px) = (state.clone(), (content - view) / (track - thumb).max(1.0));
        let bar: WidgetNode = GestureDetector::new()
            .on_drag_update(move |d: vieww::foundation::DragDetails| drag.by(d.delta.dy * per_px))
            .child(Pressable::sensed(move |s: Sense| {
                Container::new()
                    .width(if s.hover > 0.0 || s.press > 0.0 {
                        8.0
                    } else {
                        6.0
                    })
                    .height(thumb)
                    .radius(4.0)
                    .color(p.ink.with_alpha(if s.press > 0.0 {
                        140
                    } else if s.hover > 0.0 {
                        110
                    } else {
                        60
                    }))
                    .into()
            }))
            .into();
        let mut layers = vec![body];
        layers.extend(edge);
        layers.push(Positioned::new().right(3.0).top(top).child(bar).into());
        Stack::new().fit(StackFit::Expand).children(layers).into()
    })
    .into()
}

/// How tall the fade is where scrolled content meets a scroll area's top.
pub const TOP_FADE: f32 = 28.0;

// ── keyboard ─────────────────────────────────────────────────────

/// Wraps the whole shell so keys that nothing inside wanted reach the
/// app's shortcuts. Keys bubble outward from focus; a text field takes
/// ordinary typing (Space included) before anything here sees it.
pub struct Keys {
    pub handle: Rc<dyn Fn(&KeyEvent) -> bool>,
    pub child: WidgetNode,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keys")
    }
}

impl Widget for Keys {
    fn debug_name(&self) -> &'static str {
        "Keys"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::RenderSingleChild(&self.child)
    }
}
vieww::widget::widget_node_from!(Keys);

pub struct RenderKeys {
    pub handle: Rc<dyn Fn(&KeyEvent) -> bool>,
}

impl std::fmt::Debug for RenderKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RenderKeys")
    }
}

impl RenderObject for RenderKeys {
    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, constraints: Constraints) -> Size {
        let Some(&child) = ctx.children().first() else {
            return constraints.smallest();
        };
        let size = ctx.layout_child(child, constraints);
        ctx.place_child(child, Offset::ZERO);
        size
    }
    fn is_focusable(&self) -> bool {
        true
    }
    fn handle_key(&self, event: &KeyEvent) -> bool {
        (self.handle)(event)
    }
    fn layout_differs(&self, _new: &dyn RenderObject) -> bool {
        false
    }
    fn debug_name(&self) -> &'static str {
        "Keys"
    }
}

#[cfg(test)]
mod spring_tests {
    use super::*;
    use vieww::widget::ElementState;

    fn state(target: f32, from: f32) -> Box<dyn ElementState> {
        Spring::new(target).from(from).create_state().unwrap()
    }

    fn x(s: &dyn ElementState) -> f32 {
        s.as_any().downcast_ref::<SpringState>().unwrap().x
    }

    fn run(s: &mut dyn ElementState, from_ms: u64, ms: u64) {
        for t in (from_ms..from_ms + ms).step_by(8) {
            s.tick(Duration::from_millis(t));
        }
    }

    #[test]
    fn a_spring_arrives_and_rests() {
        let mut s = state(1.0, 0.0);
        assert!(s.is_animating());
        run(s.as_mut(), 0, 1500);
        assert!((x(s.as_ref()) - 1.0).abs() < 1e-6);
        assert!(!s.is_animating(), "it settles, and stops asking for frames");
    }

    #[test]
    fn redirected_mid_flight_it_bends_instead_of_stopping() {
        let mut s = state(100.0, 0.0);
        run(s.as_mut(), 0, 80);
        let before = x(s.as_ref());
        // New target behind it: a curve would restart from rest; the spring
        // keeps moving forward a little before it turns.
        s.widget_updated(&Spring::new(0.0).into());
        s.tick(Duration::from_millis(88));
        assert!(x(s.as_ref()) > before, "it carried its velocity");
        run(s.as_mut(), 96, 1500);
        assert!(x(s.as_ref()).abs() < 0.2);
    }

    #[test]
    fn under_reduce_motion_it_is_already_there() {
        use vieww::foundation::Accessibility;
        let reduced = Accessibility {
            reduce_motion: true,
            ..Accessibility::default()
        };
        let mut driver = vieww::render::FrameDriver::new(Size::new(200.0, 100.0));
        let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = seen.clone();
        let target = driver.elements().runtime().signal(0.0f32);
        let t2 = target.clone();
        driver.set_root(Live::new("spring-rm", move || {
            let log = log.clone();
            let to = t2.get();
            Spring::new(to)
                .from(to - 100.0)
                .kick(1, 5000.0)
                .key("s")
                .build(move |x| {
                    log.borrow_mut().push(x);
                    SizedBox::shrink().into()
                })
                .into()
        }));
        // The preference arrives (at startup, or turned on mid-flight): it
        // rebuilds before anything is drawn, so count from here.
        driver.set_accessibility(reduced);
        seen.borrow_mut().clear();
        driver.draw_frame_at(Duration::from_millis(16));
        assert_eq!(
            *seen.borrow().last().unwrap(),
            0.0,
            "an entrance lands at once"
        );
        target.set(50.0);
        driver.draw_frame_at(Duration::from_millis(32));
        driver.draw_frame_at(Duration::from_millis(48));
        assert!(
            seen.borrow().iter().all(|x| *x == 0.0 || *x == 50.0),
            "never in between: {:?}",
            seen.borrow()
        );
        assert_eq!(*seen.borrow().last().unwrap(), 50.0);
    }

    #[test]
    fn held_it_follows_exactly_and_a_kick_carries_on() {
        let mut s = state(0.0, 0.0);
        s.widget_updated(&Spring::new(40.0).held(true).into());
        assert_eq!(x(s.as_ref()), 40.0);
        // Let go with speed: it overshoots in that direction first.
        s.widget_updated(&Spring::new(40.0).kick(1, 2000.0).into());
        s.tick(Duration::from_millis(0));
        s.tick(Duration::from_millis(30));
        assert!(x(s.as_ref()) > 40.0);
        // The same kick again does nothing new.
        let v = s.as_any().downcast_ref::<SpringState>().unwrap().v;
        s.widget_updated(&Spring::new(40.0).kick(1, 2000.0).into());
        assert_eq!(s.as_any().downcast_ref::<SpringState>().unwrap().v, v);
    }
}
