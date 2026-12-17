//! `three-sim` — a phone and a person, simulated, so `3` can be built and
//! measured without a device.
//!
//! * [`subject`] — a seated person as a signed-distance field: face, curly
//!   hair, red plaid shirt, a stone bench. Its exact shape is the ground
//!   truth reconstruction is scored against.
//! * [`render`] — sphere-traced colour and depth of the subject in a room.
//! * [`phone`] — a LiDAR-phone-like frame stream (noisy 256×192 depth,
//!   drifting world tracking) for both capture modes.
//!
//! Everything it makes is labeled `synthetic-test`; nothing here is ever
//! presented as a capture of a real person.

pub mod phone;
pub mod render;
pub mod subject;

pub use phone::{SimOptions, SimPhone, Truth, LOOK_AT};
pub use render::Scene;
pub use subject::{Expression, Look, Subject};
