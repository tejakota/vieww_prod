//! Rigging — a [`Skeleton`] of bones, automatic skin weights, and the
//! linear-blend skinning that deforms a mesh by them.
//!
//! # Automatic weights
//!
//! [`auto_weights`] is the *bone heat* method of Baran & Popović
//! ("Automatic Rigging and Animation of 3D Characters", 2007) — the same
//! idea behind Blender's *With Automatic Weights*. Each bone is treated as
//! a heat source; its weight on the surface is the equilibrium temperature
//! when the surface conducts heat and every vertex is also tied to its
//! nearest *visible* bone (the segment to it does not leave the body):
//!
//! ```text
//! (L + A·H) wⱼ = A·H·pⱼ
//! ```
//!
//! `L` is the cotangent Laplacian (heat flow along the surface), `A` the
//! vertex areas, `H` a diagonal of `1/d²` (pull toward the nearest visible
//! bone at distance `d`), and `pⱼ` is 1 where bone `j` is that bone. Heat
//! spreads smoothly across joints — an elbow gets a soft blend of upper
//! and lower arm — yet cannot jump through the air from a hand to a hip,
//! because the pull term only ties a vertex to bones it can see. One
//! sparse solve per bone (conjugate gradients); weights are then cut to
//! the four largest per vertex and renormalised, as glTF requires.
//!
//! # Conventions
//!
//! Bones are given in world space at the rest pose (`head` → `tail`).
//! Joints rest with **identity rotation**: a joint's local translation is
//! its head minus its parent's head, and its inverse bind matrix is a
//! plain translation by `−head`. Animation rotates joints in that
//! world-aligned frame. Every glTF consumer accepts this; it keeps the
//! maths of authoring poses in code obvious.

use crate::geom::{
    add, closest_on_segment, conjugate_gradient, dist, scale, sub, weld, Bvh, Sparse, V3,
};
use crate::Mesh;

/// One bone.
#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    /// Rest-pose start (the joint), world space.
    pub head: [f32; 3],
    /// Rest-pose end, world space.
    pub tail: [f32; 3],
    /// Whether the bone deforms the mesh (helpers and roots usually do not).
    pub deform: bool,
}

/// A hierarchy of bones; parents come before children.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
}

impl Skeleton {
    /// Add a bone and return its index.
    ///
    /// # Panics
    /// If `parent` names a bone that does not exist yet.
    pub fn add(
        &mut self,
        name: &str,
        parent: Option<usize>,
        head: [f32; 3],
        tail: [f32; 3],
    ) -> usize {
        if let Some(p) = parent {
            assert!(p < self.bones.len(), "parents come before children");
        }
        self.bones.push(Bone {
            name: name.to_string(),
            parent,
            head,
            tail,
            deform: true,
        });
        self.bones.len() - 1
    }

    /// The index of the bone called `name`.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }

    /// Rest-pose local translation of each joint (head relative to its
    /// parent's head).
    #[must_use]
    pub fn rest_translations(&self) -> Vec<[f32; 3]> {
        self.bones
            .iter()
            .map(|b| match b.parent {
                Some(p) => sub(b.head, self.bones[p].head),
                None => b.head,
            })
            .collect()
    }

    /// Column-major inverse bind matrices (translation by `−head`).
    #[must_use]
    pub fn inverse_bind(&self) -> Vec<[f32; 16]> {
        self.bones
            .iter()
            .map(|b| {
                let mut m = [0.0; 16];
                m[0] = 1.0;
                m[5] = 1.0;
                m[10] = 1.0;
                m[15] = 1.0;
                m[12] = -b.head[0];
                m[13] = -b.head[1];
                m[14] = -b.head[2];
                m
            })
            .collect()
    }

    /// World transforms (rotation quaternion `[x,y,z,w]`, translation) of
    /// every joint for a pose: per-joint local rotations, and a translation
    /// added to the root(s).
    #[must_use]
    pub fn world_pose(
        &self,
        local_rot: &[[f32; 4]],
        root_offset: [f32; 3],
    ) -> Vec<([f32; 4], [f32; 3])> {
        let rest = self.rest_translations();
        let mut out: Vec<([f32; 4], [f32; 3])> = Vec::with_capacity(self.bones.len());
        for (i, b) in self.bones.iter().enumerate() {
            let r = local_rot.get(i).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
            match b.parent {
                None => out.push((r, add(rest[i], root_offset))),
                Some(p) => {
                    let (pr, pt) = out[p];
                    out.push((qmul(pr, r), add(pt, qrot(pr, rest[i]))));
                }
            }
        }
        out
    }
}

/// Quaternion product `a·b`.
#[must_use]
pub fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// Rotate `v` by unit quaternion `q`.
#[must_use]
pub fn qrot(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let u = [q[0], q[1], q[2]];
    let s = q[3];
    let uv = crate::geom::cross(u, v);
    let uuv = crate::geom::cross(u, uv);
    add(v, scale(add(scale(uv, s), uuv), 2.0))
}

/// Axis–angle (radians) to a unit quaternion.
#[must_use]
pub fn quat_axis_angle(axis: [f32; 3], angle: f32) -> [f32; 4] {
    let a = crate::geom::norm(axis);
    let (s, c) = (angle * 0.5).sin_cos();
    [a[0] * s, a[1] * s, a[2] * s, c]
}

/// Per-vertex skinning: up to four joints and weights summing to one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkinWeights {
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
}

/// Bone-heat automatic weights for every vertex of `mesh`.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn auto_weights(mesh: &Mesh, skeleton: &Skeleton) -> SkinWeights {
    let w = weld(mesh, 0.0);
    let ps = &w.positions;
    let n = ps.len();
    let bones: Vec<usize> = (0..skeleton.bones.len())
        .filter(|&b| skeleton.bones[b].deform)
        .collect();
    if bones.is_empty() || n == 0 {
        return SkinWeights {
            joints: vec![[0; 4]; mesh.positions.len()],
            weights: vec![[1.0, 0.0, 0.0, 0.0]; mesh.positions.len()],
        };
    }
    let (lap, area) = crate::geom::cotan_laplacian(ps, &w.indices);
    let bvh = Bvh::new(ps, &w.indices);

    // Nearest visible bone per vertex (ties within 0.1% shared).
    let mut h = vec![0.0f64; n];
    let mut p_of: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    for i in 0..n {
        let mut cands: Vec<(f32, usize, V3)> = bones
            .iter()
            .enumerate()
            .map(|(k, &b)| {
                let bb = &skeleton.bones[b];
                let (q, _) = closest_on_segment(ps[i], bb.head, bb.tail);
                (dist(ps[i], q), k, q)
            })
            .collect();
        cands.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut chosen: Vec<(usize, f32)> = Vec::new();
        for &(d, k, q) in &cands {
            if chosen.first().is_some_and(|&(_, d0)| d > d0 * 1.001) {
                break;
            }
            if !bvh.occluded(ps[i], q, 1e-3) {
                chosen.push((k, d));
            }
        }
        if let Some(&(_, d)) = chosen.first() {
            let d = f64::from(d.max(1e-4));
            h[i] = 1.0 / (d * d);
            #[allow(clippy::cast_precision_loss)]
            let share = 1.0 / chosen.len() as f64;
            p_of[i] = chosen.iter().map(|&(k, _)| (k, share)).collect();
        } else {
            // No bone visible (a fold, an ear): a weak tie to the nearest
            // keeps the system well posed; heat from neighbours dominates.
            let (d, k, _) = cands[0];
            let d = f64::from(d.max(1e-4));
            h[i] = 0.01 / (d * d);
            p_of[i] = vec![(k, 1.0)];
        }
    }

    // M = L + A·H (SPD); one right-hand side per bone.
    let mut trip: Vec<(u32, u32, f64)> = Vec::new();
    for r in 0..n {
        for k in lap.row_start[r]..lap.row_start[r + 1] {
            #[allow(clippy::cast_possible_truncation)]
            trip.push((r as u32, lap.cols[k], lap.vals[k]));
        }
        #[allow(clippy::cast_possible_truncation)]
        trip.push((r as u32, r as u32, area[r].max(1e-12) * h[r]));
    }
    let m = Sparse::from_triplets(n, trip);
    let diag = m.diagonal();
    let mut weights: Vec<Vec<f32>> = vec![vec![0.0; bones.len()]; n];
    #[expect(
        clippy::needless_range_loop,
        reason = "bone `k` is both a weight column and the filter on each vertex's list"
    )]
    for k in 0..bones.len() {
        let b: Vec<f64> = (0..n)
            .map(|i| {
                let p: f64 = p_of[i]
                    .iter()
                    .filter(|(kk, _)| *kk == k)
                    .map(|(_, s)| *s)
                    .sum();
                area[i].max(1e-12) * h[i] * p
            })
            .collect();
        if b.iter().all(|v| *v == 0.0) {
            continue;
        }
        let mut x: Vec<f64> = (0..n)
            .map(|i| {
                p_of[i]
                    .iter()
                    .filter(|(kk, _)| *kk == k)
                    .map(|(_, s)| *s)
                    .sum()
            })
            .collect();
        conjugate_gradient(&|v, o| m.mul(v, o), &diag, &b, &mut x, 1e-6, 3000);
        for i in 0..n {
            #[allow(clippy::cast_possible_truncation)]
            {
                weights[i][k] = (x[i] as f32).max(0.0);
            }
        }
    }

    // Top four, drop slivers, normalise; map back to the source layout.
    let per_welded: Vec<([u16; 4], [f32; 4])> = weights
        .iter()
        .enumerate()
        .map(|(i, ws)| {
            let mut order: Vec<usize> = (0..ws.len()).collect();
            order.sort_by(|a, b| ws[*b].total_cmp(&ws[*a]));
            let mut j = [0u16; 4];
            let mut v = [0.0f32; 4];
            for s in 0..4.min(order.len()) {
                let k = order[s];
                #[allow(clippy::cast_possible_truncation)]
                {
                    j[s] = bones[k] as u16;
                }
                v[s] = ws[k];
            }
            let top = v[0].max(1e-12);
            #[expect(
                clippy::needless_range_loop,
                reason = "slot 0 is read as the scale for the others"
            )]
            for s in 1..4 {
                if v[s] < 0.02 * top.max(0.05) {
                    v[s] = 0.0;
                }
            }
            let sum: f32 = v.iter().sum();
            if sum <= 1e-12 {
                #[allow(clippy::cast_possible_truncation)]
                let k = bones[p_of[i][0].0] as u16;
                return ([k, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]);
            }
            (j, v.map(|x| x / sum))
        })
        .collect();
    SkinWeights {
        joints: w.remap.iter().map(|&i| per_welded[i as usize].0).collect(),
        weights: w.remap.iter().map(|&i| per_welded[i as usize].1).collect(),
    }
}

/// Linear-blend skin `mesh` into a pose given by [`Skeleton::world_pose`].
#[must_use]
pub fn deform(
    mesh: &Mesh,
    skin: &SkinWeights,
    skeleton: &Skeleton,
    pose: &[([f32; 4], [f32; 3])],
) -> Vec<[f32; 3]> {
    mesh.positions
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut out = [0.0; 3];
            for s in 0..4 {
                let wgt = skin.weights[i][s];
                if wgt == 0.0 {
                    continue;
                }
                let j = skin.joints[i][s] as usize;
                let local = sub(*p, skeleton.bones[j].head);
                let (r, t) = pose[j];
                out = add(out, scale(add(qrot(r, local), t), wgt));
            }
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::implicit::{polygonize, Sdf};

    /// A bent "arm": a capsule along +X with three bones.
    fn arm() -> (Mesh, Skeleton) {
        let m = polygonize(
            &Sdf::Capsule {
                a: [0.0, 0.0, 0.0],
                b: [2.0, 0.0, 0.0],
                radius: 0.2,
            },
            [-0.3, -0.3, -0.3],
            [2.3, 0.3, 0.3],
            80,
            0.0,
            false,
        );
        let mut s = Skeleton::default();
        let up = s.add("upper", None, [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        let lo = s.add("lower", Some(up), [1.0, 0.0, 0.0], [1.9, 0.0, 0.0]);
        s.add("hand", Some(lo), [1.9, 0.0, 0.0], [2.1, 0.0, 0.0]);
        (m, s)
    }

    #[test]
    fn heat_weights_are_partitions_and_blend_at_the_joint() {
        let (m, s) = arm();
        let w = auto_weights(&m, &s);
        assert_eq!(w.weights.len(), m.positions.len());
        for (i, ws) in w.weights.iter().enumerate() {
            let sum: f32 = ws.iter().sum();
            assert!((sum - 1.0).abs() < 1e-4, "vertex {i} sums to {sum}");
        }
        let weight_of = |i: usize, bone: u16| -> f32 {
            (0..4)
                .filter(|k| w.joints[i][*k] == bone)
                .map(|k| w.weights[i][k])
                .sum()
        };
        for (i, p) in m.positions.iter().enumerate() {
            if p[0] < 0.5 {
                assert!(weight_of(i, 0) > 0.9, "upper arm at x={}", p[0]);
            }
            if p[0] > 1.3 && p[0] < 1.55 {
                assert!(weight_of(i, 1) > 0.8, "forearm at x={}", p[0]);
            }
            if p[0] > 2.15 {
                assert!(weight_of(i, 2) > 0.75, "hand at x={}", p[0]);
            }
            if (p[0] - 1.0).abs() < 0.03 {
                let (a, b) = (weight_of(i, 0), weight_of(i, 1));
                assert!(a > 0.2 && b > 0.2, "elbow blends: {a} / {b}");
            }
        }
    }

    #[test]
    fn rest_pose_deforms_to_itself_and_bending_moves_the_forearm() {
        let (m, s) = arm();
        let w = auto_weights(&m, &s);
        let rest = s.world_pose(&[], [0.0; 3]);
        let same = deform(&m, &w, &s, &rest);
        for (a, b) in same.iter().zip(&m.positions) {
            assert!(dist(*a, *b) < 1e-5);
        }
        let mut rot = vec![[0.0, 0.0, 0.0, 1.0]; 3];
        rot[1] = quat_axis_angle([0.0, 0.0, 1.0], std::f32::consts::FRAC_PI_2);
        let bent = deform(&m, &w, &s, &s.world_pose(&rot, [0.0; 3]));
        // The tip (x≈2.2) swings up to y≈1.2 around the elbow at x=1.
        let tip = (0..m.positions.len())
            .max_by(|a, b| m.positions[*a][0].total_cmp(&m.positions[*b][0]))
            .unwrap_or(0);
        assert!(
            (bent[tip][1] - 1.2).abs() < 0.08 && (bent[tip][0] - 1.0).abs() < 0.1,
            "{:?}",
            bent[tip]
        );
    }
}
