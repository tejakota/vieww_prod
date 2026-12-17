//! `three-recon` — turning a guided capture into a real 3D model, on the
//! phone.
//!
//! The pipeline ([`pipeline::Reconstructor`]):
//!
//! 1. **Track** every frame against the model so far with point-to-plane
//!    ICP ([`icp`]) — correcting the device's drift in a walk-around, and
//!    recovering how far the person turned in a turn-in-place capture.
//! 2. **Fuse** depth into a truncated signed-distance volume ([`volume`]),
//!    carving free space so the shape closes all the way round.
//! 3. **Mesh** it closed, keep the subject, smooth, simplify ([`mesh`]).
//! 4. **Texture** it from the sharpest photo of every direction
//!    ([`texture`]), with visibility from a software z-buffer ([`raster`]).
//! 5. **Place the front loop** — the short clip that brings the face to
//!    life when seen from the front.
//!
//! Depends on `three-core` and `vieww-mesh` (decimation, UV unwrapping).

pub mod icp;
pub mod mesh;
pub mod pipeline;
pub mod raster;
pub mod texture;
pub mod volume;

pub use pipeline::{
    home_pose, orbit_pose, FrameReport, ReconError, ReconOptions, Reconstruction, Reconstructor,
    Role, Stage,
};
