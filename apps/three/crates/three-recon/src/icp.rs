//! Point-to-plane ICP with projective data association (KinectFusion's
//! tracker): align a new depth frame to a ray-cast of the model so far.
//!
//! The device's own tracking (ARKit / ARCore world tracking) drifts a few
//! millimetres to centimetres over a capture, and in a turn-in-place capture
//! it does not know the person turned at all. ICP fixes both: it finds the
//! camera pose *relative to the person's model* that makes the new depth
//! agree with the surface already fused.

use three_core::{DepthMap, Intrinsics, Mat3, Pose, Vec3};

use crate::volume::RayMap;

#[derive(Debug, Clone, Copy)]
pub struct IcpResult {
    pub pose: Pose,
    /// Points that found a partner on the model in the last iteration.
    pub inliers: usize,
    /// Root-mean-square point-to-plane distance of the inliers, metres.
    pub rmse: f32,
    /// Whether the alignment is trustworthy enough to fuse with.
    pub ok: bool,
}

/// Align `depth` (seen through `k`) to `model`, a ray-cast made from
/// `ref_pose`, starting at `init` (camera-to-model). `select` keeps only
/// model-space points that belong to the subject.
pub fn align(
    depth: &DepthMap,
    k: &Intrinsics,
    model: &RayMap,
    ref_pose: &Pose,
    init: &Pose,
    select: &dyn Fn(Vec3) -> bool,
) -> IcpResult {
    // Source points (camera space), every other pixel, confident only.
    let mut src = Vec::with_capacity((depth.width * depth.height / 4) as usize);
    for y in (0..depth.height).step_by(2) {
        for x in (0..depth.width).step_by(2) {
            let d = depth.at(x, y);
            if d > 0.0 && depth.conf(x, y) == 2 {
                src.push(k.unproject(x as f32 + 0.5, y as f32 + 0.5, d));
            }
        }
    }
    let ref_inv = ref_pose.inverse();
    let mut pose = *init;
    let mut inliers = 0;
    let mut rmse = f32::INFINITY;
    let thresholds = [
        0.05f32, 0.04, 0.03, 0.025, 0.02, 0.016, 0.013, 0.011, 0.01, 0.01, 0.01, 0.01,
    ];
    for &thr in &thresholds {
        let mut a = [[0.0f64; 6]; 6];
        let mut b = [0.0f64; 6];
        let mut n_in = 0usize;
        let mut sq = 0.0f64;
        for &pc in &src {
            let pm = pose.apply(pc);
            if !select(pm) {
                continue;
            }
            let q = ref_inv.apply(pm);
            let Some((u, v)) = k.project(q) else { continue };
            let (mx, my) = (
                (u / model.stride as f32) as i64,
                (v / model.stride as f32) as i64,
            );
            if mx < 0 || my < 0 {
                continue;
            }
            let Some((tp, tn)) = model.at(mx as u32, my as u32) else {
                continue;
            };
            let diff = pm - tp;
            if diff.length() > thr {
                continue;
            }
            let r = tn.dot(diff);
            // Huber weight at 6 mm.
            let wgt = if r.abs() < 0.006 {
                1.0
            } else {
                0.006 / r.abs()
            };
            let c = pm.cross(tn);
            let j = [c.x, c.y, c.z, tn.x, tn.y, tn.z];
            for (row, ar) in a.iter_mut().enumerate() {
                for (col, v) in ar.iter_mut().enumerate() {
                    *v += (wgt * j[row] * j[col]) as f64;
                }
                b[row] -= (wgt * j[row] * r) as f64;
            }
            n_in += 1;
            sq += (r * r) as f64;
        }
        inliers = n_in;
        if n_in < 200 {
            return IcpResult {
                pose: *init,
                inliers,
                rmse,
                ok: false,
            };
        }
        rmse = (sq / n_in as f64).sqrt() as f32;
        // Light Levenberg damping keeps a near-degenerate step small.
        let tr: f64 = (0..6).map(|i| a[i][i]).sum::<f64>() / 6.0;
        for (i, row) in a.iter_mut().enumerate() {
            row[i] += 1e-4 * tr;
        }
        let Some(x) = solve6(a, b) else {
            break;
        };
        let w = Vec3::new(x[0] as f32, x[1] as f32, x[2] as f32);
        let t = Vec3::new(x[3] as f32, x[4] as f32, x[5] as f32);
        let step = Pose::new(Mat3::exp(w), t);
        pose = step.compose(&pose);
        pose.r = pose.r.orthonormalized();
        if w.length() < 1e-5 && t.length() < 1e-5 {
            break;
        }
    }
    let (rot, trans) = pose.delta(init);
    // A huge jump from the prediction is a wrong basin, not a correction.
    let ok = inliers >= 300 && rmse < 0.012 && rot < 0.35 && trans < 0.15;
    IcpResult {
        pose,
        inliers,
        rmse,
        ok,
    }
}

/// Solve a 6×6 linear system by Gaussian elimination with partial pivoting.
#[allow(clippy::needless_range_loop)]
fn solve6(mut a: [[f64; 6]; 6], mut b: [f64; 6]) -> Option<[f64; 6]> {
    for col in 0..6 {
        let piv = (col..6).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[piv][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for row in col + 1..6 {
            let f = a[row][col] / a[col][col];
            for c in col..6 {
                a[row][c] -= f * a[col][c];
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = [0.0; 6];
    for row in (0..6).rev() {
        let mut s = b[row];
        for c in row + 1..6 {
            s -= a[row][c] * x[c];
        }
        x[row] = s / a[row][row];
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::volume::Volume;

    /// Depth of a lumpy, asymmetric test object — a body with a box and a
    /// knob off-centre, like a torso with an arm and a head. (A ball centred
    /// on the origin would leave rotation about the origin unpinned.)
    fn scene_sdf(p: Vec3) -> f32 {
        {
            let e = p - Vec3::new(-0.04, 0.0, -0.03);
            let s = Vec3::new(e.x / 0.2, e.y / 0.26, e.z / 0.15).length() * 0.15 - 0.15;
            let q = (p - Vec3::new(0.12, 0.12, 0.1)).abs() - Vec3::new(0.08, 0.05, 0.06);
            let b = q.max(Vec3::ZERO).length() + q.max_elem().min(0.0);
            let c = (p - Vec3::new(-0.15, -0.1, 0.12)).length() - 0.1;
            s.min(b).min(c)
        }
    }

    fn scene_depth(pose: &Pose, k: &Intrinsics) -> DepthMap {
        let sdf = scene_sdf;
        let mut d = DepthMap::new(k.width, k.height);
        let o = pose.position();
        for y in 0..k.height {
            for x in 0..k.width {
                let rc = k.ray(x as f32 + 0.5, y as f32 + 0.5);
                let dir = pose.rotate(rc);
                let mut t = 0.3;
                let mut hit = None;
                for _ in 0..120 {
                    let v = sdf(o + dir * t);
                    if v < 1e-4 {
                        hit = Some(t);
                        break;
                    }
                    t += v;
                    if t > 4.0 {
                        break;
                    }
                }
                d.set(x, y, hit.map(|t| t * rc.z).unwrap_or(4.0), 2);
            }
        }
        d
    }

    #[test]
    fn icp_recovers_a_perturbed_pose() {
        let k = Intrinsics::from_hfov(192, 256, 0.8);
        let mut vol = Volume::new(Vec3::splat(-0.45), Vec3::splat(0.45), 0.008, 0.025);
        for i in 0..10 {
            let a = (i as f32 / 10.0 - 0.5) * 1.4;
            let pose = Pose::look_at(Vec3::new(a.sin(), 0.3, a.cos()) * 0.75, Vec3::ZERO, Vec3::Y);
            vol.integrate(&scene_depth(&pose, &k), &k, &pose, &|_| true);
        }
        let truth = Pose::look_at(Vec3::new(0.11, 0.19, 0.74), Vec3::ZERO, Vec3::Y);
        let depth = scene_depth(&truth, &k);
        // The device says we are 3 cm and 3° off.
        let wrong = Pose::new(Mat3::rot_y(0.05), Vec3::new(0.02, -0.015, 0.015)).compose(&truth);
        let map = vol.raycast(&wrong, &k, 1);
        let r = align(&depth, &k, &map, &wrong, &wrong, &|_| true);
        let (rot, tr) = r.pose.delta(&truth);
        assert!(r.ok, "{r:?}");
        // Sub-voxel: well inside what fusion at 5 mm and texturing tolerate.
        assert!(
            rot < 0.006 && tr < 0.005,
            "residual error {rot} rad, {tr} m"
        );
    }

    #[test]
    fn icp_math_with_a_perfect_model() {
        let k = Intrinsics::from_hfov(192, 256, 0.8);
        let truth = Pose::look_at(Vec3::new(0.11, 0.19, 0.74), Vec3::ZERO, Vec3::Y);
        let wrong = Pose::new(Mat3::rot_y(0.05), Vec3::new(0.02, -0.015, 0.015)).compose(&truth);
        // Perfect model view from `wrong`.
        let dm = scene_depth(&wrong, &k);
        let mut pts = Vec::new();
        for y in 0..k.height {
            for x in 0..k.width {
                let d = dm.at(x, y);
                if d < 3.0 {
                    let p = wrong.apply(k.unproject(x as f32 + 0.5, y as f32 + 0.5, d));
                    let e = 1e-4;
                    let n = Vec3::new(
                        scene_sdf(p + Vec3::X * e) - scene_sdf(p - Vec3::X * e),
                        scene_sdf(p + Vec3::Y * e) - scene_sdf(p - Vec3::Y * e),
                        scene_sdf(p + Vec3::Z * e) - scene_sdf(p - Vec3::Z * e),
                    )
                    .normalized();
                    pts.push(Some((p, n)));
                } else {
                    pts.push(None);
                }
            }
        }
        let map = RayMap {
            width: k.width,
            height: k.height,
            stride: 1,
            points: pts,
        };
        let depth = scene_depth(&truth, &k);
        let r = align(&depth, &k, &map, &wrong, &wrong, &|_| true);
        let (rot, tr) = r.pose.delta(&truth);
        assert!(
            rot < 0.002 && tr < 0.0015,
            "perfect-model residual {rot} rad, {tr} m ({r:?})"
        );
    }
}
