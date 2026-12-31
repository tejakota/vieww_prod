//! The stage: one design width, on any screen.
//!
//! Every screen is laid out on a canvas **420 points wide**, and the stage
//! scales that canvas until its width is the window's. The height is whatever
//! the window has left: a tall phone gets a tall canvas, a short one a short
//! canvas, and the screens place themselves in it — home by anchoring its
//! greeting to the top, its strip to the bottom and its companion between
//! them; the scrolling screens by simply scrolling.
//!
//! # Why the width, and not the whole picture
//!
//! The canvas used to be a fixed 420 × 920 picture shrunk until *all of it*
//! fitted. A phone is narrower than that picture and, once its status bar and
//! navigation bar are taken out, much squatter — so the picture was shrunk by
//! its height, to about four fifths, and every word in the app with it: a
//! nine-point label reached the glass at seven. Text that small is not a
//! style, it is a fault. Fitting the width alone keeps a point close to a
//! point on every phone (0.86 on a 360-wide screen, 0.98 on a 411-wide one),
//! and the screens are written at sizes that read at that scale.
//!
//! The scale stays uniform — a circle scaled unevenly is an ellipse and the
//! companion's eye is a circle — and hit testing follows the drawing through
//! it, so taps land where the eye appears.
//!
//! # The safe area
//!
//! The stage is inset by the platform's safe area on the **vertical** edges
//! only, so the design's own top margin sits below the status bar and the
//! home indicator gets the same respect at the bottom. The background wash
//! runs full-bleed behind both. The horizontal edges are not inset: the app
//! is portrait-locked, every notch lives inside the status-bar band, and a
//! side inset could only push the centred design sideways.
//!
//! The keyboard is not part of this: it is the window's to answer (it lifts
//! the focused field), and a canvas that shrank whenever it opened would
//! shrink the words being typed.

use vieww::prelude::*;
use vieww_foundation::{Size, ViewMetrics};

use crate::palette;

/// The canvas's width: the coordinate every screen is laid out against.
pub const WIDTH: f32 = 420.0;

/// The shortest canvas a screen is asked to fit: home's content at its most
/// compact. A window squatter than this — a desktop harness, a split screen —
/// gets the whole canvas scaled down instead of a crop of it.
pub const SHORTEST: f32 = 800.0;

/// The canvas a window with no platform under it is given — a test, a
/// headless render.
pub const DESIGN: Size = Size::new(WIDTH, 920.0);

/// The canvas for the window this build is in: [`WIDTH`] across, and as tall
/// as the window's safe height is at that width — never shorter than
/// [`SHORTEST`].
#[must_use]
pub fn canvas(ctx: &BuildContext) -> Size {
    canvas_of(&ctx.inherit_or(ViewMetrics::default()))
}

/// [`canvas`], from the metrics themselves.
#[must_use]
pub fn canvas_of(metrics: &ViewMetrics) -> Size {
    let width = metrics.size.width;
    let height = metrics.size.height - metrics.safe_area.top - metrics.safe_area.bottom;
    if width <= 0.0 || height <= 0.0 {
        return DESIGN;
    }
    Size::new(WIDTH, (WIDTH * height / width).max(SHORTEST))
}

/// One device pixel, in the canvas's own units — what a painter that wants to
/// move by whole pixels moves by. Zero where the window has no size yet.
#[must_use]
pub fn pixel(ctx: &BuildContext) -> f32 {
    let metrics = ctx.inherit_or(ViewMetrics::default());
    let across = metrics.size.width * metrics.device_pixel_ratio;
    if across > 0.0 {
        WIDTH / across
    } else {
        0.0
    }
}

/// One screen: the full-bleed wash behind, the scaled canvas in front.
///
/// `design` is the screen's whole content, built for a box of
/// [`canvas`]`(ctx)` — the stage does the sizing itself, so callers only hand
/// it the tree.
#[must_use]
pub fn screen(ctx: &BuildContext, design: impl Into<WidgetNode>) -> WidgetNode {
    Stack::new()
        .fit(StackFit::Expand)
        .push(
            Positioned::fill().child(
                Container::new()
                    .gradient(palette::ground_gradient())
                    .child(SizedBox::expand()),
            ),
        )
        .push(
            Positioned::fill().child(
                SafeArea::new()
                    .horizontal(false)
                    .child(Align::new(Alignment::CENTER).child(
                        Fitted::new().child(SizedBox::from_size(canvas(ctx)).child(design)),
                    )),
            ),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use vieww_foundation::EdgeInsets;

    use super::*;

    fn phone(width: f32, height: f32, top: f32, bottom: f32) -> ViewMetrics {
        ViewMetrics {
            safe_area: EdgeInsets::only(0.0, top, 0.0, bottom),
            ..ViewMetrics::plain(Size::new(width, height))
        }
    }

    /// The fault this stage exists to end: a phone's words drawn at four
    /// fifths of their size because the whole picture had to fit its height.
    #[test]
    fn a_phone_is_fitted_by_its_width_so_a_point_stays_a_point() {
        for (w, h, top, bottom) in [
            (360.0, 780.0, 24.0, 48.0),
            (384.0, 823.0, 32.0, 20.0),
            (393.0, 851.0, 34.0, 48.0),
            (412.0, 915.0, 40.0, 24.0),
        ] {
            let canvas = canvas_of(&phone(w, h, top, bottom));
            let safe = h - top - bottom;
            let scale = (w / canvas.width).min(safe / canvas.height);
            assert!(
                (scale - w / WIDTH).abs() < 1e-4,
                "{w}x{h}: the canvas is fitted by its height ({scale})"
            );
            assert!(scale >= 0.85, "{w}x{h}: text is drawn at {scale}");
        }
    }

    #[test]
    fn a_window_with_no_platform_is_the_design() {
        assert_eq!(canvas_of(&ViewMetrics::default()), DESIGN);
    }

    #[test]
    fn a_squat_window_shows_the_whole_canvas_smaller() {
        let canvas = canvas_of(&phone(800.0, 600.0, 0.0, 0.0));
        assert_eq!(canvas, Size::new(WIDTH, SHORTEST));
    }
}
