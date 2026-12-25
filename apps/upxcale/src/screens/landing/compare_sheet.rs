//! Before and after, with a divider you drag.
//!
//! Mirrors `prototype/screens/landing/compare-sheet.css`.
//!
//! vieww mapping: `BottomSheet`-shaped composition — `Stack` + `Positioned` +
//! `Clip` + `Image` + `LayoutBuilder` + `GestureDetector` + `Button`, with a
//! `KeyListener` and slider `Semantics` so the divider is a keyboard and
//! screen-reader control as well.
//!
//! # How the reveal actually works
//!
//! Both photographs are laid out at the full size of the stage, one on top of
//! the other. The top one — the upscaled result — is wrapped in a
//! `Clip::path` whose path is a rectangle covering only the left `t` of the
//! stage. So the two images stay in register no matter where the divider is,
//! and moving it changes a clip rather than a layout. That is the property the
//! whole control depends on: if the top image were *resized* to `t` of the
//! width, the two halves would show different parts of the picture and the
//! comparison would be meaningless.
//!
//! The clip path needs the stage's real size, which is not known when `build`
//! runs — so the stage is wrapped in a `LayoutBuilder`, which reports the
//! constraints its child was offered and rebuilds when they change. That is
//! also what makes the drag arithmetic correct: `local.dx / width` is a
//! fraction only if `width` is the width the stage was actually given.
//!
//! # Why this is not `vieww_widget::Slider`
//!
//! `Slider` is a track and a thumb with its own 20pt geometry and its own
//! gesture handling, and none of that is wanted here — the draggable thing is
//! the full height of the stage, and the "track" is the photograph. The
//! prototype described the divider as a `Slider`; building it that way would
//! mean fighting the control for its appearance. A `GestureDetector` over the
//! stage is the honest spelling.

use std::rc::Rc;

use vieww_foundation::{
    Alignment, BoxFit, Color, Constraints, EdgeInsets, Image as Pixels, Offset, Path, Rect, Size,
};
use vieww_widget::prelude::*;
use vieww_widget::{widget_node_from, KeyListener, SemanticRole, Semantics};

use crate::icons;
use crate::photos::Photo;
use crate::screens::landing::measure;
use crate::theme;

/// How much of the screen height the sheet takes.
const SHEET_FRACTION: f32 = 0.82;

/// The diameter of the round drag handle.
const HANDLE: f32 = 44.0;

/// The before/after sheet.
pub struct CompareSheet {
    pub photo: &'static Photo,
    /// The source, drawn underneath and revealed on the right.
    pub before: Option<Pixels>,
    /// The upscaled result, clipped to the left of the divider.
    pub after: Option<Pixels>,
    /// The plain 4x resample at the result's size — the control the
    /// measurements strip measures against. The stage shows the eye's
    /// comparison (source vs result); the chart shows the ruler's (plain 4x
    /// vs sharpened 4x, same pixels-per-edge, differing only by the unsharp
    /// pass). `None` until both a result and its source are available.
    pub baseline: Option<Pixels>,
    /// Divider position, 0..=1.
    pub divider: f32,
    /// Called with a new fraction as the finger moves.
    pub on_divider: Rc<dyn Fn(f32)>,
    pub on_close: Rc<dyn Fn()>,
    pub on_save: Rc<dyn Fn()>,
}

impl Widget for CompareSheet {
    fn debug_name(&self) -> &'static str {
        "CompareSheet"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let theme_data = *ThemeData::of(ctx);
        let gap = theme_data.metrics.gap;
        let corner = theme_data.metrics.corner * 2.4;

        // The sheet's content column. Padding lives here; the paint
        // (fill, corner, shadow) lives on the wrapper *outside* the clip, so
        // the shadow is not clipped away by the very corner it follows.
        let body = Container::new()
            .padding(EdgeInsets::only(gap * 1.5, gap * 1.5, gap * 1.5, gap * 2.0))
            .child({
                let column = Flex::column()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .spacing(gap * 1.5)
                    .children(children![
                        grabber(&theme_data),
                        header(&theme_data, self.photo, &self.on_close),
                        // The stage takes everything left over.
                        Flexible::expanded(1).child(self.stage(&theme_data)),
                    ]);
                // What the stage is showing, measured like with like: the
                // plain-4x control and the sharpened result at the same
                // pixel pitch, with the divider carried onto the chart.
                // Absent until both are decoded — a skeleton stage gets a
                // skeleton chart, not a half-drawn one.
                let column = match measure::measurements_row(
                    &theme_data,
                    &self.baseline,
                    &self.after,
                    self.divider,
                ) {
                    Some(measurements) => column.push(measurements),
                    None => column,
                };
                column.push(footer(&theme_data, &self.on_save, &self.on_close))
            });

        let sheet = Container::new()
            .decoration(
                BoxDecoration::new()
                    .color(theme_data.colors.surface_variant)
                    .radius(corner)
                    // The third floating surface, the same lift: `CARD_SHADOW`
                    // again, over the deepest scrim. A sheet that slides up
                    // from the bottom (its route transition) and casts nothing
                    // would read as pasted rather than lifted. On the wrapper,
                    // not the clipped body, for the reason above.
                    .shadow(theme::CARD_SHADOW),
            )
            .child(Clip::rounded(corner).child(body));

        // Pinned to the bottom edge at a fixed fraction of the height. `Align`
        // with a height factor is vieww's spelling of "as tall as this much of
        // the parent, at the bottom". The `SizedBox` bounds the sheet to the
        // fraction; the shadow is allowed to escape it over the scrim, which
        // is the point — it is what separates the sheet's edge from the deep
        // black behind it.
        Align::new(Alignment::BOTTOM_CENTER)
            .child(
                SizedBox::from_size(Size::new(
                    crate::SURFACE.width,
                    crate::SURFACE.height * SHEET_FRACTION,
                ))
                .child(sheet),
            )
            .into()
    }
}

impl CompareSheet {
    /// The two photographs, the divider, and the finger that moves it.
    fn stage(&self, theme_data: &ThemeData) -> WidgetNode {
        let corner = theme_data.metrics.corner * 1.5;
        let before = self.before.clone();
        let after = self.after.clone();
        let divider = self.divider.clamp(0.0, 1.0);
        let on_divider = Rc::clone(&self.on_divider);
        let title = self.photo.title;
        let label_style = theme_data.text.label;

        let factor = self.photo.factor;
        let stage = LayoutBuilder::new(move |constraints: Constraints| {
            // `max_width` can be infinite if this ever ends up somewhere
            // unbounded. Falling back to the surface width keeps the clip
            // arithmetic finite instead of producing a NaN path.
            let width = if constraints.has_bounded_width() {
                constraints.max_width
            } else {
                crate::SURFACE.width
            };
            let height = if constraints.has_bounded_height() {
                constraints.max_height
            } else {
                crate::SURFACE.height * 0.5
            };
            let split = (width * divider).clamp(0.0, width);

            let mut layers = Stack::new().alignment(Alignment::CENTER);

            // ── before: the whole stage, underneath ──────────────────────────
            layers = match &before {
                Some(pixels) => layers.push(
                    Positioned::fill().child(
                        Image::new(pixels.clone())
                            .fit(BoxFit::Cover)
                            .label(format!("{title}, before")),
                    ),
                ),
                None => layers.push(Positioned::fill().child(Skeleton::new().corner(corner))),
            };

            // ── after: same size, same position, clipped to the left ─────────
            if let Some(pixels) = &after {
                layers = layers.push(
                    Positioned::fill().child(
                        Clip::path(Path::rect(Rect::new(0.0, 0.0, split, height))).child(
                            Image::new(pixels.clone())
                                .fit(BoxFit::Cover)
                                .label(format!("{title}, upscaled")),
                        ),
                    ),
                );
            }

            // ── the two chips ────────────────────────────────────────────────
            layers = layers.push(
                Positioned::new()
                    .left(8.0)
                    .top(8.0)
                    .child(after_label(label_style, factor)),
            );
            layers = layers.push(
                Positioned::new()
                    .right(8.0)
                    .top(8.0)
                    .child(stage_label("BEFORE", label_style)),
            );

            // ── the divider line ─────────────────────────────────────────────
            layers = layers.push(
                Positioned::new()
                    .left(split - 1.0)
                    .top(0.0)
                    .bottom(0.0)
                    .width(2.0)
                    .child(ColoredBox::new(theme::DIVIDER)),
            );

            // ── the handle ───────────────────────────────────────────────────
            layers = layers.push(
                Positioned::new()
                    .left(split - HANDLE / 2.0)
                    .top(height / 2.0 - HANDLE / 2.0)
                    .width(HANDLE)
                    .height(HANDLE)
                    .child(handle()),
            );

            // ── the finger ───────────────────────────────────────────────────
            // One detector over the whole stage rather than one on the handle:
            // a 44pt circle is a small target on a phone, and dragging anywhere
            // on the picture is what people try first. `local` is the position
            // within this detector, which is the stage, so the division is a
            // fraction of the stage.
            let set = Rc::clone(&on_divider);
            let set_move = Rc::clone(&on_divider);
            GestureDetector::new()
                .drag_axis(vieww_foundation::Axis::Horizontal)
                .on_tap(move |tap| set(fraction(tap.local.dx, width)))
                .on_drag_update(move |drag| set_move(fraction(drag.local.dx, width)))
                .child(layers)
                .into()
        });

        // The keyboard and a screen reader reach the divider too (A11Y-02):
        // it is a slider in all but appearance — role, value, arrows, Home
        // and End, Page Up and Page Down — the CompareStage contract in
        // DESIGN_SPEC §3.
        let on_key = Rc::clone(&self.on_divider);
        let keyed = KeyListener::new(move |e| match divider_key(divider, e) {
            Some(next) => {
                on_key(next);
                true
            }
            None => false,
        })
        .focus_ring(Some(theme_data.colors.focus_ring()))
        .child(stage);
        let slider = Semantics::new()
            .role(SemanticRole::Slider)
            .label("Before and after divider")
            .value(format!("{}% upscaled", (divider * 100.0).round() as i32))
            .child(keyed);

        Clip::rounded(corner)
            .child(
                Container::new()
                    .color(Color::BLACK)
                    .radius(corner)
                    .child(slider),
            )
            .into()
    }
}

/// How far an arrow moves the divider, and a Page key.
const ARROW_STEP: f32 = 0.05;
const PAGE_STEP: f32 = 0.25;

/// The divider after `event`, or `None` for a key the divider does not use
/// (Tab included, so focus still moves on). The ARIA slider keys.
pub fn divider_key(divider: f32, event: &vieww_foundation::KeyEvent) -> Option<f32> {
    use vieww_foundation::{LogicalKey, NamedKey};
    if !event.is_down() {
        return None;
    }
    let next = match event.key {
        LogicalKey::Named(NamedKey::ArrowRight | NamedKey::ArrowUp) => divider + ARROW_STEP,
        LogicalKey::Named(NamedKey::ArrowLeft | NamedKey::ArrowDown) => divider - ARROW_STEP,
        LogicalKey::Named(NamedKey::PageUp) => divider + PAGE_STEP,
        LogicalKey::Named(NamedKey::PageDown) => divider - PAGE_STEP,
        LogicalKey::Named(NamedKey::Home) => 0.0,
        LogicalKey::Named(NamedKey::End) => 1.0,
        _ => return None,
    };
    Some(next.clamp(0.0, 1.0))
}

widget_node_from!(CompareSheet);

/// Convert a local x to a 0..=1 fraction, guarding the degenerate width.
fn fraction(dx: f32, width: f32) -> f32 {
    if width <= 0.0 {
        0.5
    } else {
        (dx / width).clamp(0.0, 1.0)
    }
}

fn grabber(theme_data: &ThemeData) -> WidgetNode {
    Align::new(Alignment::CENTER)
        .child(
            Container::new()
                .decoration(
                    BoxDecoration::new()
                        .color(theme_data.colors.outline)
                        .stadium(),
                )
                .size(40.0, 5.0),
        )
        .into()
}

fn header(theme_data: &ThemeData, photo: &'static Photo, on_close: &Rc<dyn Fn()>) -> WidgetNode {
    let on_close = Rc::clone(on_close);
    Flex::row()
        .cross_axis_alignment(CrossAxisAlignment::Center)
        .children(children![
            Flexible::expanded(1).child(
                Flex::column()
                    .cross_axis_alignment(CrossAxisAlignment::Start)
                    .spacing(2.0)
                    .children(children![
                        Text::new(photo.title)
                            .style(theme_data.text.title)
                            .color(theme_data.colors.on_surface)
                            .bold(),
                        Text::new(format!("{}x detail · Lanczos + unsharp", photo.factor))
                            .style(theme_data.text.label)
                            .color(theme_data.colors.on_surface_variant)
                            .size(12.0),
                    ])
            ),
            Button::new("Done")
                .style(ButtonStyle::Text)
                .on_pressed(move || on_close()),
        ])
        .into()
}

fn footer(theme_data: &ThemeData, on_save: &Rc<dyn Fn()>, on_close: &Rc<dyn Fn()>) -> WidgetNode {
    let on_save = Rc::clone(on_save);
    let on_close = Rc::clone(on_close);
    Flex::row()
        .spacing(theme_data.metrics.gap)
        .children(children![
            Flexible::expanded(2).child(
                Button::new("Save to Photos")
                    .style(ButtonStyle::Filled)
                    .on_pressed(move || on_save())
            ),
            Flexible::expanded(1).child(
                Button::new("Close")
                    .style(ButtonStyle::Text)
                    .on_pressed(move || on_close())
            ),
        ])
        .into()
}

/// A "BEFORE" / "AFTER" chip on the photograph.
fn stage_label(text: &str, style: TextStyle) -> WidgetNode {
    Container::new()
        .decoration(BoxDecoration::new().color(theme::PHOTO_PLATE).stadium())
        .padding(EdgeInsets::symmetric(10.0, 4.0))
        .child(
            Text::new(text.to_string())
                .style(style)
                .color(theme::ON_PHOTO)
                .size(11.0)
                .bold(),
        )
        .into()
}

/// The AFTER chip: the primary's own colour on the plate, so the side the
/// app made is the side that visibly belongs to it. A horizontal ramp of the
/// primary rather than a flat fill — flat over a photograph reads as a
/// sticker, a ramp reads as light.
fn after_label(style: TextStyle, factor: u32) -> WidgetNode {
    Container::new()
        .decoration(
            BoxDecoration::new()
                .gradient(
                    Gradient::horizontal().with_stops(&[
                        (0.0, Color::rgba(10, 132, 255, 210)),
                        (1.0, Color::rgba(10, 132, 255, 240)),
                    ]),
                )
                .stadium(),
        )
        .padding(EdgeInsets::symmetric(10.0, 4.0))
        .child(
            Text::new(format!("AFTER · {factor}x"))
                .style(style)
                .color(theme::ON_PHOTO)
                .size(11.0)
                .bold(),
        )
        .into()
}

/// The round grip on the divider.
fn handle() -> WidgetNode {
    Container::new()
        .decoration(
            BoxDecoration::new()
                .color(theme::ON_PHOTO)
                .stadium()
                .shadow(vieww_foundation::Shadow::new(
                    Color::rgba(0, 0, 0, 102),
                    Offset::new(0.0, 2.0),
                    8.0,
                )),
        )
        .alignment(Alignment::CENTER)
        .child(
            Icon::new(icons::compare())
                .size(20.0)
                .color(Color::rgb(27, 27, 31)),
        )
        .into()
}

// `Widget` requires `Debug`, and these structs hold `Rc<dyn Fn>` callbacks,
// which are not. Hand-written rather than derived, and each prints the fields
// that identify *which* instance this is — a tree dump saying `PhotoTile` a
// dozen times is no use, one saying `PhotoTile { id: "a4", upscaled: true }`
// is.
impl std::fmt::Debug for CompareSheet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompareSheet")
            .field("photo", &self.photo.id)
            .field("divider", &self.divider)
            .field("has_after", &self.after.is_some())
            .field("has_baseline", &self.baseline.is_some())
            .finish()
    }
}
