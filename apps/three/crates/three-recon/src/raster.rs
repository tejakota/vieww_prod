//! A small software rasterizer: depth buffers for visibility, and textured
//! renders for posters, previews and tests. No window, no GPU.

use three_core::{Intrinsics, Pose, RgbImage, TexturedMesh, Vec3};

const NEAR: f32 = 0.05;

/// Per pixel: camera-space depth (+z) of the nearest surface and which
/// triangle it belongs to (`u32::MAX` = none).
#[derive(Debug, Clone)]
pub struct ZBuffer {
    pub width: u32,
    pub height: u32,
    pub depth: Vec<f32>,
    pub tri: Vec<u32>,
}

impl ZBuffer {
    pub fn at(&self, x: u32, y: u32) -> f32 {
        self.depth[(y * self.width + x) as usize]
    }
    /// Is the pixel a camera-space point lands on next to the model's
    /// outline (empty space within `r` buffer pixels)? Colour sampled there
    /// mixes in the background — the wall bleeding onto a shoulder.
    pub fn near_silhouette(&self, k: &Intrinsics, pc: Vec3, r: i64) -> bool {
        let Some((u, v)) = k.project(pc) else {
            return true;
        };
        let sx = (u / k.width as f32 * self.width as f32) as i64;
        let sy = (v / k.height as f32 * self.height as f32) as i64;
        for dy in -r..=r {
            for dx in -r..=r {
                let (x, y) = (sx + dx, sy + dy);
                if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
                    return true;
                }
                if !self.at(x as u32, y as u32).is_finite() {
                    return true;
                }
            }
        }
        false
    }

    /// Is a camera-space point visible (not behind the stored surface by
    /// more than `tol` metres)? Off-image points are not visible.
    /// Like [`near_silhouette`](Self::near_silhouette), but also true where
    /// something stands more than `gap` metres in front of the point within
    /// `r` pixels: the edge of a person seen against the wall behind them.
    pub fn near_edge(&self, k: &Intrinsics, pc: Vec3, r: i64, gap: f32) -> bool {
        let Some((u, v)) = k.project(pc) else {
            return true;
        };
        let sx = (u / k.width as f32 * self.width as f32) as i64;
        let sy = (v / k.height as f32 * self.height as f32) as i64;
        for dy in -r..=r {
            for dx in -r..=r {
                let (x, y) = (sx + dx, sy + dy);
                if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
                    return true;
                }
                let d = self.at(x as u32, y as u32);
                if !d.is_finite() || d < pc.z - gap {
                    return true;
                }
            }
        }
        false
    }

    pub fn visible(&self, k: &Intrinsics, pc: Vec3, tol: f32) -> bool {
        let Some((u, v)) = k.project(pc) else {
            return false;
        };
        if !k.contains(u, v) {
            return false;
        }
        let sx = (u / k.width as f32 * self.width as f32) as u32;
        let sy = (v / k.height as f32 * self.height as f32) as u32;
        if sx >= self.width || sy >= self.height {
            return false;
        }
        pc.z <= self.at(sx, sy) + tol
    }
}

/// Visit every pixel a triangle covers (pixel centres), with
/// perspective-correct barycentrics. `cb(x, y, z, [b0, b1, b2])`.
fn raster_tri(
    p: [Vec3; 3],
    k: &Intrinsics,
    w: u32,
    h: u32,
    mut cb: impl FnMut(u32, u32, f32, [f32; 3]),
) {
    if p.iter().any(|v| v.z < NEAR) {
        return;
    }
    let sx = w as f32 / k.width as f32;
    let sy = h as f32 / k.height as f32;
    let s: Vec<(f32, f32)> = p
        .iter()
        .map(|v| {
            (
                (k.fx * v.x / v.z + k.cx) * sx,
                (k.fy * v.y / v.z + k.cy) * sy,
            )
        })
        .collect();
    let area = (s[1].0 - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (s[1].1 - s[0].1);
    if area.abs() < 1e-9 {
        return;
    }
    let minx = s
        .iter()
        .map(|q| q.0)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.0) as i64;
    let maxx = s
        .iter()
        .map(|q| q.0)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min(w as f32 - 1.0) as i64;
    let miny = s
        .iter()
        .map(|q| q.1)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.0) as i64;
    let maxy = s
        .iter()
        .map(|q| q.1)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min(h as f32 - 1.0) as i64;
    let inv_z = [1.0 / p[0].z, 1.0 / p[1].z, 1.0 / p[2].z];
    for y in miny..=maxy {
        for x in minx..=maxx {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let e =
                |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (py - a.1) - (px - a.0) * (b.1 - a.1);
            let w0 = e(s[1], s[2]) / area;
            let w1 = e(s[2], s[0]) / area;
            let w2 = e(s[0], s[1]) / area;
            if w0 < -1e-5 || w1 < -1e-5 || w2 < -1e-5 {
                continue;
            }
            // Perspective-correct barycentrics and depth.
            let iz = w0 * inv_z[0] + w1 * inv_z[1] + w2 * inv_z[2];
            let z = 1.0 / iz;
            let b = [w0 * inv_z[0] * z, w1 * inv_z[1] * z, w2 * inv_z[2] * z];
            cb(x as u32, y as u32, z, b);
        }
    }
}

/// Depth buffer of a mesh seen from `cam_to_model`, at `w × h` (the
/// intrinsics are scaled to it).
pub fn depth_buffer(
    positions: &[Vec3],
    indices: &[u32],
    cam_to_model: &Pose,
    k: &Intrinsics,
    w: u32,
    h: u32,
) -> ZBuffer {
    let m2c = cam_to_model.inverse();
    let cam: Vec<Vec3> = positions.iter().map(|p| m2c.apply(*p)).collect();
    let mut zb = ZBuffer {
        width: w,
        height: h,
        depth: vec![f32::INFINITY; (w * h) as usize],
        tri: vec![u32::MAX; (w * h) as usize],
    };
    for (ti, t) in indices.as_chunks::<3>().0.iter().enumerate() {
        let p = [cam[t[0] as usize], cam[t[1] as usize], cam[t[2] as usize]];
        // Back-face cull: only surfaces facing the camera occlude usefully
        // for a closed mesh, and it halves the work.
        if (p[1] - p[0]).cross(p[2] - p[0]).dot(p[0]) >= 0.0 {
            continue;
        }
        raster_tri(p, k, w, h, |x, y, z, _| {
            let i = (y * w + x) as usize;
            if z < zb.depth[i] {
                zb.depth[i] = z;
                zb.tri[i] = ti as u32;
            }
        });
    }
    zb
}

/// Render a textured mesh from a camera, over `background`. The atlas
/// already carries the light it was photographed in, so it is drawn as is,
/// with a touch of shading so the shape still reads where texture is flat.
pub fn render(
    mesh: &TexturedMesh,
    cam_to_model: &Pose,
    k: &Intrinsics,
    background: [u8; 3],
) -> RgbImage {
    let (w, h) = (k.width, k.height);
    let positions: Vec<Vec3> = mesh
        .positions
        .iter()
        .map(|p| Vec3::from_array(*p))
        .collect();
    let zb = depth_buffer(&positions, &mesh.indices, cam_to_model, k, w, h);
    let m2c = cam_to_model.inverse();
    let mut img = RgbImage::filled(w, h, background);
    let view_dir = cam_to_model.forward();
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let ti = zb.tri[i];
            if ti == u32::MAX {
                continue;
            }
            let t = &mesh.indices[ti as usize * 3..ti as usize * 3 + 3];
            let p: Vec<Vec3> = t
                .iter()
                .map(|&v| m2c.apply(positions[v as usize]))
                .collect();
            // Recompute this pixel's barycentrics.
            let mut bary = [1.0 / 3.0; 3];
            raster_pixel(&[p[0], p[1], p[2]], k, x, y, &mut bary);
            let uv = |j: usize| mesh.uvs[t[j] as usize];
            let u = bary[0] * uv(0)[0] + bary[1] * uv(1)[0] + bary[2] * uv(2)[0];
            let v = bary[0] * uv(0)[1] + bary[1] * uv(1)[1] + bary[2] * uv(2)[1];
            let c = mesh
                .atlas
                .sample(u * mesh.atlas.width as f32, v * mesh.atlas.height as f32);
            let n = Vec3::from_array(mesh.normals[t[0] as usize]) * bary[0]
                + Vec3::from_array(mesh.normals[t[1] as usize]) * bary[1]
                + Vec3::from_array(mesh.normals[t[2] as usize]) * bary[2];
            let shade = 0.88 + 0.12 * (-n.normalized().dot(view_dir)).max(0.0);
            let c = c * shade;
            let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            img.set(x, y, [f(c.x), f(c.y), f(c.z)]);
        }
    }
    img
}

/// Render several meshes together (the subject and its surroundings), each
/// with its own atlas, nearest surface winning.
#[allow(clippy::needless_range_loop)]
pub fn render_layers(
    meshes: &[Option<&TexturedMesh>],
    cam_to_model: &Pose,
    k: &Intrinsics,
    background: [u8; 3],
) -> RgbImage {
    let (w, h) = (k.width, k.height);
    let mut img = RgbImage::filled(w, h, background);
    let mut best = vec![f32::INFINITY; (w * h) as usize];
    for mesh in meshes.iter().flatten() {
        let positions: Vec<Vec3> = mesh
            .positions
            .iter()
            .map(|p| Vec3::from_array(*p))
            .collect();
        let zb = depth_buffer(&positions, &mesh.indices, cam_to_model, k, w, h);
        let layer = render(mesh, cam_to_model, k, background);
        for i in 0..(w * h) as usize {
            let z = zb.depth[i];
            if z < best[i] {
                best[i] = z;
                img.data[i * 3..i * 3 + 3].copy_from_slice(&layer.data[i * 3..i * 3 + 3]);
            }
        }
    }
    img
}

fn raster_pixel(p: &[Vec3; 3], k: &Intrinsics, x: u32, y: u32, out: &mut [f32; 3]) {
    let s: Vec<(f32, f32)> = p
        .iter()
        .map(|v| (k.fx * v.x / v.z + k.cx, k.fy * v.y / v.z + k.cy))
        .collect();
    let area = (s[1].0 - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (s[1].1 - s[0].1);
    if area.abs() < 1e-9 {
        return;
    }
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let e = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (py - a.1) - (px - a.0) * (b.1 - a.1);
    let w = [
        e(s[1], s[2]) / area,
        e(s[2], s[0]) / area,
        e(s[0], s[1]) / area,
    ];
    let iz = w[0] / p[0].z + w[1] / p[1].z + w[2] / p[2].z;
    let z = 1.0 / iz;
    *out = [w[0] / p[0].z * z, w[1] / p[1].z * z, w[2] / p[2].z * z];
}

/// Visit every atlas texel a triangle covers in UV space, with plain
/// barycentrics: texture baking's loop. `pad` widens coverage by that many
/// texels so seams never sample an unbaked texel.
pub fn raster_uv(
    uv: [[f32; 2]; 3],
    size: (u32, u32),
    pad: f32,
    mut cb: impl FnMut(u32, u32, [f32; 3]),
) {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let s: Vec<(f32, f32)> = uv.iter().map(|q| (q[0] * w, q[1] * h)).collect();
    let area = (s[1].0 - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (s[1].1 - s[0].1);
    if area.abs() < 1e-12 {
        return;
    }
    let minx = (s.iter().map(|q| q.0).fold(f32::INFINITY, f32::min) - pad)
        .floor()
        .max(0.0) as i64;
    let maxx = (s.iter().map(|q| q.0).fold(f32::NEG_INFINITY, f32::max) + pad)
        .ceil()
        .min(w - 1.0) as i64;
    let miny = (s.iter().map(|q| q.1).fold(f32::INFINITY, f32::min) - pad)
        .floor()
        .max(0.0) as i64;
    let maxy = (s.iter().map(|q| q.1).fold(f32::NEG_INFINITY, f32::max) + pad)
        .ceil()
        .min(h - 1.0) as i64;
    // Edge lengths, to turn the pad (texels) into barycentric slack.
    let len =
        |a: (f32, f32), b: (f32, f32)| ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt().max(1e-6);
    let slack = [
        pad * len(s[1], s[2]) / area.abs(),
        pad * len(s[2], s[0]) / area.abs(),
        pad * len(s[0], s[1]) / area.abs(),
    ];
    for y in miny..=maxy {
        for x in minx..=maxx {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let e =
                |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (py - a.1) - (px - a.0) * (b.1 - a.1);
            let b = [
                e(s[1], s[2]) / area,
                e(s[2], s[0]) / area,
                e(s[0], s[1]) / area,
            ];
            if b[0] < -slack[0] || b[1] < -slack[1] || b[2] < -slack[2] {
                continue;
            }
            // Clamp into the triangle so padded texels take an edge point.
            let c = [b[0].max(0.0), b[1].max(0.0), b[2].max(0.0)];
            let sum = c[0] + c[1] + c[2];
            cb(x as u32, y as u32, [c[0] / sum, c[1] / sum, c[2] / sum]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_in_front_of_the_camera_fills_its_depth() {
        let pos = vec![
            Vec3::new(-0.5, -0.5, 0.0),
            Vec3::new(0.5, -0.5, 0.0),
            Vec3::new(0.5, 0.5, 0.0),
            Vec3::new(-0.5, 0.5, 0.0),
        ];
        // Counter-clockwise seen from +z (outward normal +z).
        let idx = vec![0, 1, 2, 0, 2, 3];
        let k = Intrinsics::from_hfov(64, 64, 0.6);
        let cam = Pose::look_at(Vec3::new(0.0, 0.0, 2.0), Vec3::ZERO, Vec3::Y);
        let zb = depth_buffer(&pos, &idx, &cam, &k, 64, 64);
        assert!((zb.at(32, 32) - 2.0).abs() < 1e-3);
        // From behind, the back face is culled.
        let back = Pose::look_at(Vec3::new(0.0, 0.0, -2.0), Vec3::ZERO, Vec3::Y);
        let zb = depth_buffer(&pos, &idx, &back, &k, 64, 64);
        assert!(zb.at(32, 32).is_infinite());
    }
}
