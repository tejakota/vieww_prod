//! The reconstructed 3D model and everything a post carries with it.

use crate::camera::Intrinsics;
use crate::frame::DepthSource;
use crate::image::{DepthMap, RgbImage};
use crate::math::{Pose, Vec3};

/// A triangle mesh with one texture atlas: what reconstruction produces and
/// what the viewer draws. World units are metres, +y up, the subject near
/// the origin facing +z (towards where the capture started).
#[derive(Debug, Clone, PartialEq)]
pub struct TexturedMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Atlas coordinates, 0..1, v down (row 0 of the atlas is v = 0).
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub atlas: RgbImage,
}

impl TexturedMesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for p in &self.positions {
            let v = Vec3::from_array(*p);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        (lo, hi)
    }

    /// Structural invariants every consumer may rely on.
    pub fn validate(&self) -> Result<(), String> {
        let n = self.positions.len();
        if self.normals.len() != n || self.uvs.len() != n {
            return Err(format!(
                "attribute lengths differ: {} positions, {} normals, {} uvs",
                n,
                self.normals.len(),
                self.uvs.len()
            ));
        }
        if !self.indices.len().is_multiple_of(3) {
            return Err("index count is not a multiple of 3".into());
        }
        if let Some(i) = self.indices.iter().find(|i| **i as usize >= n) {
            return Err(format!("index {i} out of range ({n} vertices)"));
        }
        if self
            .positions
            .iter()
            .any(|p| !p.iter().all(|c| c.is_finite()))
        {
            return Err("non-finite position".into());
        }
        if self
            .uvs
            .iter()
            .any(|uv| !(0.0..=1.0).contains(&uv[0]) || !(0.0..=1.0).contains(&uv[1]))
        {
            return Err("uv outside 0..1".into());
        }
        if self.atlas.width == 0 || self.atlas.height == 0 {
            return Err("empty atlas".into());
        }
        Ok(())
    }
}

/// The short front-view motion clip that plays on the model when it is seen
/// from (near) where it was filmed: a smile, a blink, hair in the wind.
#[derive(Debug, Clone, PartialEq)]
pub struct FrontLoop {
    /// Where the clip was filmed from, in model space (camera-to-model).
    pub pose: Pose,
    pub k: Intrinsics,
    pub fps: f32,
    pub frames: Vec<RgbImage>,
    /// Depth of the first frame in the clip's camera — the viewer uses it
    /// to know which surfaces the clip actually saw (no projecting the face
    /// onto the back of the head).
    pub depth: DepthMap,
}

/// How the subject was captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptureMode {
    /// The phone walks a ring around a still subject.
    WalkAround,
    /// The phone stays put; the subject turns in place.
    TurnInPlace,
}

impl CaptureMode {
    pub fn tag(self) -> &'static str {
        match self {
            CaptureMode::WalkAround => "walk-around",
            CaptureMode::TurnInPlace => "turn-in-place",
        }
    }
    pub fn from_tag(s: &str) -> Option<CaptureMode> {
        match s {
            "walk-around" => Some(CaptureMode::WalkAround),
            "turn-in-place" => Some(CaptureMode::TurnInPlace),
            _ => None,
        }
    }
}

/// What a viewer can trust about a model, in plain facts.
#[derive(Debug, Clone, PartialEq)]
pub struct Provenance {
    pub mode: CaptureMode,
    pub depth_source: DepthSource,
    /// Frames fused into the shape.
    pub frames_fused: u32,
    /// Fraction (0..1) of the capture plan's angles that were covered.
    pub coverage: f32,
    /// The voxel size the shape was fused at, metres.
    pub voxel_size: f32,
}

/// The camera a viewer opens on: orbiting `target` at `distance`, at
/// `yaw`/`pitch` radians (yaw 0 = looking from +z, the capture's start).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HomeView {
    pub target: Vec3,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
}

/// A post's media: the model, the optional front loop, and the facts.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    pub mesh: TexturedMesh,
    pub front_loop: Option<FrontLoop>,
    pub provenance: Provenance,
    pub home: HomeView,
    /// A small still for grids and notifications (rendered from `home`).
    pub poster: RgbImage,
    /// The real place around the subject — floor, walls, plants — as far as
    /// the capture saw it, in the same model space. Open where nothing was
    /// seen (the sky, the far side of a wall). `None` for a subject-only
    /// post.
    pub surroundings: Option<TexturedMesh>,
}
