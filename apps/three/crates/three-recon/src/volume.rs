//! A dense truncated signed-distance volume (TSDF), KinectFusion style.
//!
//! Every depth frame is fused *projectively*: each voxel is projected into
//! the frame, and the measured depth along that pixel tells how far in
//! front of (positive) or behind (negative) the observed surface the voxel
//! lies. Values are stored divided by the truncation distance, so they sit
//! in −1..1, with a running weighted average per voxel.
//!
//! Two properties matter for `3`:
//!
//! * **Free space is carved.** A voxel a camera saw *through* (the pixel's
//!   depth is far beyond it — the wall behind the person) gets +1. With
//!   cameras all round the subject, everything outside the person is
//!   carved, and voxels never seen at all can safely be treated as inside:
//!   the mesh comes out closed, sides and back included.
//! * **It does not care what moved.** In a turn-in-place capture the person
//!   turns and the room does not; fusing in the person's frame with the
//!   camera pose relative to the person is exactly right for the person,
//!   and the room only ever carves (it is always far beyond the volume).

use three_core::{DepthMap, Intrinsics, Pose, Vec3};

#[derive(Clone)]
pub struct Volume {
    /// Centre of voxel (0,0,0).
    pub origin: Vec3,
    pub voxel: f32,
    pub dims: [usize; 3],
    /// Truncation distance, metres.
    pub trunc: f32,
    pub tsdf: Vec<f32>,
    pub weight: Vec<f32>,
}

impl std::fmt::Debug for Volume {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Volume({:?} voxels of {} mm)",
            self.dims,
            self.voxel * 1000.0
        )
    }
}

/// How much a pixel's measurement counts, by its confidence (0..2).
fn conf_weight(c: u8) -> f32 {
    match c {
        2 => 1.0,
        1 => 0.35,
        _ => 0.0,
    }
}

const MAX_WEIGHT: f32 = 120.0;

impl Volume {
    /// A volume covering the box `lo..hi` at `voxel` metres.
    pub fn new(lo: Vec3, hi: Vec3, voxel: f32, trunc: f32) -> Volume {
        let ext = hi - lo;
        let dims = [
            (ext.x / voxel).ceil().max(1.0) as usize,
            (ext.y / voxel).ceil().max(1.0) as usize,
            (ext.z / voxel).ceil().max(1.0) as usize,
        ];
        let n = dims[0] * dims[1] * dims[2];
        Volume {
            origin: lo + Vec3::splat(voxel * 0.5),
            voxel,
            dims,
            trunc,
            tsdf: vec![1.0; n],
            weight: vec![0.0; n],
        }
    }

    /// Declare every voxel the model does not cover (`keep` is false:
    /// outside the subject's cylinder, below the floor cut) as empty space.
    /// Without this, those voxels would stay "never observed" — which
    /// meshing treats as inside — and close the grid's corners into a box.
    pub fn mark_outside(&mut self, keep: &dyn Fn(Vec3) -> bool) {
        for z in 0..self.dims[2] {
            for y in 0..self.dims[1] {
                for x in 0..self.dims[0] {
                    if !keep(self.center(x, y, z)) {
                        let i = self.index(x, y, z);
                        self.tsdf[i] = 1.0;
                        // A token weight: "known empty", outweighed by any
                        // real measurement.
                        self.weight[i] = 1e-3;
                    }
                }
            }
        }
    }

    /// Decide, for every voxel no camera observed, whether it is inside the
    /// subject or empty space nobody could see into (under a bench, behind
    /// a chair leg). An unknown voxel is **inside** when, looking along at
    /// least five of the six axis directions, the first *observed* voxel is
    /// inside the surface — a body's interior and a closed crevice qualify;
    /// the open pocket under a bench (empty to the sides, the floor cut
    /// below) does not. One sweep per direction: linear time.
    #[allow(clippy::needless_range_loop)]
    pub fn resolve_unknown(&mut self) {
        let [dx, dy, dz] = self.dims;
        let n = self.len();
        let mut votes = vec![0u8; n];
        let known = |w: f32| w > 0.0;
        for axis in 0..3 {
            let (len, a_dims) = match axis {
                0 => (dx, (dy, dz)),
                1 => (dy, (dx, dz)),
                _ => (dz, (dx, dy)),
            };
            for b in 0..a_dims.1 {
                for a in 0..a_dims.0 {
                    let idx = |t: usize| match axis {
                        0 => self.index(t, a, b),
                        1 => self.index(a, t, b),
                        _ => self.index(a, b, t),
                    };
                    // Forward then backward along the line; the grid's edge
                    // counts as outside.
                    for dir in 0..2 {
                        let mut inside = false;
                        for s in 0..len {
                            let t = if dir == 0 { s } else { len - 1 - s };
                            let i = idx(t);
                            if known(self.weight[i]) {
                                inside = self.tsdf[i] < 0.0;
                            } else if inside {
                                votes[i] += 1;
                            }
                        }
                    }
                }
            }
        }
        for i in 0..n {
            if !known(self.weight[i]) {
                self.tsdf[i] = if votes[i] >= 5 { -1.0 } else { 1.0 };
                self.weight[i] = 1e-3;
            }
        }
    }

    /// Close the holes in a level floor at height `y0`: patches no camera
    /// saw — under the subject's bench, the shadow the person casts from a
    /// phone on a stand — get the plane, wherever they lie within the floor
    /// that *was* seen (between its seen edges along a row, or along a
    /// column). Solid measurements there are kept; the floor beyond what was
    /// seen is not extended.
    ///
    /// Where the floor *was* seen within 3 cm of the plane, it is snapped to
    /// the plane: at a grazing angle two metres off, single-view LiDAR noise
    /// is centimetres and would otherwise pock a paved floor with holes.
    /// Anything standing more than 3 cm proud of it is left as measured.
    pub fn fill_floor(&mut self, y0: f32) {
        let [dx, dy, dz] = self.dims;
        let band: Vec<usize> = (0..dy)
            .filter(|&y| (self.center(0, y, 0).y - y0).abs() < self.trunc)
            .collect();
        if band.is_empty() {
            return;
        }
        // A column's floor was seen if it holds a surface crossing in the band.
        let mut seen = vec![false; dx * dz];
        for z in 0..dz {
            for x in 0..dx {
                let mut pos = false;
                let mut neg = false;
                for &y in &band {
                    let i = self.index(x, y, z);
                    if self.weight[i] > 0.0 {
                        if self.tsdf[i] < 0.0 {
                            neg = true;
                        } else {
                            pos = true;
                        }
                    }
                }
                seen[z * dx + x] = pos && neg;
            }
        }
        let plane = |v: &Volume, x: usize, y: usize, z: usize| {
            ((v.center(x, y, z).y - y0) / v.trunc).clamp(-1.0, 1.0)
        };
        for z in 0..dz {
            for x in 0..dx {
                if !seen[z * dx + x] {
                    continue;
                }
                // Where this column's surface crosses, from above.
                let mut cross = None;
                for w in band.windows(2).rev() {
                    let (ia, ib) = (self.index(x, w[1], z), self.index(x, w[0], z));
                    let (a, b) = (self.tsdf[ia], self.tsdf[ib]);
                    if self.weight[ia] > 0.0 && self.weight[ib] > 0.0 && a >= 0.0 && b < 0.0 {
                        let ya = self.center(x, w[1], z).y;
                        cross = Some(ya - self.voxel * a / (a - b));
                        break;
                    }
                }
                let snap = cross.is_some_and(|c| (c - y0).abs() < 0.03);
                for &y in &band {
                    let i = self.index(x, y, z);
                    // Snap; or, where something stands on the floor, only
                    // complete the voxels a grazing ray never reached.
                    if snap || self.weight[i] == 0.0 {
                        self.tsdf[i] = plane(self, x, y, z);
                        self.weight[i] = self.weight[i].max(1e-3);
                    }
                }
            }
        }
        let span = |v: &mut dyn Iterator<Item = bool>| {
            let flags: Vec<bool> = v.collect();
            let first = flags.iter().position(|f| *f);
            let last = flags.iter().rposition(|f| *f);
            (first, last)
        };
        let mut fill = vec![false; dx * dz];
        let mut in_row = vec![false; dx * dz];
        for z in 0..dz {
            if let (Some(a), Some(b)) = span(&mut (0..dx).map(|x| seen[z * dx + x])) {
                for x in a..=b {
                    in_row[z * dx + x] = true;
                }
            }
        }
        for x in 0..dx {
            if let (Some(a), Some(b)) = span(&mut (0..dz).map(|z| seen[z * dx + x])) {
                for z in a..=b {
                    fill[z * dx + x] = !seen[z * dx + x];
                }
            }
        }
        for (f, r) in fill.iter_mut().zip(&in_row) {
            *f = (*f || *r) && !seen.is_empty();
        }
        for z in 0..dz {
            for x in 0..dx {
                if !fill[z * dx + x] || seen[z * dx + x] {
                    continue;
                }
                for &y in &band {
                    let i = self.index(x, y, z);
                    // Unseen, or seen only as noise that never crossed: the
                    // plane, unless something solid was measured here.
                    if self.weight[i] == 0.0 || self.tsdf[i] >= 0.0 {
                        self.tsdf[i] = plane(self, x, y, z);
                        self.weight[i] = self.weight[i].max(1e-3);
                    }
                }
            }
        }
    }

    pub fn len(&self) -> usize {
        self.tsdf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tsdf.is_empty()
    }

    #[inline]
    pub fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.dims[1] + y) * self.dims[0] + x
    }

    pub fn center(&self, x: usize, y: usize, z: usize) -> Vec3 {
        self.origin + Vec3::new(x as f32, y as f32, z as f32) * self.voxel
    }

    /// The box the voxel centres span.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let hi = self.center(self.dims[0] - 1, self.dims[1] - 1, self.dims[2] - 1);
        (self.origin, hi)
    }

    /// Fuse one depth frame seen from `cam_to_model`. `keep` decides, for a
    /// voxel centre in model space, whether this volume models it at all
    /// (voxels outside stay untouched — used to keep the floor out).
    pub fn integrate(
        &mut self,
        depth: &DepthMap,
        k: &Intrinsics,
        cam_to_model: &Pose,
        keep: &(dyn Fn(Vec3) -> bool + Sync),
    ) {
        let m2c = cam_to_model.inverse();
        let [dx, dy, dz] = self.dims;
        let slab = dx * dy;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .min(8);
        let per = dz.div_ceil(threads);
        let origin = self.origin;
        let vs = self.voxel;
        let trunc = self.trunc;
        let col0 = m2c.r.col(0) * vs;
        let (fx, fy, cx, cy) = (k.fx, k.fy, k.cx, k.cy);
        let (w, h) = (depth.width as i32, depth.height as i32);
        std::thread::scope(|s| {
            for (ci, (tsdf, weight)) in self
                .tsdf
                .chunks_mut(slab * per)
                .zip(self.weight.chunks_mut(slab * per))
                .enumerate()
            {
                let z0 = ci * per;
                s.spawn(move || {
                    let zn = tsdf.len() / slab;
                    for zi in 0..zn {
                        let z = z0 + zi;
                        for y in 0..dy {
                            let p0 = origin + Vec3::new(0.0, y as f32 * vs, z as f32 * vs);
                            let mut pc = m2c.apply(p0);
                            let row = zi * slab + y * dx;
                            for x in 0..dx {
                                if x > 0 {
                                    pc += col0;
                                }
                                if pc.z <= 0.05 {
                                    continue;
                                }
                                let u = (fx * pc.x / pc.z + cx) as i32;
                                let v = (fy * pc.y / pc.z + cy) as i32;
                                if u < 0 || v < 0 || u >= w || v >= h {
                                    continue;
                                }
                                let pi = (v * w + u) as usize;
                                let d = depth.depth[pi];
                                if d <= 0.0 {
                                    continue;
                                }
                                let cw = conf_weight(depth.confidence[pi]);
                                if cw == 0.0 {
                                    continue;
                                }
                                let sdf = d - pc.z;
                                if sdf < -trunc {
                                    continue;
                                }
                                let p =
                                    origin + Vec3::new(x as f32 * vs, y as f32 * vs, z as f32 * vs);
                                if !keep(p) {
                                    continue;
                                }
                                let t = (sdf / trunc).min(1.0);
                                let i = row + x;
                                let w0 = weight[i];
                                let w1 = (w0 + cw).min(MAX_WEIGHT);
                                tsdf[i] = (tsdf[i] * w0 + t * cw) / (w0 + cw);
                                weight[i] = w1;
                            }
                        }
                    }
                });
            }
        });
    }

    /// Trilinear sample at a model-space point. `None` where any of the
    /// eight surrounding voxels was never observed, or outside the grid.
    pub fn sample(&self, p: Vec3) -> Option<f32> {
        let g = (p - self.origin) / self.voxel;
        let (x0, y0, z0) = (g.x.floor(), g.y.floor(), g.z.floor());
        if x0 < 0.0 || y0 < 0.0 || z0 < 0.0 {
            return None;
        }
        let (xi, yi, zi) = (x0 as usize, y0 as usize, z0 as usize);
        if xi + 1 >= self.dims[0] || yi + 1 >= self.dims[1] || zi + 1 >= self.dims[2] {
            return None;
        }
        let (fx, fy, fz) = (g.x - x0, g.y - y0, g.z - z0);
        let mut acc = 0.0;
        for dz in 0..2 {
            for dy in 0..2 {
                for dx in 0..2 {
                    let i = self.index(xi + dx, yi + dy, zi + dz);
                    if self.weight[i] <= 0.0 {
                        return None;
                    }
                    let w = (if dx == 1 { fx } else { 1.0 - fx })
                        * (if dy == 1 { fy } else { 1.0 - fy })
                        * (if dz == 1 { fz } else { 1.0 - fz });
                    acc += w * self.tsdf[i];
                }
            }
        }
        Some(acc)
    }

    /// Surface normal (normalised TSDF gradient) at a model-space point.
    pub fn normal(&self, p: Vec3) -> Option<Vec3> {
        let e = self.voxel;
        let gx = self.sample(p + Vec3::X * e)? - self.sample(p - Vec3::X * e)?;
        let gy = self.sample(p + Vec3::Y * e)? - self.sample(p - Vec3::Y * e)?;
        let gz = self.sample(p + Vec3::Z * e)? - self.sample(p - Vec3::Z * e)?;
        let n = Vec3::new(gx, gy, gz).normalized();
        (n.length_sq() > 0.5).then_some(n)
    }

    /// Ray-cast the fused surface from a camera: per pixel, the model-space
    /// surface point and normal, or `None`. This is the "model view" ICP
    /// aligns the next frame against.
    pub fn raycast(&self, cam_to_model: &Pose, k: &Intrinsics, stride: u32) -> RayMap {
        let w = k.width.div_ceil(stride);
        let h = k.height.div_ceil(stride);
        let (lo, hi) = self.bounds();
        let o = cam_to_model.position();
        let mut points = vec![None; (w * h) as usize];
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .min(8) as u32;
        let per = h.div_ceil(threads);
        std::thread::scope(|s| {
            for (ti, chunk) in points.chunks_mut((per * w) as usize).enumerate() {
                let y0 = ti as u32 * per;
                s.spawn(move || {
                    for (j, slot) in chunk.iter_mut().enumerate() {
                        let x = j as u32 % w;
                        let y = y0 + j as u32 / w;
                        let rc = k.ray((x * stride) as f32 + 0.5, (y * stride) as f32 + 0.5);
                        let d = cam_to_model.rotate(rc);
                        *slot = self.cast(o, d, lo, hi);
                    }
                });
            }
        });
        RayMap {
            width: w,
            height: h,
            stride,
            points,
        }
    }

    fn cast(&self, o: Vec3, d: Vec3, lo: Vec3, hi: Vec3) -> Option<(Vec3, Vec3)> {
        // Clip the ray to the grid box.
        let mut t0 = 0.05f32;
        let mut t1 = 8.0f32;
        for a in 0..3 {
            let (oa, da, la, ha) = (o[a], d[a], lo[a] + self.voxel, hi[a] - self.voxel);
            if da.abs() < 1e-9 {
                if oa < la || oa > ha {
                    return None;
                }
            } else {
                let (mut ta, mut tb) = ((la - oa) / da, (ha - oa) / da);
                if ta > tb {
                    std::mem::swap(&mut ta, &mut tb);
                }
                t0 = t0.max(ta);
                t1 = t1.min(tb);
            }
        }
        if t0 >= t1 {
            return None;
        }
        let mut t = t0;
        let mut prev: Option<(f32, f32)> = None;
        while t < t1 {
            let p = o + d * t;
            match self.sample(p) {
                Some(v) => {
                    if v < 0.0 {
                        if let Some((pt, pv)) = prev {
                            // Linear root between the last positive sample and here.
                            let tz = pt + (t - pt) * pv / (pv - v);
                            let hit = o + d * tz;
                            return self.normal(hit).map(|n| (hit, n));
                        }
                        return None; // started inside: not a front surface
                    }
                    prev = Some((t, v));
                    t += (v * self.trunc * 0.8).max(self.voxel * 0.5);
                }
                None => {
                    prev = None;
                    t += self.voxel;
                }
            }
        }
        None
    }
}

/// A ray-cast of the model: model-space point + normal per (strided) pixel.
#[derive(Debug, Clone)]
pub struct RayMap {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub points: Vec<Option<(Vec3, Vec3)>>,
}

impl RayMap {
    pub fn at(&self, x: u32, y: u32) -> Option<(Vec3, Vec3)> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.points[(y * self.width + x) as usize]
    }
    pub fn hits(&self) -> usize {
        self.points.iter().filter(|p| p.is_some()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A floor at y = 0 observed everywhere except a disc in the middle (the
    /// shadow of a person) and beyond x > 0.4 (never looked at).
    fn floor_with_hole() -> Volume {
        let mut v = Volume::new(
            Vec3::new(-0.6, -0.2, -0.6),
            Vec3::new(0.6, 0.2, 0.6),
            0.02,
            0.06,
        );
        for z in 0..v.dims[2] {
            for y in 0..v.dims[1] {
                for x in 0..v.dims[0] {
                    let p = v.center(x, y, z);
                    let hole = p.x * p.x + p.z * p.z < 0.15 * 0.15;
                    if hole || p.x > 0.4 || p.y < -0.06 {
                        continue;
                    }
                    let i = v.index(x, y, z);
                    v.tsdf[i] = (p.y / 0.06).clamp(-1.0, 1.0);
                    v.weight[i] = 5.0;
                }
            }
        }
        v
    }

    #[test]
    fn open_meshing_invents_nothing_and_floor_holes_close_within_what_was_seen() {
        use crate::mesh::surface_nets_open;
        let v = floor_with_hole();
        let area = |v: &Volume| {
            let m = surface_nets_open(v);
            let (lo, hi) = m.bounds();
            let a: f32 = m
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| {
                    let p = |i: u32| m.positions[i as usize];
                    (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).length() * 0.5
                })
                .sum();
            (a, lo, hi, m)
        };
        let (before, lo, hi, m) = area(&v);
        assert!(hi.x < 0.42, "nothing beyond what was seen: {hi:?}");
        assert!(
            lo.y > -0.03 && hi.y < 0.03,
            "only the floor: {lo:?}..{hi:?}"
        );
        assert!(
            m.positions
                .iter()
                .all(|p| p.x * p.x + p.z * p.z > 0.12 * 0.12),
            "the shadow is a hole"
        );
        let mut filled = v.clone();
        filled.fill_floor(0.0);
        let (after, _, hi2, _) = area(&filled);
        let disc = std::f32::consts::PI * 0.15 * 0.15;
        assert!(
            after - before > disc * 0.8,
            "the hole closed: +{:.3} m² of {disc:.3}",
            after - before
        );
        assert!(
            hi2.x < 0.42,
            "and the floor did not grow past what was seen"
        );
    }

    #[test]
    fn unseen_pockets_open_and_unseen_interiors_stay_solid() {
        // A slab (a bench top) seen from above and the sides only: its
        // interior is enclosed by observed surface → solid; the space under
        // it, open to the sides and the bottom → empty.
        let mut v = Volume::new(Vec3::splat(-0.3), Vec3::splat(0.3), 0.01, 0.03);
        for z in 0..v.dims[2] {
            for y in 0..v.dims[1] {
                for x in 0..v.dims[0] {
                    let p = v.center(x, y, z);
                    let i = v.index(x, y, z);
                    // Slab: |x|,|z| < 0.15, 0 < y < 0.05.
                    let q = Vec3::new(
                        p.x.abs() - 0.15,
                        (p.y - 0.025).abs() - 0.025,
                        p.z.abs() - 0.15,
                    );
                    let d = q.max(Vec3::ZERO).length() + q.max_elem().min(0.0);
                    let under = p.y < 0.0 && p.x.abs() < 0.14 && p.z.abs() < 0.14;
                    if d > -0.03 && !under {
                        v.tsdf[i] = (d / 0.03).min(1.0);
                        v.weight[i] = 1.0;
                    }
                }
            }
        }
        v.resolve_unknown();
        let at = |v: &Volume, p: Vec3| {
            let g = (p - v.origin) / v.voxel;
            v.tsdf[v.index(
                g.x.round() as usize,
                g.y.round() as usize,
                g.z.round() as usize,
            )]
        };
        assert!(
            at(&v, Vec3::new(0.0, 0.025, 0.0)) < 0.0,
            "slab interior solid"
        );
        assert!(
            at(&v, Vec3::new(0.0, -0.15, 0.0)) > 0.0,
            "under the slab empty"
        );
    }

    /// Depth of a sphere of radius `r` at the origin, from a camera.
    fn sphere_depth(pose: &Pose, k: &Intrinsics, r: f32) -> DepthMap {
        let mut d = DepthMap::new(k.width, k.height);
        let o = pose.position();
        for y in 0..k.height {
            for x in 0..k.width {
                let rc = k.ray(x as f32 + 0.5, y as f32 + 0.5);
                let dir = pose.rotate(rc);
                let b = o.dot(dir);
                let c = o.dot(o) - r * r;
                let disc = b * b - c;
                if disc >= 0.0 {
                    let t = -b - disc.sqrt();
                    d.set(x, y, t * rc.z, 2);
                } else {
                    d.set(x, y, 5.0, 2); // a far wall
                }
            }
        }
        d
    }

    #[test]
    fn fusing_views_of_a_sphere_recovers_its_surface() {
        let k = Intrinsics::from_hfov(96, 96, 0.9);
        let mut vol = Volume::new(Vec3::splat(-0.4), Vec3::splat(0.4), 0.01, 0.03);
        for i in 0..12 {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            let pose = Pose::look_at(Vec3::new(a.sin(), 0.2, a.cos()) * 1.0, Vec3::ZERO, Vec3::Y);
            let d = sphere_depth(&pose, &k, 0.25);
            vol.integrate(&d, &k, &pose, &|_| true);
        }
        // On the surface the TSDF is ~0; inside it is never observed or < 0.
        let on = vol.sample(Vec3::new(0.25, 0.0, 0.0)).unwrap();
        assert!(on.abs() < 0.2, "surface value {on}");
        let out = vol.sample(Vec3::new(0.33, 0.0, 0.0)).unwrap();
        assert!(out > 0.9, "carved free space {out}");
        // A ray cast from a new direction lands on the sphere.
        let pose = Pose::look_at(Vec3::new(0.7, 0.5, 0.5), Vec3::ZERO, Vec3::Y);
        let map = vol.raycast(&pose, &k, 4);
        assert!(map.hits() > 20);
        for (p, n) in map.points.iter().flatten() {
            assert!(
                (p.length() - 0.25).abs() < 0.012,
                "hit at radius {}",
                p.length()
            );
            assert!(n.dot(p.normalized()) > 0.9, "outward normal");
        }
    }
}
