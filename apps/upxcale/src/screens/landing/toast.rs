//! The line at the bottom of the screen that says what a background save is
//! doing, and how it ended.

use vieww::prelude::*;

use crate::state::AppState;
use crate::theme;

/// The toast layer: nothing when there is no message, otherwise a pill above
/// the bottom edge. Reading `toast` here subscribes this subtree to it.
#[must_use]
pub fn layer(state: &AppState) -> WidgetNode {
    let Some(message) = state.toast.get() else {
        return SizedBox::shrink().into();
    };
    Positioned::new()
        .left(16.0)
        .right(16.0)
        .bottom(96.0)
        .child(
            // Never wider than the phone: the skin's width is a ceiling for
            // large screens, and a saved file's path is longer than any
            // small one. Past the width on offer the text wraps.
            LayoutBuilder::new(move |c| {
                let mut skin = theme::skin();
                let room = c.max_width - skin.toast_pad.0 * 2.0 - 40.0;
                skin.toast_max_width = skin.toast_max_width.min(room.max(80.0));
                Flex::row()
                    .main_axis_alignment(MainAxisAlignment::Center)
                    .children(children![vieww_ui_kit::toast(&skin, &message)])
                    .into()
            }),
        )
        .into()
}
