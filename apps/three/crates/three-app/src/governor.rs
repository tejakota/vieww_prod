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

/// What one 3D frame may take: half of a 60 Hz frame, the rest being the
/// screen around it, the composite and the present.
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
}

impl Default for Governor {
    fn default() -> Self {
        Governor { factor: 1.0 }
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

    /// A frame drawn at [`Self::factor`] took `ms`.
    pub fn note(&mut self, ms: f32) {
        if !ms.is_finite() || ms <= 0.0 {
            return;
        }
        if ms > BUDGET_MS * 1.15 {
            // Cost goes with the pixels, the pixels with the square of the side.
            self.factor = (self.factor() * (BUDGET_MS / ms).sqrt()).max(FLOOR);
        } else if ms < BUDGET_MS * 0.6 {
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
