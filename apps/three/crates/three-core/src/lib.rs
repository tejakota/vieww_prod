//! `three-core` — the shared vocabulary of the `3` app.
//!
//! `3` is a social app whose posts are **real 3D models of people and
//! things**, captured with the app's guided capture and reconstructed on the
//! phone: a viewer can orbit all the way round, zoom and pan, like a model
//! in Blender. This crate holds the types every other crate speaks: math and
//! poses ([`math`]), camera intrinsics ([`camera`]), images ([`image`]), the
//! per-frame device sample ([`frame`]) and the reconstructed model with its
//! provenance ([`model`]). It depends on nothing but `std`.

pub mod camera;
pub mod frame;
pub mod image;
pub mod math;
pub mod model;

pub use camera::Intrinsics;
pub use frame::{DepthSource, RgbdFrame, Tracking};
pub use image::{DepthMap, RgbImage};
pub use math::{Mat3, Pose, Rng, Vec3};
pub use model::{CaptureMode, FrontLoop, HomeView, Moment, Provenance, TexturedMesh};
