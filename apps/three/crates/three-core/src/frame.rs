//! What a phone hands the capture engine, one frame at a time.

use crate::camera::Intrinsics;
use crate::image::{DepthMap, RgbImage};
use crate::math::Pose;

/// Where a frame's depth came from. Carried into every published model so
/// a viewer can always tell measured geometry from test data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DepthSource {
    /// iPhone / iPad LiDAR (ARKit `sceneDepth`).
    Lidar,
    /// ARCore Depth API (depth-from-motion, or a ToF sensor where present).
    ArcoreDepth,
    /// The workspace's synthetic test subject. Never a real person.
    Synthetic,
}

impl DepthSource {
    pub fn tag(self) -> &'static str {
        match self {
            DepthSource::Lidar => "lidar",
            DepthSource::ArcoreDepth => "arcore-depth",
            DepthSource::Synthetic => "synthetic-test",
        }
    }
    pub fn from_tag(s: &str) -> Option<DepthSource> {
        match s {
            "lidar" => Some(DepthSource::Lidar),
            "arcore-depth" => Some(DepthSource::ArcoreDepth),
            "synthetic-test" => Some(DepthSource::Synthetic),
            _ => None,
        }
    }
}

/// The device's own opinion of its motion tracking for this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracking {
    Normal,
    /// Tracking works but is degraded (too fast, too dark, too few features).
    Limited,
    NotAvailable,
}

/// One synchronised colour + depth + pose sample from the device.
#[derive(Debug, Clone)]
pub struct RgbdFrame {
    /// Seconds since the capture session started.
    pub t: f64,
    pub color: RgbImage,
    pub color_k: Intrinsics,
    pub depth: DepthMap,
    pub depth_k: Intrinsics,
    /// Camera-to-world, from the device's motion tracking (ARKit / ARCore
    /// world tracking). Reconstruction refines it; it never trusts it blindly.
    pub pose: Pose,
    pub tracking: Tracking,
    pub source: DepthSource,
}
