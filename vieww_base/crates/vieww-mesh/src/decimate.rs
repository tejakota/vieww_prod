//! Decimation by quadric error metrics — Garland & Heckbert, "Surface
//! Simplification Using Quadric Error Metrics" (1997); Blender's *Decimate
//! (Collapse)*, the step that turns a sculpt into a game mesh.
//!
//! Every vertex carries a quadric: the sum of squared distances to the
//! planes of its faces (area-weighted). Collapsing an edge merges two
//! quadrics, and the merged vertex goes where their sum is smallest — so
//! flat regions lose triangles first while creases, folds and silhouettes
//! keep theirs. Edges are collapsed cheapest-first from a priority queue
//! until the target triangle count is reached.
//!
//! A collapse is refused when it would
//! * break the surface's manifoldness (the *link condition*: the edge's
//!   endpoints may share only the two vertices opposite it), or
//! * flip or crush a neighbouring triangle (its normal turning by more than
//!   ~78°, or its area collapsing to nothing).
//!
//! Open borders are kept exactly: vertices on an edge with a single face
//! never move, so a cut or an opening keeps its outline.
//!
//! The input is welded first; the output has fresh smooth normals and no
//! UVs (decimate before unwrapping, as with remeshing).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::geom::{add, cross, dot, len, norm, scale, sub, weld, V3};
use crate::Mesh;

#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]); // a² ab ac ad b² bc bd c² cd d²

impl Quadric {
    fn plane(n: V3, d: f32, w: f64) -> Self {
        let (a, b, c, d) = (
            f64::from(n[0]),
            f64::from(n[1]),
            f64::from(n[2]),
            f64::from(d),
        );
        Self(
            [
                a * a,
                a * b,
                a * c,
                a * d,
                b * b,
                b * c,
                b * d,
                c * c,
                c * d,
                d * d,
            ]
            .map(|v| v * w),
        )
    }
    fn add(&mut self, o: &Self) {
        for i in 0..10 {
            self.0[i] += o.0[i];
        }
    }
    fn sum(a: &Self, b: &Self) -> Self {
        let mut q = *a;
        q.add(b);
        q
    }
    fn error(&self, p: V3) -> f64 {
        let q = &self.0;
        let (x, y, z) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
        q[0] * x * x
            + 2.0 * q[1] * x * y
            + 2.0 * q[2] * x * z
            + 2.0 * q[3] * x
            + q[4] * y * y
            + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y
            + q[7] * z * z
            + 2.0 * q[8] * z
            + q[9]
    }
    /// The minimiser, when the 3×3 system is well conditioned.
    fn optimum(&self) -> Option<V3> {
        let q = &self.0;
        let m = [[q[0], q[1], q[2]], [q[1], q[4], q[5]], [q[2], q[5], q[7]]];
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        let tr = m[0][0] + m[1][1] + m[2][2];
        if det.abs() < 1e-9 * tr.powi(3).max(1e-30) {
            return None;
        }
        let b = [-q[3], -q[6], -q[8]];
        let solve = |col: usize| {
            let mut mm = m;
            for r in 0..3 {
                mm[r][col] = b[r];
            }
            mm[0][0] * (mm[1][1] * mm[2][2] - mm[1][2] * mm[2][1])
                - mm[0][1] * (mm[1][0] * mm[2][2] - mm[1][2] * mm[2][0])
                + mm[0][2] * (mm[1][0] * mm[2][1] - mm[1][1] * mm[2][0])
        };
        #[allow(clippy::cast_possible_truncation)]
        Some([
            (solve(0) / det) as f32,
            (solve(1) / det) as f32,
            (solve(2) / det) as f32,
        ])
    }
}

#[derive(PartialEq)]
struct Entry {
    cost: f64,
    a: u32,
    b: u32,
    stamp: (u32, u32),
    target: V3,
}
impl Eq for Entry {}
impl Ord for Entry {
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost.total_cmp(&self.cost)
    }
}
impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Simplify `mesh` to about `target_triangles` triangles.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn decimate(mesh: &Mesh, target_triangles: usize) -> Mesh {
    let w = weld(mesh, 0.0);
    let mut pos = w.positions;
    let nv = pos.len();
    let mut faces: Vec<[u32; 3]> = w
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
        .copied()
        .collect();
    let mut alive_f = vec![true; faces.len()];
    let mut vf: Vec<Vec<u32>> = vec![Vec::new(); nv];
    for (f, t) in faces.iter().enumerate() {
        for &v in t {
            #[allow(clippy::cast_possible_truncation)]
            vf[v as usize].push(f as u32);
        }
    }
    let mut q = vec![Quadric::default(); nv];
    for t in &faces {
        let p = t.map(|i| pos[i as usize]);
        let c = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let area = f64::from(len(c)) * 0.5;
        let n = norm(c);
        let fq = Quadric::plane(n, -dot(n, p[0]), area.max(1e-12));
        for &v in t {
            q[v as usize].add(&fq);
        }
    }
    let mut version = vec![0u32; nv];
    let mut alive_v = vec![true; nv];
    // Vertices on an open border (an edge with one face) never move: a
    // collapse there would drag the border across the surface and open a
    // slit. Closed meshes have none.
    let mut on_border = vec![false; nv];
    {
        let mut edge_count: std::collections::HashMap<(u32, u32), u32> =
            std::collections::HashMap::new();
        for t in &faces {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                *edge_count.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        for ((a, b), c) in edge_count {
            if c == 1 {
                on_border[a as usize] = true;
                on_border[b as usize] = true;
            }
        }
    }
    let neighbors = |v: usize, faces: &[[u32; 3]], vf: &[Vec<u32>], alive_f: &[bool]| -> Vec<u32> {
        let mut n: Vec<u32> = vf[v]
            .iter()
            .filter(|f| alive_f[**f as usize])
            .flat_map(|f| faces[*f as usize])
            .filter(|x| *x as usize != v)
            .collect();
        n.sort_unstable();
        n.dedup();
        n
    };
    let plan = |a: u32, b: u32, q: &[Quadric], pos: &[V3], version: &[u32]| -> Entry {
        let s = Quadric::sum(&q[a as usize], &q[b as usize]);
        let mid = scale(add(pos[a as usize], pos[b as usize]), 0.5);
        let mut best = (s.error(mid), mid);
        let mut cands = vec![pos[a as usize], pos[b as usize]];
        if let Some(o) = s.optimum() {
            // Stay near the edge: an optimum far away is a near-singular solve.
            let el = len(sub(pos[a as usize], pos[b as usize]));
            if len(sub(o, mid)) < 2.0 * el {
                cands.push(o);
            }
        }
        for c in cands {
            let e = s.error(c);
            if e < best.0 {
                best = (e, c);
            }
        }
        Entry {
            cost: best.0,
            a,
            b,
            stamp: (version[a as usize], version[b as usize]),
            target: best.1,
        }
    };
    let mut heap = BinaryHeap::new();
    for v in 0..nv {
        for n in neighbors(v, &faces, &vf, &alive_f) {
            #[allow(clippy::cast_possible_truncation)]
            if (v as u32) < n {
                heap.push(plan(v as u32, n, &q, &pos, &version));
            }
        }
    }
    let mut live = faces.len();
    while live > target_triangles {
        let Some(e) = heap.pop() else { break };
        let (a, b) = (e.a as usize, e.b as usize);
        if !alive_v[a]
            || !alive_v[b]
            || e.stamp != (version[a], version[b])
            || on_border[a]
            || on_border[b]
        {
            continue;
        }
        // Link condition.
        let na = neighbors(a, &faces, &vf, &alive_f);
        let nb = neighbors(b, &faces, &vf, &alive_f);
        if na.binary_search(&e.b).is_err() {
            continue;
        }
        let shared = na.iter().filter(|x| nb.binary_search(x).is_ok()).count();
        let edge_faces = vf[a]
            .iter()
            .filter(|f| alive_f[**f as usize] && faces[**f as usize].contains(&e.b))
            .count();
        if shared != edge_faces || edge_faces != 2 {
            continue;
        }
        // Flip / crush test on every face that survives the collapse.
        let ok = [a, b].iter().all(|&v| {
            vf[v].iter().all(|&f| {
                if !alive_f[f as usize] {
                    return true;
                }
                let t = faces[f as usize];
                if t.contains(&e.a) && t.contains(&e.b) {
                    return true;
                }
                let old = t.map(|i| pos[i as usize]);
                let new = t.map(|i| {
                    if i as usize == a || i as usize == b {
                        e.target
                    } else {
                        pos[i as usize]
                    }
                });
                let n0 = cross(sub(old[1], old[0]), sub(old[2], old[0]));
                let n1 = cross(sub(new[1], new[0]), sub(new[2], new[0]));
                let l1 = len(n1);
                l1 > 1e-14 && dot(norm(n0), scale(n1, 1.0 / l1)) > 0.2
            })
        });
        if !ok {
            continue;
        }
        // Collapse b into a.
        pos[a] = e.target;
        let qb = q[b];
        q[a].add(&qb);
        alive_v[b] = false;
        let moved = std::mem::take(&mut vf[b]);
        for f in moved {
            let fi = f as usize;
            if !alive_f[fi] {
                continue;
            }
            if faces[fi].contains(&e.a) {
                alive_f[fi] = false;
                live -= 1;
                continue;
            }
            for c in &mut faces[fi] {
                if *c == e.b {
                    *c = e.a;
                }
            }
            vf[a].push(f);
        }
        vf[a].retain(|f| alive_f[*f as usize]);
        version[a] += 1;
        for n in neighbors(a, &faces, &vf, &alive_f) {
            heap.push(plan(e.a.min(n), e.a.max(n), &q, &pos, &version));
        }
    }

    // Compact.
    let mut remap = vec![u32::MAX; nv];
    let mut out = Mesh::default();
    for (f, t) in faces.iter().enumerate() {
        if !alive_f[f] {
            continue;
        }
        for &v in t {
            if remap[v as usize] == u32::MAX {
                #[allow(clippy::cast_possible_truncation)]
                {
                    remap[v as usize] = out.positions.len() as u32;
                }
                out.positions.push(pos[v as usize]);
            }
            out.indices.push(remap[v as usize]);
        }
    }
    out.compute_normals();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Bvh;
    use crate::implicit::{polygonize, Sdf};

    #[test]
    fn decimation_keeps_the_shape() {
        let shape = Sdf::SmoothUnion(
            vec![
                Sdf::Box {
                    center: [0.0; 3],
                    half: [0.6, 0.3, 0.3],
                    round: 0.05,
                },
                Sdf::Sphere {
                    center: [0.0, 0.4, 0.0],
                    radius: 0.3,
                },
            ],
            0.05,
        );
        let hi = polygonize(&shape, [-0.8, -0.5, -0.5], [0.8, 0.8, 0.5], 80, 0.0, false);
        let target = hi.triangles() / 10;
        let lo = decimate(&hi, target);
        assert!(
            lo.triangles() <= target + 2 && lo.triangles() > target / 2,
            "{} tris",
            lo.triangles()
        );
        // Every low vertex lies on the original surface.
        let bvh = Bvh::new(&hi.positions, &hi.indices);
        let worst = lo
            .positions
            .iter()
            .map(|p| bvh.nearest(*p, 1.0).map_or(1.0, |n| n.3))
            .fold(0.0f32, f32::max);
        assert!(worst < 0.01, "max deviation {worst}");
        // Still closed: every edge has exactly two faces.
        let mut edges = std::collections::HashMap::new();
        for t in lo.indices.as_chunks::<3>().0 {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        assert!(edges.values().all(|c| *c == 2), "manifold and closed");
    }

    #[test]
    fn open_borders_keep_their_outline() {
        // A capsule cut open at the bottom by the sampling box.
        let tube = Sdf::Capsule {
            a: [0.0, -1.0, 0.0],
            b: [0.0, 0.6, 0.0],
            radius: 0.25,
        };
        let hi = polygonize(&tube, [-0.4, -0.3, -0.4], [0.4, 1.0, 0.4], 70, 0.0, false);
        let border = |m: &Mesh| -> Vec<[f32; 3]> {
            let mut edges = std::collections::HashMap::new();
            for t in m.indices.as_chunks::<3>().0 {
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                }
            }
            edges
                .iter()
                .filter(|(_, c)| **c == 1)
                .flat_map(|((a, b), _)| [m.positions[*a as usize], m.positions[*b as usize]])
                .collect()
        };
        let before = border(&hi);
        assert!(!before.is_empty(), "the test mesh is open");
        let lo = decimate(&hi, hi.triangles() / 8);
        let after = border(&lo);
        let top = before.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert!(
            after.iter().all(|p| p[1] <= top + 1e-5),
            "the opening did not creep up the side"
        );
        assert_eq!(after.len(), before.len(), "every border edge survives");
    }
}
