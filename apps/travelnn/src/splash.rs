//! The launch splash: the app's compass ([`Icon::Compass`](crate::icons)),
//! its ring drawing round and its needle swinging to north.

use vieww::foundation::{Offset, Path, StrokeStyle};
use vieww_ui_kit::splash::{arrive, faded, Splash};

use crate::{CORAL, INK, PAPER};

#[must_use]
pub fn splash() -> Splash {
    Splash::new("travelnn", PAPER, INK, |book, side, t| {
        let k = side / 24.0;
        let (middle, width) = (12.0 * k, 1.9 * k);
        let round = arrive(t, 0.0, 0.7);
        if round > 0.0 {
            let north = -std::f32::consts::FRAC_PI_2;
            let center = Offset::new(middle, middle);
            book.arc(center, 9.5 * k, width, north, std::f32::consts::TAU * round, CORAL);
        }
        let settled = arrive(t, 0.15, 1.0);
        if settled <= 0.0 {
            return;
        }
        let (sin, cos) = (-2.4 * (1.0 - settled)).sin_cos();
        // A corner of the needle, from the compass's middle, turned.
        let p = |x: f32, y: f32| Offset::new(middle + (x * cos - y * sin) * k, middle + (x * sin + y * cos) * k);
        let color = faded(CORAL, settled);
        let mut north = Path::new();
        north.move_to(p(0.0, -6.5)).line_to(p(2.6, 0.0)).line_to(p(-2.6, 0.0)).close();
        book.fill(north, color);
        let mut south = Path::new();
        south.move_to(p(-2.6, 0.0)).line_to(p(0.0, 6.5)).line_to(p(2.6, 0.0));
        book.stroke_styled(south, color, width, StrokeStyle::rounded());
    })
}
