//! UV unwrapping — Blender's *Unwrap* (conformal) and *Smart UV Project*
//! in one: cut the surface into charts, flatten each with as little
//! distortion as possible, and pack them into the unit square.
//!
//! # The three steps
//!
//! 1. **Charts.** Faces are grown into charts from seeds, a neighbour joining
//!    while its normal stays within `angle_limit` of the seed's (Smart UV
//!    Project's rule). A cone of normals cannot wrap all the way around a
//!    limb, so every chart is a disk or close to one, which is what makes
//!    the next step safe. Explicit `seams` are never crossed. Tiny charts
//!    are merged into the neighbour they share most border with.
//! 2. **Flattening** by Least Squares Conformal Maps (Lévy et al. 2002):
//!    each triangle's map to the plane is asked to be a similarity
//!    (rotation + uniform scale), solved as one sparse least-squares
//!    problem per chart with two vertices pinned. Angles are preserved, so
//!    a painted circle stays a circle. The system is solved by conjugate
//!    gradients from a planar-projection start; a chart that comes back
//!    folded falls back to that projection.
//! 3. **Packing.** Every chart is scaled to the same texel density (its UV
//!    area matches its 3D area), turned to its principal axis and
//!    shelf-packed, widest-first, into a square with a margin between
//!    charts so texture filtering never bleeds one into another.
//!
//! The output mesh is split at chart borders — a vertex on a seam becomes
//! one vertex per chart — and [`Unwrapped::source`] says which input vertex
//! each output vertex came from, so per-vertex data (weights, colours)
//! carries across.

use std::collections::HashMap;

use crate::geom::{
    add, conjugate_gradient, cross, dot, face_cross, len, norm, scale, sub, tri, weld, Sparse, V3,
};
use crate::Mesh;

/// One flattened chart: its vertices, their UVs, and the faces it holds.
type ChartUv = (Vec<u32>, Vec<[f64; 2]>, Vec<usize>);

/// How to unwrap.
#[derive(Debug, Clone)]
pub struct UnwrapOptions {
    /// Faces join a chart while their normal is within this angle of the
    /// chart's seed normal (degrees).
    pub angle_limit: f32,
    /// Gap between charts, as a fraction of the atlas side.
    pub margin: f32,
    /// Edges never crossed, as pairs of *input* vertex positions' indices.
    pub seams: Vec<[u32; 2]>,
    /// Charts with fewer faces merge into a neighbour.
    pub min_chart_faces: usize,
    /// Relative texel density by position (evaluated at each chart's
    /// centre): `2.0` gives a chart twice the pixels per metre — faces and
    /// hands usually deserve it. `None` is uniform.
    pub density: Option<fn([f32; 3]) -> f32>,
}

impl Default for UnwrapOptions {
    fn default() -> Self {
        Self {
            angle_limit: 66.0,
            margin: 0.006,
            seams: Vec::new(),
            min_chart_faces: 12,
            density: None,
        }
    }
}

/// The result of [`unwrap`].
#[derive(Debug, Clone, PartialEq)]
pub struct Unwrapped {
    /// The mesh, split at chart borders, with UVs in `0..1`.
    pub mesh: Mesh,
    /// For each output vertex, the input vertex it came from.
    pub source: Vec<u32>,
    /// For each output triangle, its chart.
    pub chart_of_face: Vec<u32>,
    /// How many charts.
    pub charts: usize,
    /// Charts that fell back to planar projection.
    pub fallbacks: usize,
}

/// Unwrap `mesh`.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn unwrap(mesh: &Mesh, opts: &UnwrapOptions) -> Unwrapped {
    let w = weld(mesh, 0.0);
    let ps = &w.positions;
    let ix = &w.indices;
    let nt = ix.len() / 3;
    let fnorm: Vec<V3> = (0..nt).map(|t| norm(face_cross(tri(ps, ix, t)))).collect();
    let farea: Vec<f32> = (0..nt)
        .map(|t| 0.5 * len(face_cross(tri(ps, ix, t))))
        .collect();

    // Edge → faces, and the seam set (in welded indices).
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    let mut edge_faces: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for t in 0..nt {
        for k in 0..3 {
            let (a, b) = (ix[3 * t + k], ix[3 * t + (k + 1) % 3]);
            if a != b {
                #[allow(clippy::cast_possible_truncation)]
                edge_faces.entry(key(a, b)).or_default().push(t as u32);
            }
        }
    }
    let seams: std::collections::HashSet<(u32, u32)> = opts
        .seams
        .iter()
        .map(|s| key(w.remap[s[0] as usize], w.remap[s[1] as usize]))
        .collect();
    let face_nb = |t: usize| -> Vec<(u32, (u32, u32))> {
        let mut out = Vec::new();
        for k in 0..3 {
            let e = key(ix[3 * t + k], ix[3 * t + (k + 1) % 3]);
            if seams.contains(&e) {
                continue;
            }
            if let Some(fs) = edge_faces.get(&e) {
                for &f in fs {
                    if f as usize != t {
                        out.push((f, e));
                    }
                }
            }
        }
        out
    };

    // 1. Grow charts. Seeds are taken largest-face-first so charts start
    //    on broad, flat areas.
    let cos_lim = opts.angle_limit.to_radians().cos();
    let mut chart = vec![u32::MAX; nt];
    let mut seeds: Vec<usize> = (0..nt).collect();
    seeds.sort_by(|a, b| farea[*b].total_cmp(&farea[*a]));
    let mut nch = 0u32;
    for &s in &seeds {
        if chart[s] != u32::MAX || farea[s] <= 0.0 {
            continue;
        }
        let sn = fnorm[s];
        chart[s] = nch;
        let mut stack = vec![s];
        while let Some(t) = stack.pop() {
            for (f, _) in face_nb(t) {
                let f = f as usize;
                if chart[f] == u32::MAX && farea[f] > 0.0 && dot(fnorm[f], sn) >= cos_lim {
                    chart[f] = nch;
                    stack.push(f);
                }
            }
        }
        nch += 1;
    }
    // Degenerate faces join any neighbouring chart (or a chart of their own).
    for t in 0..nt {
        if chart[t] == u32::MAX {
            chart[t] = face_nb(t)
                .iter()
                .map(|(f, _)| chart[*f as usize])
                .find(|c| *c != u32::MAX)
                .unwrap_or_else(|| {
                    nch += 1;
                    nch - 1
                });
        }
    }
    // Merge tiny charts into the neighbour with the longest shared border.
    loop {
        let mut count = vec![0usize; nch as usize];
        for &c in &chart {
            count[c as usize] += 1;
        }
        let mut merged = false;
        #[expect(
            clippy::needless_range_loop,
            reason = "chart `c` is both the count index and the value compared in `chart`"
        )]
        for c in 0..nch as usize {
            if count[c] == 0 || count[c] >= opts.min_chart_faces {
                continue;
            }
            let mut border: HashMap<u32, f32> = HashMap::new();
            for t in 0..nt {
                if chart[t] as usize != c {
                    continue;
                }
                for (f, e) in face_nb(t) {
                    let o = chart[f as usize];
                    if o as usize != c {
                        *border.entry(o).or_default() +=
                            crate::geom::dist(ps[e.0 as usize], ps[e.1 as usize]);
                    }
                }
            }
            if let Some((&to, _)) = border.iter().max_by(|a, b| a.1.total_cmp(b.1)) {
                for slot in &mut chart {
                    if *slot as usize == c {
                        *slot = to;
                    }
                }
                merged = true;
            }
        }
        if !merged {
            break;
        }
    }
    // Renumber charts densely.
    let mut renum: HashMap<u32, u32> = HashMap::new();
    for c in &mut chart {
        #[allow(clippy::cast_possible_truncation)]
        let next = renum.len() as u32;
        *c = *renum.entry(*c).or_insert(next);
    }
    let nch = renum.len();

    // 2. Flatten each chart; collect (chart vertices, uvs, faces).
    let mut faces_of: Vec<Vec<usize>> = vec![Vec::new(); nch];
    for t in 0..nt {
        faces_of[chart[t] as usize].push(t);
    }
    // A chart whose flattening overlaps itself (an arm branching off a
    // torso, folded onto it) is split in two — far-apart seed faces, faces
    // to the nearer seed by hops — and each half flattened again, until
    // every chart is injective.
    let mut fallbacks = 0;
    let mut charts_uv: Vec<ChartUv> = Vec::with_capacity(nch);
    let mut queue: Vec<Vec<usize>> = faces_of;
    while let Some(faces) = queue.pop() {
        let mut local: HashMap<u32, u32> = HashMap::new();
        let mut verts: Vec<u32> = Vec::new();
        for &t in &faces {
            for k in 0..3 {
                let v = ix[3 * t + k];
                local.entry(v).or_insert_with(|| {
                    verts.push(v);
                    #[allow(clippy::cast_possible_truncation)]
                    let l = verts.len() as u32 - 1;
                    l
                });
            }
        }
        let lt: Vec<[usize; 3]> = faces
            .iter()
            .map(|&t| [0, 1, 2].map(|k| local[&ix[3 * t + k]] as usize))
            .collect();
        let pos: Vec<V3> = verts.iter().map(|&v| ps[v as usize]).collect();
        let (uv, ok) = lscm(&pos, &lt);
        if faces.len() >= 8 && (!ok || self_overlap(&uv, &lt) > 0.0) {
            let (a, b) = split_chart(&faces, &face_nb);
            if !a.is_empty() && !b.is_empty() {
                queue.push(a);
                queue.push(b);
                continue;
            }
        }
        if !ok {
            fallbacks += 1;
        }
        charts_uv.push((verts, uv, faces));
    }
    let nch = charts_uv.len();
    for (ci, (_, _, faces)) in charts_uv.iter().enumerate() {
        for &t in faces {
            #[allow(clippy::cast_possible_truncation)]
            {
                chart[t] = ci as u32;
            }
        }
    }

    // 3. Equal texel density, principal-axis rotation, shelf packing.
    let mut boxes: Vec<(usize, f64, f64)> = Vec::with_capacity(nch);
    for (ci, (_, uv, faces)) in charts_uv.iter_mut().enumerate() {
        let a3: f64 = faces.iter().map(|&t| f64::from(farea[t])).sum();
        // Principal axis of the UV points.
        let n = uv.len().max(1) as f64;
        let (mx, my) = uv
            .iter()
            .fold((0.0, 0.0), |s, p| (s.0 + p[0] / n, s.1 + p[1] / n));
        let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
        for p in uv.iter() {
            let (dx, dy) = (p[0] - mx, p[1] - my);
            sxx += dx * dx;
            syy += dy * dy;
            sxy += dx * dy;
        }
        let ang = 0.5 * (2.0 * sxy).atan2(sxx - syy);
        let (c, s) = (ang.cos(), ang.sin());
        for p in uv.iter_mut() {
            let (dx, dy) = (p[0] - mx, p[1] - my);
            *p = [dx * c + dy * s, -dx * s + dy * c];
        }
        boxes.push((ci, a3, 0.0));
    }
    // Scale each chart so UV area == 3D area.
    for (ci, (verts, uv, faces)) in charts_uv.iter_mut().enumerate() {
        let verts: &Vec<u32> = verts;
        let lidx: HashMap<u32, usize> = verts.iter().enumerate().map(|(i, v)| (*v, i)).collect();
        let mut auv = 0.0;
        for &t in faces.iter() {
            let a = uv[lidx[&ix[3 * t]]];
            let b = uv[lidx[&ix[3 * t + 1]]];
            let c = uv[lidx[&ix[3 * t + 2]]];
            auv += 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs();
        }
        let mut s = if auv > 1e-30 {
            (boxes[ci].1 / auv).sqrt()
        } else {
            1.0
        };
        if let Some(density) = opts.density {
            #[allow(clippy::cast_precision_loss)]
            let c = scale(
                verts
                    .iter()
                    .fold([0.0; 3], |acc, v| add(acc, ps[*v as usize])),
                1.0 / verts.len().max(1) as f32,
            );
            s *= f64::from(density(c).max(0.05));
        }
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in uv.iter_mut() {
            *p = [p[0] * s, p[1] * s];
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        for p in uv.iter_mut() {
            *p = [p[0] - lo[0], p[1] - lo[1]];
        }
        // Lay wide charts down so shelves stay low.
        let (wd, ht) = (hi[0] - lo[0], hi[1] - lo[1]);
        if ht > wd {
            for p in uv.iter_mut() {
                *p = [p[1], wd - p[0]];
            }
            boxes[ci] = (ci, ht, wd);
        } else {
            boxes[ci] = (ci, wd, ht);
        }
    }
    let total: f64 = boxes.iter().map(|b| b.1 * b.2).sum::<f64>().max(1e-30);
    let mut best: Option<(f64, Vec<[f64; 2]>)> = None;
    for mult in [1.0, 1.1, 1.2, 1.35, 1.5, 1.7] {
        let width = total.sqrt() * mult;
        let gap = f64::from(opts.margin) * width;
        let mut order: Vec<usize> = (0..boxes.len()).collect();
        order.sort_by(|a, b| boxes[*b].2.total_cmp(&boxes[*a].2));
        let mut offs = vec![[0.0f64; 2]; boxes.len()];
        let (mut x, mut y, mut shelf) = (gap, gap, 0.0f64);
        let mut maxw: f64 = 0.0;
        for i in order {
            let (_, bw, bh) = boxes[i];
            if x + bw + gap > width && x > gap {
                x = gap;
                y += shelf + gap;
                shelf = 0.0;
            }
            offs[i] = [x, y];
            x += bw + gap;
            maxw = maxw.max(x);
            shelf = shelf.max(bh);
        }
        let side = maxw.max(y + shelf + gap);
        if best.as_ref().is_none_or(|b| side < b.0) {
            best = Some((side, offs));
        }
    }
    let (side, offs) = best.unwrap_or((1.0, vec![[0.0; 2]; boxes.len()]));

    // Emit the split mesh.
    let mut out = Mesh::default();
    let mut source = Vec::new();
    let mut chart_of_face = Vec::with_capacity(nt);
    // Welded vertex → one input vertex (for normals and `source`).
    let mut rep = vec![u32::MAX; ps.len()];
    for (i, &wv) in w.remap.iter().enumerate() {
        if rep[wv as usize] == u32::MAX {
            #[allow(clippy::cast_possible_truncation)]
            {
                rep[wv as usize] = i as u32;
            }
        }
    }
    let mut tri_out = vec![[0u32; 3]; nt];
    for (ci, (verts, uv, faces)) in charts_uv.iter().enumerate() {
        #[allow(clippy::cast_possible_truncation)]
        let base = out.positions.len() as u32;
        let lidx: HashMap<u32, u32> = verts
            .iter()
            .enumerate()
            .map(|(i, v)| {
                #[allow(clippy::cast_possible_truncation)]
                (*v, base + i as u32)
            })
            .collect();
        for (i, &v) in verts.iter().enumerate() {
            out.positions.push(ps[v as usize]);
            let src = rep[v as usize];
            source.push(src);
            if mesh.has_normals() {
                out.normals.push(mesh.normals[src as usize]);
            }
            let p = uv[i];
            #[allow(clippy::cast_possible_truncation)]
            out.uvs.push([
                ((p[0] + offs[ci][0]) / side) as f32,
                ((p[1] + offs[ci][1]) / side) as f32,
            ]);
        }
        for &t in faces {
            tri_out[t] = [0, 1, 2].map(|k| lidx[&ix[3 * t + k]]);
        }
    }
    for (t, tv) in tri_out.iter().enumerate() {
        out.indices.extend_from_slice(tv);
        chart_of_face.push(chart[t]);
    }
    if !mesh.has_normals() {
        out.compute_normals();
    }
    Unwrapped {
        mesh: out,
        source,
        chart_of_face,
        charts: nch,
        fallbacks,
    }
}

/// Split a chart's faces in two by hop distance from two far-apart seeds.
fn split_chart(
    faces: &[usize],
    face_nb: &dyn Fn(usize) -> Vec<(u32, (u32, u32))>,
) -> (Vec<usize>, Vec<usize>) {
    let inside: std::collections::HashSet<usize> = faces.iter().copied().collect();
    let bfs = |seeds: &[usize]| -> HashMap<usize, (u32, usize)> {
        let mut d: HashMap<usize, (u32, usize)> = HashMap::new();
        let mut q = std::collections::VecDeque::new();
        for (k, &s) in seeds.iter().enumerate() {
            d.insert(s, (0, k));
            q.push_back(s);
        }
        while let Some(t) = q.pop_front() {
            let (dt, owner) = d[&t];
            for (f, _) in face_nb(t) {
                let f = f as usize;
                if inside.contains(&f) && !d.contains_key(&f) {
                    d.insert(f, (dt + 1, owner));
                    q.push_back(f);
                }
            }
        }
        d
    };
    let far = |from: usize| {
        bfs(&[from])
            .into_iter()
            .max_by_key(|(f, (dd, _))| (*dd, std::cmp::Reverse(*f)))
            .map_or(from, |(f, _)| f)
    };
    let s0 = far(faces[0]);
    let s1 = far(s0);
    if s0 == s1 {
        return (faces.to_vec(), Vec::new());
    }
    let owner = bfs(&[s0, s1]);
    let mut a = Vec::new();
    let mut b = Vec::new();
    for &f in faces {
        // Faces not reached (a chart in pieces) go with the first half.
        if owner.get(&f).is_some_and(|o| o.1 == 1) {
            b.push(f);
        } else {
            a.push(f);
        }
    }
    (a, b)
}

/// Fraction of a chart's rasterised cells covered twice (0 when the
/// flattening is injective). Resolution follows the triangle count.
fn self_overlap(uv: &[[f64; 2]], tris: &[[usize; 3]]) -> f64 {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in uv {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let ext = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-30);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let res = ((tris.len() as f64).sqrt() * 4.0).clamp(32.0, 1024.0) as usize;
    #[allow(clippy::cast_precision_loss)]
    let s = res as f64 / ext;
    let mut count = vec![0u8; res * res];
    for t in tris {
        let q = t.map(|i| [(uv[i][0] - lo[0]) * s, (uv[i][1] - lo[1]) * s]);
        let area =
            (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
        if area.abs() < 1e-18 {
            continue;
        }
        let bl = [
            q[0][0].min(q[1][0]).min(q[2][0]),
            q[0][1].min(q[1][1]).min(q[2][1]),
        ];
        let bh = [
            q[0][0].max(q[1][0]).max(q[2][0]),
            q[0][1].max(q[1][1]).max(q[2][1]),
        ];
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        for y in (bl[1].floor().max(0.0) as usize)..(bh[1].ceil() as usize).min(res) {
            for x in (bl[0].floor().max(0.0) as usize)..(bh[0].ceil() as usize).min(res) {
                let c = [x as f64 + 0.5, y as f64 + 0.5];
                let e = |a: [f64; 2], b: [f64; 2]| {
                    (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
                };
                let w = [e(q[1], q[2]), e(q[2], q[0]), e(q[0], q[1])];
                let inside = if area > 0.0 {
                    w.iter().all(|v| *v > 1e-12)
                } else {
                    w.iter().all(|v| *v < -1e-12)
                };
                if inside {
                    count[y * res + x] = count[y * res + x].saturating_add(1);
                }
            }
        }
    }
    let covered = count.iter().filter(|c| **c > 0).count().max(1);
    #[allow(clippy::cast_precision_loss)]
    let r = count.iter().filter(|c| **c > 1).count() as f64 / covered as f64;
    r
}

/// Planar projection of points onto their best-fit plane.
fn planar(pos: &[V3]) -> Vec<[f64; 2]> {
    let n = pos.len().max(1);
    #[allow(clippy::cast_precision_loss)]
    let c = scale(pos.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / n as f32);
    // Normal: largest-area direction via summed cross products around c.
    let mut nrm = [0.0f32; 3];
    for w in pos.windows(2) {
        nrm = add(nrm, cross(sub(w[0], c), sub(w[1], c)));
    }
    // Fall back to the axis of least spread.
    let mut cov = [[0.0f32; 3]; 3];
    for p in pos {
        let d = sub(*p, c);
        for i in 0..3 {
            for j in 0..3 {
                cov[i][j] += d[i] * d[j];
            }
        }
    }
    let least = (0..3)
        .min_by(|a, b| cov[*a][*a].total_cmp(&cov[*b][*b]))
        .unwrap_or(2);
    let mut axis = [0.0; 3];
    axis[least] = 1.0;
    let nrm = if len(nrm) > 1e-12 { norm(nrm) } else { axis };
    let helper = if nrm[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1 = norm(cross(nrm, helper));
    let e2 = cross(nrm, e1);
    pos.iter()
        .map(|p| {
            let d = sub(*p, c);
            [f64::from(dot(d, e1)), f64::from(dot(d, e2))]
        })
        .collect()
}

fn signed_area(uv: &[[f64; 2]], t: [usize; 3]) -> f64 {
    let (a, b, c) = (uv[t[0]], uv[t[1]], uv[t[2]]);
    0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]))
}

/// Least-squares conformal map of one chart. Returns the UVs and whether
/// the conformal solve was used (false: planar fallback).
#[allow(clippy::too_many_lines)]
fn lscm(pos: &[V3], tris: &[[usize; 3]]) -> (Vec<[f64; 2]>, bool) {
    let n = pos.len();
    let init = planar(pos);
    if n < 3 || tris.is_empty() {
        return (init, true);
    }
    // Pins: the two most distant vertices (approximate diameter).
    let far = |from: usize| {
        (0..n)
            .max_by(|a, b| {
                crate::geom::dist(pos[*a], pos[from])
                    .total_cmp(&crate::geom::dist(pos[*b], pos[from]))
            })
            .unwrap_or(0)
    };
    let p0 = far(0);
    let p1 = far(p0);
    if p0 == p1 {
        return (init, true);
    }
    // Rows of A: two per triangle (real, imaginary), over 2n unknowns.
    let mut trip: Vec<(u32, u32, f64)> = Vec::with_capacity(tris.len() * 36);
    for t in tris {
        let (a, b, c) = (pos[t[0]], pos[t[1]], pos[t[2]]);
        let e1 = sub(b, a);
        let l1 = len(e1);
        let nn = cross(e1, sub(c, a));
        let a2 = f64::from(len(nn));
        if l1 < 1e-12 || a2 < 1e-20 {
            continue;
        }
        let x = norm(e1);
        let y = norm(cross(norm(nn), x));
        let loc = [
            [0.0f64, 0.0],
            [f64::from(l1), 0.0],
            [f64::from(dot(sub(c, a), x)), f64::from(dot(sub(c, a), y))],
        ];
        let s = 1.0 / a2.sqrt();
        let wr: [f64; 3] = [0, 1, 2].map(|j| (loc[(j + 2) % 3][0] - loc[(j + 1) % 3][0]) * s);
        let wi: [f64; 3] = [0, 1, 2].map(|j| (loc[(j + 2) % 3][1] - loc[(j + 1) % 3][1]) * s);
        // Real row r = Σ wr_j u_j − wi_j v_j ; Imag row i = Σ wi_j u_j + wr_j v_j.
        let mut real: [(usize, f64); 6] = [(0, 0.0); 6];
        let mut imag: [(usize, f64); 6] = [(0, 0.0); 6];
        for j in 0..3 {
            real[2 * j] = (2 * t[j], wr[j]);
            real[2 * j + 1] = (2 * t[j] + 1, -wi[j]);
            imag[2 * j] = (2 * t[j], wi[j]);
            imag[2 * j + 1] = (2 * t[j] + 1, wr[j]);
        }
        for row in [real, imag] {
            for &(i, vi) in &row {
                for &(j, vj) in &row {
                    #[allow(clippy::cast_possible_truncation)]
                    trip.push((i as u32, j as u32, vi * vj));
                }
            }
        }
    }
    let m = Sparse::from_triplets(2 * n, trip);
    let diag = m.diagonal();
    let avg = diag.iter().sum::<f64>() / diag.len().max(1) as f64;
    let reg = 1e-9 * avg.max(1e-30);
    let pinned = |i: usize| i / 2 == p0 || i / 2 == p1;
    let mut x: Vec<f64> = (0..2 * n).map(|i| init[i / 2][i % 2]).collect();
    // b = −M_fp x_p (on free rows), zero on pinned rows.
    let mut xp = vec![0.0; 2 * n];
    for i in 0..2 * n {
        if pinned(i) {
            xp[i] = x[i];
        }
    }
    let mut mxp = vec![0.0; 2 * n];
    m.mul(&xp, &mut mxp);
    let b: Vec<f64> = (0..2 * n)
        .map(|i| if pinned(i) { 0.0 } else { -mxp[i] + reg * x[i] })
        .collect();
    let apply = |v: &[f64], out: &mut [f64]| {
        let free: Vec<f64> = (0..v.len())
            .map(|i| if pinned(i) { 0.0 } else { v[i] })
            .collect();
        m.mul(&free, out);
        for i in 0..out.len() {
            out[i] = if pinned(i) { v[i] } else { out[i] + reg * v[i] };
        }
    };
    let pdiag: Vec<f64> = (0..2 * n)
        .map(|i| if pinned(i) { 1.0 } else { diag[i] + reg })
        .collect();
    // Solve for the free part only: start from the planar guess with pins zeroed.
    let mut z: Vec<f64> = (0..2 * n)
        .map(|i| if pinned(i) { 0.0 } else { x[i] })
        .collect();
    conjugate_gradient(&apply, &pdiag, &b, &mut z, 1e-9, 4000);
    for i in 0..2 * n {
        if !pinned(i) {
            x[i] = z[i];
        }
    }
    let mut uv: Vec<[f64; 2]> = (0..n).map(|i| [x[2 * i], x[2 * i + 1]]).collect();
    if uv.iter().any(|p| !p[0].is_finite() || !p[1].is_finite()) {
        return (init, false);
    }
    // Orientation: make the chart's total signed area positive.
    let total: f64 = tris.iter().map(|t| signed_area(&uv, *t)).sum();
    if total < 0.0 {
        for p in &mut uv {
            p[0] = -p[0];
        }
    }
    let flipped = tris.iter().filter(|t| signed_area(&uv, **t) < 0.0).count();
    #[allow(clippy::cast_precision_loss)]
    if flipped as f64 > 0.01 * tris.len() as f64 + 1.0 {
        let mut pl = init;
        let tot: f64 = tris.iter().map(|t| signed_area(&pl, *t)).sum();
        if tot < 0.0 {
            for p in &mut pl {
                p[0] = -p[0];
            }
        }
        return (pl, false);
    }
    (uv, true)
}

/// Fraction of UV-space texels (on a `res × res` grid) covered by more than
/// one triangle — 0 for a valid unwrap. A diagnostic for tests and tools.
#[must_use]
pub fn overlap_fraction(mesh: &Mesh, res: usize) -> f32 {
    let mut count = vec![0u8; res * res];
    #[allow(clippy::cast_precision_loss)]
    let r = res as f32;
    for t in mesh.indices.as_chunks::<3>().0 {
        let p = t.map(|i| {
            let u = mesh.uvs[i as usize];
            [u[0] * r, u[1] * r]
        });
        let lo = [
            p[0][0].min(p[1][0]).min(p[2][0]),
            p[0][1].min(p[1][1]).min(p[2][1]),
        ];
        let hi = [
            p[0][0].max(p[1][0]).max(p[2][0]),
            p[0][1].max(p[1][1]).max(p[2][1]),
        ];
        let area =
            (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area.abs() < 1e-12 {
            continue;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for y in (lo[1].floor().max(0.0) as usize)..(hi[1].ceil().min(r) as usize) {
            for x in (lo[0].floor().max(0.0) as usize)..(hi[0].ceil().min(r) as usize) {
                #[allow(clippy::cast_precision_loss)]
                let c = [x as f32 + 0.5, y as f32 + 0.5];
                let e = |a: [f32; 2], b: [f32; 2]| {
                    (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
                };
                let (w0, w1, w2) = (e(p[1], p[2]), e(p[2], p[0]), e(p[0], p[1]));
                let inside = if area > 0.0 {
                    w0 > 0.0 && w1 > 0.0 && w2 > 0.0
                } else {
                    w0 < 0.0 && w1 < 0.0 && w2 < 0.0
                };
                if inside {
                    count[y * res + x] = count[y * res + x].saturating_add(1);
                }
            }
        }
    }
    let covered = count.iter().filter(|c| **c > 0).count().max(1);
    #[allow(clippy::cast_precision_loss)]
    let over = count.iter().filter(|c| **c > 1).count() as f32 / covered as f32;
    over
}

/// Angle distortion: mean over triangles of |UV angle − 3D angle| (radians).
#[must_use]
pub fn angle_distortion(mesh: &Mesh) -> f32 {
    let mut sum = 0.0;
    let mut n = 0usize;
    for t in mesh.indices.as_chunks::<3>().0 {
        let p = t.map(|i| mesh.positions[i as usize]);
        let q = t.map(|i| {
            let u = mesh.uvs[i as usize];
            [u[0], u[1], 0.0]
        });
        for k in 0..3 {
            let ang = |v: [V3; 3]| {
                let a = norm(sub(v[(k + 1) % 3], v[k]));
                let b = norm(sub(v[(k + 2) % 3], v[k]));
                dot(a, b).clamp(-1.0, 1.0).acos()
            };
            let d = (ang(p) - ang(q)).abs();
            if d.is_finite() {
                sum += d;
                n += 1;
            }
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let r = sum / n.max(1) as f32;
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::implicit::{polygonize, Sdf};

    #[test]
    fn sphere_unwraps_without_overlap_or_folds() {
        let m = polygonize(
            &Sdf::Sphere {
                center: [0.0; 3],
                radius: 1.0,
            },
            [-1.2; 3],
            [1.2; 3],
            28,
            0.0,
            false,
        );
        let u = unwrap(&m, &UnwrapOptions::default());
        assert!(u.charts >= 4 && u.charts < 40, "{} charts", u.charts);
        assert_eq!(u.mesh.triangles(), m.triangles());
        assert!(u
            .mesh
            .uvs
            .iter()
            .all(|p| (0.0..=1.0).contains(&p[0]) && (0.0..=1.0).contains(&p[1])));
        let ov = overlap_fraction(&u.mesh, 512);
        assert!(ov < 0.002, "overlap {ov}");
        let ad = angle_distortion(&u.mesh);
        assert!(ad < 0.12, "angle distortion {ad}");
        assert_eq!(u.fallbacks, 0);
        // Every output vertex maps back to an input vertex at the same place.
        for (o, s) in u.source.iter().enumerate() {
            assert_eq!(u.mesh.positions[o], m.positions[*s as usize]);
        }
    }

    #[test]
    fn branching_charts_are_split_until_injective() {
        // A torso with arms: the front chart branches into the arms and
        // folds over itself unless it is split.
        let f = Sdf::SmoothUnion(
            vec![
                Sdf::RoundCone {
                    a: [0.0, 1.0, 0.0],
                    b: [0.0, 0.4, 0.0],
                    ra: 0.16,
                    rb: 0.24,
                },
                Sdf::Ellipsoid {
                    center: [0.0, 1.3, 0.0],
                    radii: [0.17, 0.2, 0.11],
                },
                Sdf::RoundCone {
                    a: [0.18, 1.4, 0.0],
                    b: [0.55, 0.95, 0.05],
                    ra: 0.06,
                    rb: 0.04,
                },
                Sdf::RoundCone {
                    a: [-0.18, 1.4, 0.0],
                    b: [-0.55, 0.95, 0.05],
                    ra: 0.06,
                    rb: 0.04,
                },
            ],
            0.04,
        );
        let m = polygonize(&f, [-0.7, 0.1, -0.35], [0.7, 1.6, 0.35], 64, 0.0, false);
        let u = unwrap(&m, &UnwrapOptions::default());
        let ov = overlap_fraction(&u.mesh, 1024);
        assert!(ov < 1e-3, "overlap {ov}");
        // Denser charts where asked: the arms get more texels per metre.
        let dense = unwrap(
            &m,
            &UnwrapOptions {
                density: Some(|p| if p[0].abs() > 0.3 { 3.0 } else { 1.0 }),
                ..UnwrapOptions::default()
            },
        );
        assert!(overlap_fraction(&dense.mesh, 1024) < 1e-3);
        let uv_area = |mm: &Mesh, pick: &dyn Fn([f32; 3]) -> bool| -> f32 {
            mm.indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|t| pick(mm.positions[t[0] as usize]))
                .map(|t| {
                    let q = t.map(|i| mm.uvs[i as usize]);
                    0.5 * ((q[1][0] - q[0][0]) * (q[2][1] - q[0][1])
                        - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]))
                        .abs()
                })
                .sum()
        };
        let arm = |p: [f32; 3]| p[0].abs() > 0.4;
        let body = |p: [f32; 3]| p[0].abs() < 0.1;
        let ratio_plain = uv_area(&u.mesh, &arm) / uv_area(&u.mesh, &body);
        let ratio_dense = uv_area(&dense.mesh, &arm) / uv_area(&dense.mesh, &body);
        assert!(
            ratio_dense > ratio_plain * 2.0,
            "{ratio_plain} → {ratio_dense}"
        );
    }

    #[test]
    fn a_flat_quad_maps_isometrically() {
        let mut m = Mesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [2.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            normals: vec![],
            uvs: vec![],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        m.compute_normals();
        let u = unwrap(
            &m,
            &UnwrapOptions {
                min_chart_faces: 1,
                ..UnwrapOptions::default()
            },
        );
        assert_eq!(u.charts, 1);
        assert!(angle_distortion(&u.mesh) < 1e-3);
        let d = |a: usize, b: usize| {
            let (p, q) = (u.mesh.uvs[a], u.mesh.uvs[b]);
            (p[0] - q[0]).hypot(p[1] - q[1])
        };
        // Aspect ratio 2:1 preserved.
        let (mut ws, mut hs) = (Vec::new(), Vec::new());
        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
            let l3 = crate::geom::dist(u.mesh.positions[a], u.mesh.positions[b]);
            if (l3 - 2.0).abs() < 1e-4 {
                ws.push(d(a, b));
            } else {
                hs.push(d(a, b));
            }
        }
        assert!((ws[0] / hs[0] - 2.0).abs() < 1e-3);
    }
}
