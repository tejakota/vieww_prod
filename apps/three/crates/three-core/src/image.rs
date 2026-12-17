//! Images: 8-bit RGB colour and floating-point depth.

use crate::math::Vec3;

/// An 8-bit sRGB image, 3 bytes per pixel, rows top to bottom.
#[derive(Clone, PartialEq, Eq)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl std::fmt::Debug for RgbImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RgbImage({}×{})", self.width, self.height)
    }
}

impl RgbImage {
    pub fn new(width: u32, height: u32) -> RgbImage {
        RgbImage {
            width,
            height,
            data: vec![0; (width * height * 3) as usize],
        }
    }
    pub fn filled(width: u32, height: u32, rgb: [u8; 3]) -> RgbImage {
        let mut img = RgbImage::new(width, height);
        for px in img.data.as_chunks_mut::<3>().0 {
            px.copy_from_slice(&rgb);
        }
        img
    }
    pub fn get(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 3) as usize;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }
    pub fn set(&mut self, x: u32, y: u32, rgb: [u8; 3]) {
        let i = ((y * self.width + x) * 3) as usize;
        self.data[i..i + 3].copy_from_slice(&rgb);
    }
    /// Bilinear sample at a continuous pixel position (pixel centres at
    /// +0.5), as linear-ish floats 0..1 per channel. Clamped at the edges.
    pub fn sample(&self, u: f32, v: f32) -> Vec3 {
        let x = (u - 0.5).clamp(0.0, (self.width - 1) as f32);
        let y = (v - 0.5).clamp(0.0, (self.height - 1) as f32);
        let x0 = x.floor() as u32;
        let y0 = y.floor() as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let c = |x, y| {
            let p = self.get(x, y);
            Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0
        };
        let top = c(x0, y0).lerp(c(x1, y0), fx);
        let bot = c(x0, y1).lerp(c(x1, y1), fx);
        top.lerp(bot, fy)
    }
    /// Variance of a 3×3 Laplacian over the luminance: the standard
    /// "is this frame sharp" score. Higher is sharper.
    pub fn sharpness(&self) -> f32 {
        if self.width < 3 || self.height < 3 {
            return 0.0;
        }
        let lum = |x: u32, y: u32| {
            let p = self.get(x, y);
            0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
        };
        let (mut s, mut s2, mut n) = (0.0f64, 0.0f64, 0.0f64);
        // Sample every other pixel: enough statistics, half the cost.
        for y in (1..self.height - 1).step_by(2) {
            for x in (1..self.width - 1).step_by(2) {
                let l =
                    4.0 * lum(x, y) - lum(x - 1, y) - lum(x + 1, y) - lum(x, y - 1) - lum(x, y + 1);
                s += l as f64;
                s2 += (l * l) as f64;
                n += 1.0;
            }
        }
        let mean = s / n;
        (s2 / n - mean * mean) as f32
    }
    /// Box-downscale by an integer factor.
    pub fn downscale(&self, factor: u32) -> RgbImage {
        let f = factor.max(1);
        let w = (self.width / f).max(1);
        let h = (self.height / f).max(1);
        let mut out = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0u32; 3];
                for dy in 0..f {
                    for dx in 0..f {
                        let p = self.get(
                            (x * f + dx).min(self.width - 1),
                            (y * f + dy).min(self.height - 1),
                        );
                        for c in 0..3 {
                            acc[c] += p[c] as u32;
                        }
                    }
                }
                let n = f * f;
                out.set(
                    x,
                    y,
                    [(acc[0] / n) as u8, (acc[1] / n) as u8, (acc[2] / n) as u8],
                );
            }
        }
        out
    }
    /// Write a binary PPM (handy for debugging; no codec dependency).
    pub fn to_ppm(&self) -> Vec<u8> {
        let mut out = format!("P6\n{} {}\n255\n", self.width, self.height).into_bytes();
        out.extend_from_slice(&self.data);
        out
    }
}

/// A depth map in metres along the camera's +z axis; `0.0` means "no
/// measurement here". `confidence` is 0 (low) .. 2 (high), as ARKit's
/// `ARConfidenceLevel` and ARCore's confidence image both reduce to.
#[derive(Clone, PartialEq)]
pub struct DepthMap {
    pub width: u32,
    pub height: u32,
    pub depth: Vec<f32>,
    pub confidence: Vec<u8>,
}

impl std::fmt::Debug for DepthMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DepthMap({}×{})", self.width, self.height)
    }
}

impl DepthMap {
    pub fn new(width: u32, height: u32) -> DepthMap {
        DepthMap {
            width,
            height,
            depth: vec![0.0; (width * height) as usize],
            confidence: vec![0; (width * height) as usize],
        }
    }
    pub fn at(&self, x: u32, y: u32) -> f32 {
        self.depth[(y * self.width + x) as usize]
    }
    pub fn conf(&self, x: u32, y: u32) -> u8 {
        self.confidence[(y * self.width + x) as usize]
    }
    pub fn set(&mut self, x: u32, y: u32, d: f32, c: u8) {
        let i = (y * self.width + x) as usize;
        self.depth[i] = d;
        self.confidence[i] = c;
    }
    /// Fraction of pixels with a measurement.
    pub fn coverage(&self) -> f32 {
        let valid = self.depth.iter().filter(|d| **d > 0.0).count();
        valid as f32 / self.depth.len().max(1) as f32
    }
    /// Nearest-pixel lookup at a continuous position; 0 when outside.
    pub fn sample_nearest(&self, u: f32, v: f32) -> f32 {
        if u < 0.0 || v < 0.0 {
            return 0.0;
        }
        let (x, y) = (u as u32, v as u32);
        if x >= self.width || y >= self.height {
            return 0.0;
        }
        self.at(x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blurred_image_scores_less_sharp() {
        let mut sharp = RgbImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let on = ((x / 4) + (y / 4)) % 2 == 0;
                sharp.set(x, y, if on { [255; 3] } else { [0; 3] });
            }
        }
        let blurred = sharp.downscale(8);
        let mut up = RgbImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                up.set(x, y, blurred.get(x / 8, y / 8));
            }
        }
        // Averaging 8×8 blocks of a 4-px checkerboard leaves flat grey.
        assert!(sharp.sharpness() > 10.0 * up.sharpness().max(1.0));
    }

    #[test]
    fn bilinear_sample_interpolates() {
        let mut img = RgbImage::new(2, 1);
        img.set(0, 0, [0, 0, 0]);
        img.set(1, 0, [255, 255, 255]);
        let mid = img.sample(1.0, 0.5);
        assert!((mid.x - 0.5).abs() < 1e-3);
    }
}
