//! The built-in recognisers.
//!
//! Each owns one gesture and knows nothing about the others — disambiguation is
//! the [arena](crate::arena)'s job, not theirs. That separation is what lets a
//! new recogniser be added without revisiting the existing ones.

mod drag;
mod hold_drag;
mod long_press;
mod scale;
mod tap;

pub use drag::DragRecognizer;
// HOLD_DRAG_TIMEOUT lives in vieww-foundation; recognizers import it
// where they need it (long_press does the same with LONG_PRESS_TIMEOUT)
// and the crate does not re-export it.
pub use hold_drag::HoldDragRecognizer;
pub use long_press::LongPressRecognizer;
pub use scale::ScaleRecognizer;
pub use tap::TapRecognizer;
