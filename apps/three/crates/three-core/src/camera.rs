//! Pinhole camera intrinsics.

use crate::math::Vec3;

/// A pinhole camera's intrinsics, in pixels, for an image of
/// `width × height`. Lens distortion is assumed already removed by the
/// device SDK (ARKit and ARCore both deliver rectified intrinsics).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Intrinsics {
    pub fx: f32,
    pub fy: f32,
    pub cx: f32,
    pub cy: f32,
    pub width: u32,
    pub height: u32,
}

impl Intrinsics {
    /// A camera with the given horizontal field of view (radians), square
    /// pixels and a centred principal point.
    pub fn from_hfov(width: u32, height: u32, hfov: f32) -> Intrinsics {
        let fx = width as f32 * 0.5 / (hfov * 0.5).tan();
        Intrinsics {
            fx,
            fy: fx,
            cx: width as f32 * 0.5,
            cy: height as f32 * 0.5,
            width,
            height,
        }
    }

    /// The same camera at another resolution (the depth map of a LiDAR
    /// phone is the colour camera scaled down to 256×192).
    pub fn scaled(&self, width: u32, height: u32) -> Intrinsics {
        let sx = width as f32 / self.width as f32;
        let sy = height as f32 / self.height as f32;
        Intrinsics {
            fx: self.fx * sx,
            fy: self.fy * sy,
            cx: self.cx * sx,
            cy: self.cy * sy,
            width,
            height,
        }
    }

    /// Camera-space point → pixel (x right, y down). `None` behind the lens.
    pub fn project(&self, p: Vec3) -> Option<(f32, f32)> {
        if p.z <= 1e-6 {
            return None;
        }
        Some((self.fx * p.x / p.z + self.cx, self.fy * p.y / p.z + self.cy))
    }

    /// Pixel + depth (metres along +z) → camera-space point.
    pub fn unproject(&self, u: f32, v: f32, depth: f32) -> Vec3 {
        Vec3::new(
            (u - self.cx) / self.fx * depth,
            (v - self.cy) / self.fy * depth,
            depth,
        )
    }

    /// The camera-space ray direction (unit) through a pixel.
    pub fn ray(&self, u: f32, v: f32) -> Vec3 {
        Vec3::new((u - self.cx) / self.fx, (v - self.cy) / self.fy, 1.0).normalized()
    }

    pub fn contains(&self, u: f32, v: f32) -> bool {
        u >= 0.0 && v >= 0.0 && u < self.width as f32 && v < self.height as f32
    }

    pub fn hfov(&self) -> f32 {
        2.0 * (self.width as f32 * 0.5 / self.fx).atan()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_and_unproject_are_inverse() {
        let k = Intrinsics::from_hfov(640, 480, 1.1);
        let p = k.unproject(100.0, 300.0, 1.7);
        let (u, v) = k.project(p).unwrap();
        assert!((u - 100.0).abs() < 1e-3 && (v - 300.0).abs() < 1e-3);
        assert!((k.hfov() - 1.1).abs() < 1e-5);
    }

    #[test]
    fn scaling_keeps_the_field_of_view() {
        let k = Intrinsics::from_hfov(1920, 1440, 1.2);
        let d = k.scaled(256, 192);
        assert!((d.hfov() - k.hfov()).abs() < 1e-5);
        // The same world point lands on the same normalised image position.
        let p = Vec3::new(0.2, -0.1, 1.5);
        let (u0, v0) = k.project(p).unwrap();
        let (u1, v1) = d.project(p).unwrap();
        assert!((u0 / 1920.0 - u1 / 256.0).abs() < 1e-5 && (v0 / 1440.0 - v1 / 192.0).abs() < 1e-5);
    }
}
