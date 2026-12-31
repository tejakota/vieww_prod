//! The launch splash, and the icon made from it: the hand, opening.

use std::cell::RefCell;

use vieww::foundation::{Image, Rect};
use vieww_ui_kit::splash::Splash;

use crate::flesh::{self, Skin};
use crate::hand::{self, Gesture, Pose};
use crate::{GROUND, INK};

/// The person's own hand, counting itself open.
#[must_use]
pub fn splash(skin: Skin, mirror: bool) -> Splash {
    let had: RefCell<Option<(usize, Image)>> = RefCell::new(None);
    Splash::new("cheyi", GROUND, INK, move |book, side, t| {
        if !flesh::is_ready(skin.build) {
            return;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let up = (t * 5.0).round() as usize;
        let mut had = had.borrow_mut();
        if had.as_ref().is_none_or(|(n, _)| *n != up) {
            *had = Some((up, hand::picture(Pose::of(Gesture::Count(up)), 280, mirror, &skin)));
        }
        if let Some((_, image)) = &*had {
            book.image(Rect::new(0.0, 0.0, side, side), image.clone());
        }
    })
}
