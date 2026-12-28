//! The launch splash every app shares: its own mark drawing itself, its name,
//! and a fade that uncovers the home screen already mounted underneath.
//!
//! An app says what its [`Splash`] looks like and its *entry point* puts it
//! around the root:
//!
//! ```ignore
//! let splash = splash().around(driver.elements().runtime());
//! driver.set_around(Some(splash));
//! mount(driver);
//! ```
//!
//! The entry point, and not the app's `mount`: an app opened inside a bundle,
//! in a test or for a screenshot shares `mount` and wants no splash.
//!
//! It follows the rules vavlt's set (VA-01): 600 ms at most, a tap or any key
//! ends it, and it is never shown under reduced motion. Where the system has
//! a launch screen of its own it plays once that has cleared ([`Splash::after`]). It takes itself off
//! the screen, and asks for no frames once it has.

use std::any::Any;
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use vieww_animation::Curve;
use vieww_element::{Runtime, Signal};
use vieww_foundation::{Alignment, Color, FontWeight, Offset, Rect, Size, TextStyle};
use vieww_widget::prelude::*;
use vieww_widget::{
    widget_node_from, AccessibilityOf, Animated, GestureDetector, KeyListener, LayoutBuilder,
    Opacity, Painter, Painting, Positioned, Stack, StackFit, Transformed,
};

/// How long a splash plays, the fade included.
pub const DURATION: Duration = Duration::from_millis(600);

/// The furthest one frame may move a splash on. An app's first frames are its
/// slowest, and at their own pace they would play it before it was seen.
pub const LONGEST_STEP: Duration = Duration::from_millis(100);

/// Shares of [`DURATION`]: the mark arrives, then the name, then both go.
const MARK: (f32, f32) = (0.0, 0.50);
const NAME: (f32, f32) = (0.18, 0.55);
const EXIT: (f32, f32) = (0.78, 1.0);

/// Draws a mark in a square of `side`, `t` (`0..=1`) of the way to complete.
type Draw = Rc<dyn Fn(&mut Sketchbook, f32, f32)>;

/// Where `t` is between `from` and `to`, decelerating; clamped outside.
///
/// What a mark staggers its pieces with.
#[must_use]
pub fn arrive(t: f32, from: f32, to: f32) -> f32 {
    let u = ((t - from) / (to - from)).clamp(0.0, 1.0);
    1.0 - (1.0 - u).powi(3)
}

/// A rounded tile that grows from its centre and fades in with `p`.
pub fn tile(book: &mut Sketchbook, rect: Rect, radius: f32, color: Color, p: f32) {
    if p <= 0.0 {
        return;
    }
    let scale = 0.5 + 0.5 * p;
    let (cx, cy) = (
        (rect.left + rect.right) / 2.0,
        (rect.top + rect.bottom) / 2.0,
    );
    let (w, h) = (
        (rect.right - rect.left) * scale / 2.0,
        (rect.bottom - rect.top) * scale / 2.0,
    );
    book.rrect(
        Rect::new(cx - w, cy - h, cx + w, cy + h),
        radius * scale,
        faded(color, p),
    );
}

/// `color` at `p` of its own opacity.
#[must_use]
pub fn faded(color: Color, p: f32) -> Color {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let a = (f32::from(color.a) * p.clamp(0.0, 1.0)).round() as u8;
    color.with_alpha(a)
}

/// What an app's splash looks like.
#[derive(Clone)]
pub struct Splash {
    name: &'static str,
    ground: Color,
    ink: Color,
    mark: Draw,
    cover: Duration,
}

impl fmt::Debug for Splash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Splash")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl Splash {
    /// `name` in `ink` under `mark`, on `ground`: the app's own window
    /// colour, so nothing changes shade between the empty window and this.
    #[must_use]
    pub fn new(
        name: &'static str,
        ground: Color,
        ink: Color,
        mark: impl Fn(&mut Sketchbook, f32, f32) + 'static,
    ) -> Self {
        Self {
            name,
            ground,
            ink,
            mark: Rc::new(mark),
            cover: Duration::ZERO,
        }
    }

    /// Hold on the bare ground for `cover` before playing: the time the
    /// system's own launch screen still hides the app once it is drawing.
    /// An app passes `vieww_platform_winit::launch_screen_cover()`.
    #[must_use]
    pub fn after(mut self, cover: Duration) -> Self {
        self.cover = cover;
        self
    }

    /// The colour behind the mark: the app icon's ground too.
    #[must_use]
    pub fn ground(&self) -> Color {
        self.ground
    }

    /// The finished mark alone, `side` square: what the app icon is made of.
    #[must_use]
    pub fn mark(&self, side: f32) -> WidgetNode {
        Painting::sized(
            Size::new(side, side),
            Mark {
                draw: Rc::clone(&self.mark),
                t: 1.0,
            },
        )
        .into()
    }

    /// For `FrameDriver::set_around`: the splash over whatever root is set.
    #[must_use]
    pub fn around(self, runtime: &Runtime) -> Rc<dyn Fn(WidgetNode) -> WidgetNode> {
        let up = runtime.signal(true);
        Rc::new(move |app| {
            Stack::new()
                .fit(StackFit::Expand)
                .children(vec![
                    app,
                    Positioned::fill()
                        .child(Overlay {
                            splash: self.clone(),
                            up: up.clone(),
                        })
                        .into(),
                ])
                .into()
        })
    }

    /// One frame, at `t` (`0..=1`) through [`DURATION`].
    fn frame(&self, t: f32, size: Size) -> WidgetNode {
        let exit = arrive(t, EXIT.0, EXIT.1);
        let side = (size.width.min(size.height) * 0.28).clamp(64.0, 200.0);
        let named = arrive(t, NAME.0, NAME.1);
        let mark = Painting::sized(
            Size::new(side, side),
            Mark {
                draw: Rc::clone(&self.mark),
                t: ((t - MARK.0) / (MARK.1 - MARK.0)).clamp(0.0, 1.0),
            },
        );
        let name = Text::new(self.name).style(
            TextStyle::new((side * 0.24).clamp(20.0, 40.0))
                .weight(FontWeight::Bold)
                .color(self.ink),
        );
        let column = Flex::column()
            .main_axis_size(MainAxisSize::Min)
            .cross_axis_alignment(CrossAxisAlignment::Center)
            .spacing(side * 0.2)
            .children(vec![
                mark.into(),
                Transformed::translate(Offset::new(0.0, (1.0 - named) * 8.0))
                    .child(Opacity::new(named).child(name))
                    .into(),
            ]);
        Opacity::new(1.0 - exit)
            .child(
                Container::new()
                    .color(self.ground)
                    .alignment(Alignment::CENTER)
                    .child(column),
            )
            .into()
    }
}

/// The splash while it plays, and nothing at all afterwards.
#[derive(Debug)]
struct Overlay {
    splash: Splash,
    up: Signal<bool>,
}

impl Widget for Overlay {
    fn debug_name(&self) -> &'static str {
        "splash"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        if !self.up.get() || AccessibilityOf::of(ctx).reduce_motion {
            return SizedBox::shrink().into();
        }
        let (splash, up) = (self.splash.clone(), self.up.clone());
        let cover = splash.cover.as_secs_f32() / DURATION.as_secs_f32();
        Animated::new(1.0)
            .from(-cover)
            .duration(splash.cover + DURATION)
            .forgive_stalls(LONGEST_STEP)
            // The easing is each piece's own (`arrive`).
            .curve(Curve::Linear)
            .build(move |t| {
                if t >= 1.0 {
                    return SizedBox::shrink().into();
                }
                let t = t.max(0.0);
                let (tapped, typed, splash) = (up.clone(), up.clone(), splash.clone());
                // It takes the press or key that ends it: one that leaked
                // through would open whatever is underneath, unseen.
                KeyListener::new(move |e| {
                    if e.is_down() {
                        typed.set(false);
                    }
                    e.is_down()
                })
                .autofocus(true)
                .focus_ring(None)
                .child(
                    GestureDetector::new()
                        .on_tap_down(move |_| tapped.set(false))
                        .child(LayoutBuilder::new(move |c| {
                            splash.frame(t, Size::new(c.max_width, c.max_height))
                        })),
                )
                .into()
            })
            .into()
    }
}

widget_node_from!(Overlay);

struct Mark {
    draw: Draw,
    t: f32,
}

impl fmt::Debug for Mark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Mark")
            .field("t", &self.t)
            .finish_non_exhaustive()
    }
}

impl Painter for Mark {
    fn paint(&self, book: &mut Sketchbook, size: Size) {
        (self.draw)(book, size.width.min(size.height), self.t);
    }

    fn should_repaint(&self, previous: &dyn Painter) -> bool {
        previous
            .as_any()
            .downcast_ref::<Self>()
            .is_none_or(|p| (p.t - self.t).abs() > f32::EPSILON)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
