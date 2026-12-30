//! How many pixels a 3D frame is drawn at while it is moving.
//!
//! The renderer is on the CPU and its cost is its pixels. The device tier
//! sets the size a *resting* picture is drawn at ([`Surface::render_size`]);
//! that is a guess made before anything has been drawn, and on a Galaxy A06
//! it was wrong by a factor of four: 35 to 40 ms a frame against 16.7
//! (Firebase Test Lab, 2026-12-26), so a post turned at 15 to 20 frames a
//! second. This measures instead. A moving frame that took too long makes the
//! next one smaller; frames that come in well under climb back; and when the
//! motion stops the picture is drawn once more at its full size, so what a
//! person looks at is never the reduced one.
//!
//! [`Surface::render_size`]: crate::state::Surface::render_size

/// What one 3D frame may take on a 60 Hz display: half of its frame, the
/// rest being the screen around it, the composite and the present.
///
/// On a faster display it is half of *that* display's frame —
/// [`Governor::on_display`]. A fixed 8 ms was the whole of a 120 Hz frame:
/// on a Galaxy S23 Ultra the app drew its posts in 8 ms, well inside this
/// budget, missed every other frame doing it, and ran at 58 to 60 frames a
/// second on a phone that shows 120 (Firebase Test Lab, 2026-12-30).
pub const BUDGET_MS: f32 = 8.0;
/// The least a moving frame is reduced to, per side: a sixth of the pixels.
/// Below this a turning figure stops reading as the same figure.
pub const FLOOR: f32 = 0.4;
/// Sizes are taken in steps of this, so the buffers are not rebuilt for
/// every small change of mind.
const STEP: f32 = 1.0 / 16.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Governor {
    /// The fraction of the full size, per side, the next moving frame gets.
    factor: f32,
    /// What a frame may take on the display this is drawn on, in ms.
    budget: f32,
}

impl Default for Governor {
    fn default() -> Self {
        Governor {
            factor: 1.0,
            budget: BUDGET_MS,
        }
    }
}

impl Governor {
    /// The fraction of the full size, per side, in whole steps.
    pub fn factor(&self) -> f32 {
        ((self.factor / STEP).floor() * STEP).clamp(FLOOR, 1.0)
    }

    /// The size to draw a moving frame at, for a picture that is `full` at rest.
    pub fn size(&self, full: (u32, u32)) -> (u32, u32) {
        let k = self.factor();
        (((full.0 as f32 * k) as u32).max(16), ((full.1 as f32 * k) as u32).max(16))
    }

    /// What a frame may take, in milliseconds.
    pub fn budget(&self) -> f32 {
        self.budget
    }

    /// Budget for a display that shows a frame every `period_ms`: just under
    /// half of it, and never more than a 60 Hz display's share — a slower
    /// display is no reason to draw slower than this.
    ///
    /// The period is the panel's own, from the platform
    /// (`FrameDriver::display_period`), never the gap between this app's
    /// frames: an app that times itself and is late concludes the display is
    /// slow, and stays late.
    pub fn on_display(&mut self, period_ms: f32) {
        if period_ms.is_finite() && period_ms > 0.0 {
            self.budget = (period_ms * 0.48).clamp(2.5, BUDGET_MS);
        }
    }

    /// A frame drawn at [`Self::factor`] took `ms`.
    pub fn note(&mut self, ms: f32) {
        if !ms.is_finite() || ms <= 0.0 {
            return;
        }
        let budget = self.budget;
        if ms > budget * 1.15 {
            // Cost goes with the pixels, the pixels with the square of the side.
            self.factor = (self.factor() * (budget / ms).sqrt()).max(FLOOR);
        } else if ms < budget * 0.6 {
            self.factor = (self.factor * 1.04).min(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A phone on which a full frame takes `full_ms`, played for a while.
    fn settle(full_ms: f32) -> Governor {
        let mut governor = Governor::default();
        for _ in 0..240 {
            let k = governor.factor();
            governor.note(full_ms * k * k);
        }
        governor
    }

    /// The S23 Ultra's case: 8 ms a frame, on a display that shows one every
    /// 8.3. Against the old fixed budget that was "keeping up".
    #[test]
    fn a_120_hz_display_is_budgeted_as_one() {
        let mut governor = Governor::default();
        governor.on_display(1000.0 / 120.0);
        assert!((governor.budget() - 4.0).abs() < 0.01, "{}", governor.budget());
        for _ in 0..240 {
            let k = governor.factor();
            governor.note(8.0 * k * k);
        }
        let k = governor.factor();
        let cost = 8.0 * k * k;
        assert!(cost <= 4.0 * 1.15, "{cost} ms at {k}: a frame is still being missed");
        assert!(k >= 0.6, "{k}: smaller than it had to be");
        // A 60 Hz display, and a slower one, keep the budget they had.
        governor.on_display(1000.0 / 60.0);
        assert!((governor.budget() - BUDGET_MS).abs() < 0.01);
        governor.on_display(1000.0 / 30.0);
        assert_eq!(governor.budget(), BUDGET_MS);
        // Nonsense is not a display.
        governor.on_display(f32::NAN);
        governor.on_display(0.0);
        assert_eq!(governor.budget(), BUDGET_MS);
    }

    #[test]
    fn a_phone_that_keeps_up_is_left_at_full_size() {
        assert_eq!(settle(3.0).size((270, 337)), (270, 337));
        assert_eq!(settle(8.0).factor(), 1.0);
    }

    #[test]
    fn a_slow_phone_settles_where_a_frame_fits_and_stays_there() {
        // The Galaxy A06's 38 ms.
        let governor = settle(38.0);
        let k = governor.factor();
        let cost = 38.0 * k * k;
        assert!(cost <= BUDGET_MS * 1.15, "{cost} ms at {k}");
        assert!(k >= 0.4 && k < 0.6, "{k}");
        // It does not hunt: another second of frames leaves it where it is.
        let mut later = governor;
        for _ in 0..60 {
            let k = later.factor();
            later.note(38.0 * k * k);
        }
        assert_eq!(later.factor(), governor.factor());
    }

    #[test]
    fn it_never_goes_below_the_floor_and_comes_back_when_frames_are_cheap_again() {
        let mut governor = settle(400.0);
        assert_eq!(governor.factor(), FLOOR);
        for _ in 0..240 {
            governor.note(1.0);
        }
        assert_eq!(governor.factor(), 1.0);
    }
}
