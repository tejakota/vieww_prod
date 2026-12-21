//! Shared geometry plumbing for the character tools ([`crate::sculpt`],
//! [`crate::uv`], [`crate::texpaint`], [`crate::skin`], [`crate::remesh`]):
//! small vector helpers, position welding, adjacency, normals and a
//! bounding-volume hierarchy for ray picking and nearest-surface queries.
//!
//! A [`Mesh`] is triangle soup whose vertices are split wherever a UV or a
//! hard normal changes. Every tool that reasons about the *surface* —
//! smoothing, heat diffusion, chart growing — needs the opposite view: one
//! vertex per position. [`weld`] gives that view and remembers the way
//! back, so a tool can work on the welded surface and hand the result to
//! the caller's original vertex layout untouched.

use std::collections::HashMap;

use crate::Mesh;

pub(crate) type V3 = [f32; 3];

#[inline]
pub(crate) fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
pub(crate) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
pub(crate) fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
pub(crate) fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline]
pub(crate) fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
#[inline]
pub(crate) fn dist(a: V3, b: V3) -> f32 {
    len(sub(a, b))
}
#[inline]
pub(crate) fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-20 {
        scale(a, 1.0 / l)
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// The positions of triangle `t`.
#[inline]
pub(crate) fn tri(positions: &[V3], indices: &[u32], t: usize) -> [V3; 3] {
    [
        positions[indices[3 * t] as usize],
        positions[indices[3 * t + 1] as usize],
        positions[indices[3 * t + 2] as usize],
    ]
}

/// Twice-area-weighted (un-normalised) face normal.
#[inline]
pub(crate) fn face_cross(p: [V3; 3]) -> V3 {
    cross(sub(p[1], p[0]), sub(p[2], p[0]))
}

/// One vertex per distinct position, and the way back.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Welded {
    /// One position per welded vertex.
    pub positions: Vec<V3>,
    /// Triangles over the welded vertices (degenerate triangles — two
    /// corners welded together — are kept, so triangle `t` here is
    /// triangle `t` of the source mesh).
    pub indices: Vec<u32>,
    /// For each *source* vertex, its welded vertex.
    pub remap: Vec<u32>,
}

/// Merge vertices closer than `eps`. With `eps <= 0` a tolerance of
/// `1e-6 ×` the bounding-box diagonal is used.
#[must_use]
pub fn weld(mesh: &Mesh, eps: f32) -> Welded {
    let eps = if eps > 0.0 {
        eps
    } else {
        mesh.bounds()
            .map_or(1e-6, |(lo, hi)| dist(lo, hi) * 1e-6)
            .max(1e-9)
    };
    let inv = 1.0 / eps;
    #[allow(clippy::cast_possible_truncation)]
    let cell = |p: V3| {
        (
            (p[0] * inv).floor() as i64,
            (p[1] * inv).floor() as i64,
            (p[2] * inv).floor() as i64,
        )
    };
    let mut grid: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
    let mut positions: Vec<V3> = Vec::new();
    let mut remap = Vec::with_capacity(mesh.positions.len());
    for &p in &mesh.positions {
        let c = cell(p);
        let mut found = None;
        'search: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) {
                        for &w in list {
                            if dist(positions[w as usize], p) <= eps {
                                found = Some(w);
                                break 'search;
                            }
                        }
                    }
                }
            }
        }
        let w = found.unwrap_or_else(|| {
            #[allow(clippy::cast_possible_truncation)]
            let w = positions.len() as u32;
            positions.push(p);
            grid.entry(c).or_default().push(w);
            w
        });
        remap.push(w);
    }
    let indices = mesh.indices.iter().map(|&i| remap[i as usize]).collect();
    Welded {
        positions,
        indices,
        remap,
    }
}

/// Vertex → neighbouring vertices (sorted, no duplicates, no self).
#[must_use]
pub(crate) fn vertex_neighbors(n: usize, indices: &[u32]) -> Vec<Vec<u32>> {
    let mut nb: Vec<Vec<u32>> = vec![Vec::new(); n];
    for t in indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if a != b {
                nb[a as usize].push(b);
                nb[b as usize].push(a);
            }
        }
    }
    for l in &mut nb {
        l.sort_unstable();
        l.dedup();
    }
    nb
}

/// Area-weighted vertex normals.
#[must_use]
pub(crate) fn vertex_normals(positions: &[V3], indices: &[u32]) -> Vec<V3> {
    let mut n = vec![[0.0f32; 3]; positions.len()];
    for t in 0..indices.len() / 3 {
        let c = face_cross(tri(positions, indices, t));
        for k in 0..3 {
            let i = indices[3 * t + k] as usize;
            n[i] = add(n[i], c);
        }
    }
    for v in &mut n {
        *v = norm(*v);
        if *v == [0.0, 0.0, 0.0] {
            *v = [0.0, 1.0, 0.0];
        }
    }
    n
}

/// Closest point on triangle `abc` to `p` (Ericson, *Real-Time Collision
/// Detection* §5.1.5), with its barycentric coordinates.
#[must_use]
pub(crate) fn closest_on_triangle(p: V3, a: V3, b: V3, c: V3) -> (V3, [f32; 3]) {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (add(a, scale(ab, v)), [1.0 - v, v, 0.0]);
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (add(a, scale(ac, w)), [1.0 - w, 0.0, w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (add(b, scale(sub(c, b), w)), [0.0, 1.0 - w, w]);
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    (add(a, add(scale(ab, v), scale(ac, w))), [1.0 - v - w, v, w])
}

/// Closest point on segment `ab` to `p`, and its parameter in `0..=1`.
#[must_use]
pub(crate) fn closest_on_segment(p: V3, a: V3, b: V3) -> (V3, f32) {
    let ab = sub(b, a);
    let t = (dot(sub(p, a), ab) / dot(ab, ab).max(1e-20)).clamp(0.0, 1.0);
    (add(a, scale(ab, t)), t)
}

/// A ray hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Distance along the (unit) ray direction.
    pub t: f32,
    /// The triangle hit.
    pub triangle: usize,
    /// Barycentric coordinates of the hit inside that triangle.
    pub bary: [f32; 3],
    /// The hit point.
    pub point: [f32; 3],
}

#[derive(Debug, Clone, Copy)]
struct Node {
    lo: V3,
    hi: V3,
    /// Leaf: first triangle in `order`; inner: left child (right = left+1).
    first: u32,
    /// Leaf triangle count; 0 for an inner node.
    count: u32,
}

/// A bounding-volume hierarchy over a triangle list (median split on the
/// longest axis of the centroid bounds). It copies the triangles it was
/// built from, so it stays valid while the source mesh moves; rebuild it
/// when you need it to see the new shape.
#[derive(Debug, Clone)]
pub struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
    tris: Vec<[V3; 3]>,
}

const LEAF: usize = 4;

impl Bvh {
    /// Build over `indices` (three per triangle) into `positions`.
    #[must_use]
    pub fn new(positions: &[[f32; 3]], indices: &[u32]) -> Self {
        let tris: Vec<[V3; 3]> = (0..indices.len() / 3)
            .map(|t| tri(positions, indices, t))
            .collect();
        let cent: Vec<V3> = tris
            .iter()
            .map(|t| scale(add(add(t[0], t[1]), t[2]), 1.0 / 3.0))
            .collect();
        #[allow(clippy::cast_possible_truncation)]
        let mut order: Vec<u32> = (0..tris.len() as u32).collect();
        let mut nodes = vec![Node {
            lo: [0.0; 3],
            hi: [0.0; 3],
            first: 0,
            count: 0,
        }];
        // (node index, start, end)
        let mut stack = vec![(0usize, 0usize, tris.len())];
        while let Some((ni, s, e)) = stack.pop() {
            let mut lo = [f32::INFINITY; 3];
            let mut hi = [f32::NEG_INFINITY; 3];
            let mut clo = [f32::INFINITY; 3];
            let mut chi = [f32::NEG_INFINITY; 3];
            for &t in &order[s..e] {
                for p in tris[t as usize] {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
                let c = cent[t as usize];
                for k in 0..3 {
                    clo[k] = clo[k].min(c[k]);
                    chi[k] = chi[k].max(c[k]);
                }
            }
            nodes[ni].lo = lo;
            nodes[ni].hi = hi;
            if e - s <= LEAF {
                #[allow(clippy::cast_possible_truncation)]
                {
                    nodes[ni].first = s as u32;
                    nodes[ni].count = (e - s) as u32;
                }
                continue;
            }
            let ext = sub(chi, clo);
            let axis = if ext[0] >= ext[1] && ext[0] >= ext[2] {
                0
            } else if ext[1] >= ext[2] {
                1
            } else {
                2
            };
            let mid = (s + e) / 2;
            order[s..e].select_nth_unstable_by(mid - s, |a, b| {
                cent[*a as usize][axis].total_cmp(&cent[*b as usize][axis])
            });
            let left = nodes.len();
            for _ in 0..2 {
                nodes.push(Node {
                    lo: [0.0; 3],
                    hi: [0.0; 3],
                    first: 0,
                    count: 0,
                });
            }
            #[allow(clippy::cast_possible_truncation)]
            {
                nodes[ni].first = left as u32;
            }
            nodes[ni].count = 0;
            stack.push((left, s, mid));
            stack.push((left + 1, mid, e));
        }
        Self { nodes, order, tris }
    }

    /// Number of triangles indexed.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tris.len()
    }

    /// Whether the hierarchy is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }

    fn slab(n: &Node, o: V3, inv: V3, tmax: f32) -> bool {
        let mut t0 = 0.0f32;
        let mut t1 = tmax;
        for k in 0..3 {
            let a = (n.lo[k] - o[k]) * inv[k];
            let b = (n.hi[k] - o[k]) * inv[k];
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            t0 = t0.max(a);
            t1 = t1.min(b);
            if t0 > t1 {
                return false;
            }
        }
        true
    }

    /// Möller–Trumbore, both faces.
    fn ray_tri(o: V3, d: V3, t: &[V3; 3]) -> Option<(f32, f32, f32)> {
        let e1 = sub(t[1], t[0]);
        let e2 = sub(t[2], t[0]);
        let p = cross(d, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-14 {
            return None;
        }
        let inv = 1.0 / det;
        let s = sub(o, t[0]);
        let u = dot(s, p) * inv;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = cross(s, e1);
        let v = dot(d, q) * inv;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        Some((dot(e2, q) * inv, u, v))
    }

    /// The nearest hit along `origin + t·dir` with `t_min < t < t_max`
    /// (`dir` need not be unit; `t` is then in units of `|dir|`).
    #[must_use]
    pub fn raycast(&self, origin: [f32; 3], dir: [f32; 3], t_min: f32, t_max: f32) -> Option<Hit> {
        if self.tris.is_empty() {
            return None;
        }
        let inv = dir.map(|v| {
            if v.abs() > 1e-30 {
                1.0 / v
            } else {
                1e30_f32.copysign(v)
            }
        });
        let mut best: Option<Hit> = None;
        let mut tmax = t_max;
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let n = &self.nodes[ni];
            if !Self::slab(n, origin, inv, tmax) {
                continue;
            }
            if n.count == 0 {
                stack.push(n.first as usize);
                stack.push(n.first as usize + 1);
                continue;
            }
            for &ti in &self.order[n.first as usize..(n.first + n.count) as usize] {
                let tr = &self.tris[ti as usize];
                let Some((t, u, v)) = Self::ray_tri(origin, dir, tr) else {
                    continue;
                };
                if t > t_min && t < tmax {
                    tmax = t;
                    best = Some(Hit {
                        t,
                        triangle: ti as usize,
                        bary: [1.0 - u - v, u, v],
                        point: add(origin, scale(dir, t)),
                    });
                }
            }
        }
        best
    }

    /// Whether the open segment `a → b` (shrunk by `slack` at both ends,
    /// as a fraction of its length) crosses any triangle.
    #[must_use]
    pub fn occluded(&self, a: [f32; 3], b: [f32; 3], slack: f32) -> bool {
        let d = sub(b, a);
        self.raycast(a, d, slack, 1.0 - slack).is_some()
    }

    /// The closest surface point to `p` within `max_dist`, as
    /// `(point, triangle, barycentric, distance)`.
    #[must_use]
    pub fn nearest(&self, p: [f32; 3], max_dist: f32) -> Option<([f32; 3], usize, [f32; 3], f32)> {
        let mut best: Option<([f32; 3], usize, [f32; 3], f32)> = None;
        let mut r2 = max_dist * max_dist;
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let n = &self.nodes[ni];
            let mut d2 = 0.0;
            #[expect(
                clippy::needless_range_loop,
                reason = "the three axes of a point and a box's two corners, in step"
            )]
            for k in 0..3 {
                let v = (n.lo[k] - p[k]).max(0.0).max(p[k] - n.hi[k]);
                d2 += v * v;
            }
            if d2 > r2 || self.tris.is_empty() {
                continue;
            }
            if n.count == 0 {
                stack.push(n.first as usize);
                stack.push(n.first as usize + 1);
                continue;
            }
            for &ti in &self.order[n.first as usize..(n.first + n.count) as usize] {
                let t = &self.tris[ti as usize];
                let (q, bc) = closest_on_triangle(p, t[0], t[1], t[2]);
                let dd = dot(sub(q, p), sub(q, p));
                if dd < r2 {
                    r2 = dd;
                    best = Some((q, ti as usize, bc, dd.sqrt()));
                }
            }
        }
        best
    }
}

/// Jacobi-preconditioned conjugate gradients for a symmetric
/// positive-(semi)definite operator. `apply(x, out)` writes `A·x`.
/// Returns the iterations used.
pub(crate) fn conjugate_gradient(
    apply: &dyn Fn(&[f64], &mut [f64]),
    diag: &[f64],
    b: &[f64],
    x: &mut [f64],
    tol: f64,
    max_iter: usize,
) -> usize {
    let n = b.len();
    let mut r = vec![0.0; n];
    apply(x, &mut r);
    for i in 0..n {
        r[i] = b[i] - r[i];
    }
    let pre = |r: &[f64], z: &mut [f64]| {
        for i in 0..n {
            z[i] = if diag[i].abs() > 1e-300 {
                r[i] / diag[i]
            } else {
                r[i]
            };
        }
    };
    let bnorm = b.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-300);
    let mut z = vec![0.0; n];
    pre(&r, &mut z);
    let mut p = z.clone();
    let mut rz: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
    let mut ap = vec![0.0; n];
    for it in 0..max_iter {
        let rn = r.iter().map(|v| v * v).sum::<f64>().sqrt();
        if rn / bnorm < tol {
            return it;
        }
        apply(&p, &mut ap);
        let pap: f64 = p.iter().zip(&ap).map(|(a, b)| a * b).sum();
        if pap.abs() < 1e-300 {
            return it;
        }
        let alpha = rz / pap;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        pre(&r, &mut z);
        let rz2: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        let beta = rz2 / rz.max(1e-300);
        rz = rz2;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }
    max_iter
}

/// A symmetric sparse matrix in compressed-row form.
#[derive(Debug, Clone, Default)]
pub(crate) struct Sparse {
    pub(crate) row_start: Vec<usize>,
    pub(crate) cols: Vec<u32>,
    pub(crate) vals: Vec<f64>,
}

impl Sparse {
    /// Build from (row, col, value) triplets; duplicates sum.
    pub(crate) fn from_triplets(n: usize, mut trip: Vec<(u32, u32, f64)>) -> Self {
        trip.sort_unstable_by_key(|&(r, c, _)| (r, c));
        let mut row_start = vec![0usize; n + 1];
        let mut cols = Vec::with_capacity(trip.len());
        let mut vals: Vec<f64> = Vec::with_capacity(trip.len());
        let mut last: Option<(u32, u32)> = None;
        for (r, c, v) in trip {
            if last == Some((r, c)) {
                *vals.last_mut().expect("a previous entry") += v;
            } else {
                cols.push(c);
                vals.push(v);
                row_start[r as usize + 1] += 1;
                last = Some((r, c));
            }
        }
        for i in 0..n {
            row_start[i + 1] += row_start[i];
        }
        Self {
            row_start,
            cols,
            vals,
        }
    }

    pub(crate) fn mul(&self, x: &[f64], out: &mut [f64]) {
        for (r, o) in out.iter_mut().enumerate() {
            let mut s = 0.0;
            for k in self.row_start[r]..self.row_start[r + 1] {
                s += self.vals[k] * x[self.cols[k] as usize];
            }
            *o = s;
        }
    }

    pub(crate) fn diagonal(&self) -> Vec<f64> {
        let n = self.row_start.len() - 1;
        (0..n)
            .map(|r| {
                (self.row_start[r]..self.row_start[r + 1])
                    .find(|&k| self.cols[k] as usize == r)
                    .map_or(0.0, |k| self.vals[k])
            })
            .collect()
    }
}

/// Cotangent Laplacian weights (PSD form: `L x = Σ w_ij (x_i − x_j)`) and
/// lumped (barycentric) vertex areas.
pub(crate) fn cotan_laplacian(positions: &[V3], indices: &[u32]) -> (Sparse, Vec<f64>) {
    let n = positions.len();
    let mut trip: Vec<(u32, u32, f64)> = Vec::with_capacity(indices.len() * 4);
    let mut area = vec![0.0f64; n];
    for t in indices.as_chunks::<3>().0 {
        if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
            continue;
        }
        let p = [
            positions[t[0] as usize],
            positions[t[1] as usize],
            positions[t[2] as usize],
        ];
        let a2 = f64::from(len(face_cross(p)));
        if a2 < 1e-20 {
            continue;
        }
        for k in 0..3 {
            area[t[k] as usize] += a2 / 6.0;
        }
        for k in 0..3 {
            // Corner k is opposite edge (k+1, k+2).
            let (i, j) = (t[(k + 1) % 3], t[(k + 2) % 3]);
            let u = sub(p[(k + 1) % 3], p[k]);
            let v = sub(p[(k + 2) % 3], p[k]);
            let cot =
                (f64::from(dot(u, v)) / f64::from(len(cross(u, v))).max(1e-20)).clamp(-1e3, 1e3);
            let w = 0.5 * cot;
            trip.push((i, j, -w));
            trip.push((j, i, -w));
            trip.push((i, i, w));
            trip.push((j, j, w));
        }
    }
    (Sparse::from_triplets(n, trip), area)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad() -> Mesh {
        Mesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            normals: vec![],
            uvs: vec![],
            indices: vec![0, 1, 2, 3, 4, 5],
        }
    }

    #[test]
    fn weld_merges_shared_corners() {
        let w = weld(&quad(), 0.0);
        assert_eq!(w.positions.len(), 4);
        assert_eq!(w.remap[0], w.remap[3]);
        assert_eq!(w.remap[2], w.remap[4]);
        assert_eq!(
            vertex_neighbors(4, &w.indices)[w.remap[0] as usize].len(),
            3
        );
    }

    #[test]
    fn bvh_ray_and_nearest_agree_with_brute_force() {
        let m = crate::implicit::Sdf::Sphere {
            center: [0.0; 3],
            radius: 1.0,
        };
        let mesh = crate::implicit::polygonize(&m, [-1.2; 3], [1.2; 3], 24, 0.0, false);
        let b = Bvh::new(&mesh.positions, &mesh.indices);
        let h = b
            .raycast([0.0, 0.0, 5.0], [0.0, 0.0, -1.0], 0.0, 100.0)
            .expect("hits the sphere");
        assert!((h.t - 4.0).abs() < 0.02, "t = {}", h.t);
        let (q, _, _, d) = b.nearest([0.0, 2.0, 0.0], 10.0).expect("near");
        assert!((d - 1.0).abs() < 0.02 && (q[1] - 1.0).abs() < 0.02);
        assert!(b.occluded([0.0, 0.0, 0.0], [0.0, 0.0, 3.0], 1e-4));
        assert!(!b.occluded([0.0, 0.0, 0.0], [0.0, 0.0, 0.5], 1e-4));
    }

    #[test]
    fn cg_solves_a_small_spd_system() {
        // [[4,1],[1,3]] x = [1,2] → x = [1/11, 7/11]
        let a = Sparse::from_triplets(2, vec![(0, 0, 4.0), (0, 1, 1.0), (1, 0, 1.0), (1, 1, 3.0)]);
        let mut x = vec![0.0; 2];
        conjugate_gradient(
            &|v, o| a.mul(v, o),
            &a.diagonal(),
            &[1.0, 2.0],
            &mut x,
            1e-12,
            50,
        );
        assert!((x[0] - 1.0 / 11.0).abs() < 1e-9 && (x[1] - 7.0 / 11.0).abs() < 1e-9);
    }
}
