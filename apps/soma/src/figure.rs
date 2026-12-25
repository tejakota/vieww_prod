//! The figure: a human body and its organs, modelled in three dimensions.
//!
//! The body ([`Body`]) is the picture of the muscles wrapped round a solid:
//! the picture's outline, inflated, so it is round from the side and closed
//! at the back. Each organ is modelled — a signed distance field, at its real
//! place and size against a 1.72 m person — and [`Body::inside`] is the test
//! that keeps them honest: every organ vertex lies under the skin.
//!
//! Directions are the person's own, who faces `+z`: their left is `+x`, so
//! the heart leans to `+x` and the liver sits at `−x`, the way a clinician's
//! diagram shows someone facing you.

use vieww::foundation::{Color, Image};
use vieww_mesh::implicit::smin;
use vieww_mesh::Mesh;

type P = [f32; 3];

/// The figure's height. The heels are at `y = 0`.
pub const HEIGHT: f32 = 1.72;

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn len(a: P) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// An ellipsoid at `c` with radii `r` (Quilez' bound: exact at the surface).
fn ellipsoid(p: P, c: P, r: P) -> f32 {
    let q = sub(p, c);
    let k0 = len([q[0] / r[0], q[1] / r[1], q[2] / r[2]]);
    let k1 = len([q[0] / (r[0] * r[0]), q[1] / (r[1] * r[1]), q[2] / (r[2] * r[2])]);
    if k1 < 1e-9 {
        -r[0].min(r[1]).min(r[2])
    } else {
        k0 * (k0 - 1.0) / k1
    }
}

/// A limb: a capsule from `a` to `b` whose radius runs from `ra` to `rb`.
fn limb(p: P, a: P, b: P, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (sub(p, a), sub(b, a));
    let h = ((pa[0] * ba[0] + pa[1] * ba[1] + pa[2] * ba[2]) / (ba[0] * ba[0] + ba[1] * ba[1] + ba[2] * ba[2]))
        .clamp(0.0, 1.0);
    len([pa[0] - ba[0] * h, pa[1] - ba[1] * h, pa[2] - ba[2] * h]) - (ra + (rb - ra) * h)
}

/// A tube of one radius through `points`.
fn tube(p: P, points: &[P], r: f32) -> f32 {
    points.windows(2).map(|w| limb(p, w[0], w[1], r, r)).fold(f32::INFINITY, f32::min)
}

/// The surface of `field` inside the box from `lo`, in cells of `step`.
///
/// Surface nets: one vertex in every cell the surface passes through, placed
/// where the surface crosses the cell's edges, and one quad across every
/// grid edge it cuts. A quarter of the triangles marching tetrahedra make at
/// the same cell size, in even quads; the normals are the field's own
/// gradient, so shading keeps detail finer than the cells (the brain's folds).
fn surface(field: &dyn Fn(P) -> f32, lo: P, cells: [usize; 3], step: f32) -> Mesh {
    let [nx, ny, nz] = cells;
    let at = |i: usize, j: usize, k: usize| [lo[0] + i as f32 * step, lo[1] + j as f32 * step, lo[2] + k as f32 * step];
    let corner = |i: usize, j: usize, k: usize| (k * (ny + 1) + j) * (nx + 1) + i;
    let mut value = vec![0.0_f32; (nx + 1) * (ny + 1) * (nz + 1)];
    for k in 0..=nz {
        for j in 0..=ny {
            for i in 0..=nx {
                value[corner(i, j, k)] = field(at(i, j, k));
            }
        }
    }

    // A vertex for every cell the surface crosses.
    const EDGES: [([usize; 3], [usize; 3]); 12] = [
        ([0, 0, 0], [1, 0, 0]), ([0, 1, 0], [1, 1, 0]), ([0, 0, 1], [1, 0, 1]), ([0, 1, 1], [1, 1, 1]),
        ([0, 0, 0], [0, 1, 0]), ([1, 0, 0], [1, 1, 0]), ([0, 0, 1], [0, 1, 1]), ([1, 0, 1], [1, 1, 1]),
        ([0, 0, 0], [0, 0, 1]), ([1, 0, 0], [1, 0, 1]), ([0, 1, 0], [0, 1, 1]), ([1, 1, 0], [1, 1, 1]),
    ];
    let cell = |i: usize, j: usize, k: usize| (k * ny + j) * nx + i;
    let mut vertex = vec![u32::MAX; nx * ny * nz];
    let mut mesh = Mesh::default();
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let (mut sum, mut n) = ([0.0_f32; 3], 0.0_f32);
                for (a, b) in EDGES {
                    let (va, vb) = (value[corner(i + a[0], j + a[1], k + a[2])], value[corner(i + b[0], j + b[1], k + b[2])]);
                    if (va < 0.0) != (vb < 0.0) {
                        let t = va / (va - vb);
                        let (pa, pb) = (at(i + a[0], j + a[1], k + a[2]), at(i + b[0], j + b[1], k + b[2]));
                        for axis in 0..3 {
                            sum[axis] += pa[axis] + (pb[axis] - pa[axis]) * t;
                        }
                        n += 1.0;
                    }
                }
                if n > 0.0 {
                    let p = [sum[0] / n, sum[1] / n, sum[2] / n];
                    let h = 1.5e-3;
                    let g = [
                        field([p[0] + h, p[1], p[2]]) - field([p[0] - h, p[1], p[2]]),
                        field([p[0], p[1] + h, p[2]]) - field([p[0], p[1] - h, p[2]]),
                        field([p[0], p[1], p[2] + h]) - field([p[0], p[1], p[2] - h]),
                    ];
                    let l = len(g).max(1e-9);
                    vertex[cell(i, j, k)] = mesh.positions.len() as u32;
                    mesh.positions.push(p);
                    mesh.normals.push([g[0] / l, g[1] / l, g[2] / l]);
                }
            }
        }
    }

    // A quad across every grid edge the surface cuts, facing outward.
    let mut quad = |cells: [usize; 4], outward_first: bool| {
        let v = cells.map(|c| vertex[c]);
        if v.contains(&u32::MAX) {
            return;
        }
        let v = if outward_first { v } else { [v[3], v[2], v[1], v[0]] };
        mesh.indices.extend_from_slice(&[v[0], v[1], v[2], v[0], v[2], v[3]]);
    };
    for k in 0..=nz {
        for j in 0..=ny {
            for i in 0..=nx {
                let here = value[corner(i, j, k)] < 0.0;
                if i < nx && j > 0 && k > 0 {
                    let there = value[corner(i + 1, j, k)] < 0.0;
                    if here != there && j < ny && k < nz {
                        quad([cell(i, j - 1, k - 1), cell(i, j, k - 1), cell(i, j, k), cell(i, j - 1, k)], here);
                    }
                }
                if j < ny && i > 0 && k > 0 && i < nx && k < nz {
                    let there = value[corner(i, j + 1, k)] < 0.0;
                    if here != there {
                        quad([cell(i - 1, j, k - 1), cell(i - 1, j, k), cell(i, j, k), cell(i, j, k - 1)], here);
                    }
                }
                if k < nz && i > 0 && j > 0 && i < nx && j < ny {
                    let there = value[corner(i, j, k + 1)] < 0.0;
                    if here != there {
                        quad([cell(i - 1, j - 1, k), cell(i, j - 1, k), cell(i, j, k), cell(i - 1, j, k)], here);
                    }
                }
            }
        }
    }
    mesh
}

/// The surface of `field` in the box `lo..hi`, in cells of `step`.
fn mesh_of(field: &dyn Fn(P) -> f32, lo: P, hi: P, step: f32) -> Mesh {
    let cells = [0, 1, 2].map(|a| (((hi[a] - lo[a]) / step).ceil() as usize).max(1));
    surface(field, lo, cells, step)
}

/// The figure's picture: a front view of the muscles, on transparency.
const PICTURE: &[u8] = include_bytes!("../assets/body/base.png");
/// The rows of the picture the figure's crown and heels are on, and the
/// column its spine runs down.
const CROWN_ROW: f32 = 10.0;
const HEEL_ROW: f32 = 1345.0;
const SPINE_COLUMN: f32 = 320.5;
/// Cells from crown to heel in the body's mesh: about 1.1 cm each.
const ROWS: usize = 152;
/// The opacity that counts as painted.
const EDGE: f32 = 0.25;
/// How round the body is: its half-thickness is `ROUND * sqrt(d)` at `d`
/// metres in from the outline, so an arm is as deep as it is wide and the
/// chest is about 21 cm through.
const ROUND: f32 = 0.265;

/// The body seen from the side: at each height, how far forward its middle
/// sits, and how much fuller than the plain inflation its front and its back
/// are. The picture is a front view and says nothing of this; these are a
/// standing person's proportions — the face ahead of the neck, the chest,
/// the hollow of the back, the buttocks, the calves, heels behind and toes
/// in front.
const PROFILE: [(f32, f32, f32, f32); 17] = [
    (0.00, 0.020, 3.4, 1.5),
    (0.05, 0.006, 2.3, 1.5),
    (0.10, -0.012, 0.9, 1.0),
    (0.34, -0.014, 0.8, 1.25),
    (0.50, 0.002, 1.0, 0.85),
    (0.70, 0.000, 1.05, 0.95),
    (0.82, -0.006, 0.95, 1.15),
    (0.92, -0.012, 0.98, 1.30),
    (1.05, 0.006, 1.0, 1.04),
    (1.16, 0.002, 1.02, 1.04),
    (1.30, 0.000, 1.14, 1.02),
    (1.40, -0.010, 1.0, 1.15),
    (1.48, -0.004, 1.0, 1.10),
    (1.54, 0.012, 1.40, 1.05),
    (1.585, 0.012, 1.42, 1.35),
    (1.63, 0.010, 1.38, 1.50),
    (1.72, 0.004, 1.2, 1.3),
];

/// The profile at a point: `(middle, front, back)`. The arms hang as plain
/// limbs beside it, and the nose is a small thing of its own.
fn profile(x: f32, y: f32) -> (f32, f32, f32) {
    let y = y.clamp(0.0, HEIGHT);
    let i = PROFILE.windows(2).position(|w| y <= w[1].0).unwrap_or(PROFILE.len() - 2);
    let (a, b) = (PROFILE[i], PROFILE[i + 1]);
    let t = (y - a.0) / (b.0 - a.0);
    let t = t * t * (3.0 - 2.0 * t);
    let (mut c, mut f, mut k) = (a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t, a.3 + (b.3 - a.3) * t);
    // Past a line from the armpit to the hand is arm, which has no chest or
    // buttocks to follow; the change is eased over a few centimetres.
    let arm = ((x.abs() - (0.165 + (1.40 - y).max(0.0) * 0.16)) / 0.03 + 0.5).clamp(0.0, 1.0);
    let arm = if y < 1.42 { arm * arm * (3.0 - 2.0 * arm) } else { 0.0 };
    c += (0.004 - c) * arm;
    f += (1.0 - f) * arm;
    k += (1.0 - k) * arm;
    (c, f, k)
}

/// How far the nose stands out at a point of the face.
fn nose(x: f32, y: f32) -> f32 {
    let down = if y > 1.578 { (y - 1.578) / 0.034 } else { (1.578 - y) / 0.012 };
    0.024 * (-(x / 0.013).powi(2)).exp() * (-down * down).exp()
}

/// The body: the picture of the muscles, wrapped round a solid.
///
/// The picture gives the outline and the front. The solid is that outline
/// inflated — thin at the edge, full in the middle — and then given a
/// person's side ([`PROFILE`]), so a limb is round and the figure has a
/// face, a chest, a back and feet when turned, where a cut-out was a slab.
/// The back wears the picture's colours with its drawing blurred away: there
/// is no picture of the back, and a second face on the back of the head, or
/// a second chest between the shoulder blades, is worse than none.
pub struct Body {
    pub front: Mesh,
    pub back: Mesh,
    pub picture: Image,
    pub back_picture: Image,
    cell: f32,
    cols: usize,
    left: f32,
    /// Half-thickness at each grid point, row by row from the crown.
    depth: Vec<f32>,
}

impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Body").field("triangles", &(self.front.triangles() + self.back.triangles())).finish()
    }
}

impl Body {
    /// Build it from the embedded picture.
    ///
    /// # Panics
    ///
    /// If the embedded picture is not a PNG, which a test would catch.
    #[must_use]
    pub fn build() -> Self {
        let picture = vieww_image::codec::decode(PICTURE).expect("the figure's picture decodes").into_image();
        let (pw, ph) = (picture.width() as usize, picture.height() as usize);
        let px = picture.pixels();
        let metres = HEIGHT / (HEEL_ROW - CROWN_ROW);
        let cell = HEIGHT / ROWS as f32;
        let left = -SPINE_COLUMN * metres;
        let cols = ((pw as f32 * metres) / cell).ceil() as usize;
        let rows = ROWS + 2;
        // Opacity at a point of the figure's plane, between the pixels.
        let alpha = |x: f32, y: f32| {
            let (fx, fy) = ((x - left) / metres - 0.5, (HEIGHT - y) / metres + CROWN_ROW - 0.5);
            let (x0, y0) = (fx.floor(), fy.floor());
            let at = |ix: f32, iy: f32| {
                if ix < 0.0 || iy < 0.0 || ix >= pw as f32 || iy >= ph as f32 {
                    0.0
                } else {
                    f32::from(px[(iy as usize * pw + ix as usize) * 4 + 3]) / 255.0
                }
            };
            let (tx, ty) = (fx - x0, fy - y0);
            (at(x0, y0) * (1.0 - tx) + at(x0 + 1.0, y0) * tx) * (1.0 - ty)
                + (at(x0, y0 + 1.0) * (1.0 - tx) + at(x0 + 1.0, y0 + 1.0) * tx) * ty
        };
        let point = |i: usize, j: usize| (left + i as f32 * cell, HEIGHT + cell - j as f32 * cell);
        let index = |i: usize, j: usize| j * (cols + 1) + i;
        let opacity: Vec<f32> = (0..=rows)
            .flat_map(|j| (0..=cols).map(move |i| (i, j)))
            .map(|(i, j)| {
                let (x, y) = point(i, j);
                alpha(x, y)
            })
            .collect();
        // What is body: whatever the picture paints, and whatever that
        // encloses. The picture's palest parts (tendons, the breastbone) are
        // nearly transparent in the file, and are not holes in a person.
        let painted = |i: usize, j: usize| opacity[index(i, j)] > EDGE;
        let near = |i: usize, j: usize| {
            (j.saturating_sub(1)..=(j + 1).min(rows)).any(|nj| (i.saturating_sub(1)..=(i + 1).min(cols)).any(|ni| painted(ni, nj)))
        };
        // Flood the outside in from the frame, stopping a cell short of the
        // paint so a pale wrist does not let it through.
        let mut outside = vec![false; opacity.len()];
        let mut queue: Vec<(usize, usize)> = Vec::new();
        for j in 0..=rows {
            for i in 0..=cols {
                if (i == 0 || j == 0 || i == cols || j == rows) && !near(i, j) {
                    outside[index(i, j)] = true;
                    queue.push((i, j));
                }
            }
        }
        while let Some((i, j)) = queue.pop() {
            for (di, dj) in [(-1_isize, 0_isize), (1, 0), (0, -1), (0, 1)] {
                let (ni, nj) = (i as isize + di, j as isize + dj);
                if ni < 0 || nj < 0 || ni as usize > cols || nj as usize > rows {
                    continue;
                }
                let (ni, nj) = (ni as usize, nj as usize);
                if !outside[index(ni, nj)] && !near(ni, nj) {
                    outside[index(ni, nj)] = true;
                    queue.push((ni, nj));
                }
            }
        }
        // That margin cell goes back to the outside unless it is painted.
        let touches_outside = |i: usize, j: usize| {
            (j.saturating_sub(1)..=(j + 1).min(rows)).any(|nj| (i.saturating_sub(1)..=(i + 1).min(cols)).any(|ni| outside[index(ni, nj)]))
        };
        let body: Vec<bool> = (0..=rows)
            .flat_map(|j| (0..=cols).map(move |i| (i, j)))
            .map(|(i, j)| !outside[index(i, j)] && (painted(i, j) || !touches_outside(i, j)))
            .collect();
        let solid = |i: usize, j: usize| body[index(i, j)];

        // How far in from the outline each point is, in cells: a two-pass
        // chamfer, with the outline's own points at zero.
        let mut inward = vec![0.0_f32; opacity.len()];
        for j in 1..rows {
            for i in 1..cols {
                let rim = !(solid(i - 1, j) && solid(i + 1, j) && solid(i, j - 1) && solid(i, j + 1));
                inward[index(i, j)] = if solid(i, j) && !rim { f32::MAX } else { 0.0 };
            }
        }
        let relax = |inward: &mut Vec<f32>, i: usize, j: usize, steps: [(isize, isize); 4]| {
            let mut best = inward[index(i, j)];
            for (di, dj) in steps {
                let (ni, nj) = ((i as isize + di) as usize, (j as isize + dj) as usize);
                let step = if di != 0 && dj != 0 { std::f32::consts::SQRT_2 } else { 1.0 };
                best = best.min(inward[index(ni, nj)] + step);
            }
            inward[index(i, j)] = best;
        };
        for j in 1..rows {
            for i in 1..cols {
                relax(&mut inward, i, j, [(-1, 0), (0, -1), (-1, -1), (1, -1)]);
            }
        }
        for j in (1..rows).rev() {
            for i in (1..cols).rev() {
                relax(&mut inward, i, j, [(1, 0), (0, 1), (1, 1), (-1, 1)]);
            }
        }
        let depth: Vec<f32> = inward.iter().map(|d| ROUND * (d * cell).sqrt()).collect();

        // Two skins over one grid. A point on the outline slides out to where
        // the picture's edge really is, so the silhouette is the picture's
        // curve and not a staircase of cells.
        let (mut front, mut back) = (Mesh::default(), Mesh::default());
        let mut vertex = vec![u32::MAX; opacity.len()];
        for j in 0..=rows {
            for i in 0..=cols {
                if !solid(i, j) {
                    continue;
                }
                let (x, y) = point(i, j);
                let (mut sx, mut sy) = (x, y);
                if inward[index(i, j)] == 0.0 && i > 0 && j > 0 && i < cols && j < rows {
                    let (mut dx, mut dy, mut n) = (0.0, 0.0, 0.0);
                    for (di, dj) in [(-1_isize, 0_isize), (1, 0), (0, -1), (0, 1)] {
                        let (ni, nj) = ((i as isize + di) as usize, (j as isize + dj) as usize);
                        if !solid(ni, nj) {
                            let (a, b) = (opacity[index(i, j)], opacity[index(ni, nj)]);
                            let t = if a > EDGE && b <= EDGE { ((a - EDGE) / (a - b).max(1e-3)).clamp(0.0, 1.0) } else { 0.0 };
                            dx += di as f32 * t * cell;
                            dy -= dj as f32 * t * cell;
                            n += 1.0;
                        }
                    }
                    if n > 0.0 {
                        sx += dx / n;
                        sy += dy / n;
                    }
                }
                // The picture is read at the grid point, a little inside the
                // edge: the pixels beyond the edge are transparent white.
                let uv = [((x - left) / metres) / pw as f32, ((HEIGHT - y) / metres + CROWN_ROW) / ph as f32];
                vertex[index(i, j)] = front.positions.len() as u32;
                let z = depth[index(i, j)];
                let (middle, fuller_front, fuller_back) = profile(x, y);
                front.positions.push([sx, sy, middle + z * fuller_front + nose(x, y) * (z / 0.05).min(1.0)]);
                front.uvs.push(uv);
                back.positions.push([sx, sy, middle - z * fuller_back]);
                back.uvs.push(uv);
            }
        }
        for j in 0..rows {
            for i in 0..cols {
                let q = [vertex[index(i, j)], vertex[index(i, j + 1)], vertex[index(i + 1, j + 1)], vertex[index(i + 1, j)]];
                let missing = q.iter().filter(|v| **v == u32::MAX).count();
                if missing == 0 {
                    front.indices.extend_from_slice(&[q[0], q[1], q[2], q[0], q[2], q[3]]);
                    back.indices.extend_from_slice(&[q[0], q[2], q[1], q[0], q[3], q[2]]);
                } else if missing == 1 {
                    // A corner of the outline: half a cell, cut on the slant.
                    let gap = q.iter().position(|v| *v == u32::MAX).unwrap_or(0);
                    let t = [q[(gap + 1) % 4], q[(gap + 2) % 4], q[(gap + 3) % 4]];
                    front.indices.extend_from_slice(&t);
                    back.indices.extend_from_slice(&[t[0], t[2], t[1]]);
                }
            }
        }
        // Ease the outline's points toward their neighbours on the outline:
        // what is left of the cells' staircase goes.
        for _ in 0..2 {
            let before = front.positions.clone();
            for j in 1..rows {
                for i in 1..cols {
                    let v = vertex[index(i, j)];
                    if v == u32::MAX || inward[index(i, j)] != 0.0 {
                        continue;
                    }
                    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
                    for (ni, nj) in [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1), (i - 1, j - 1), (i + 1, j - 1), (i - 1, j + 1), (i + 1, j + 1)] {
                        let w = vertex[index(ni, nj)];
                        if w != u32::MAX && inward[index(ni, nj)] == 0.0 {
                            sx += before[w as usize][0];
                            sy += before[w as usize][1];
                            n += 1.0;
                        }
                    }
                    if n >= 2.0 {
                        let p = before[v as usize];
                        let moved = [0.5 * p[0] + 0.5 * sx / n, 0.5 * p[1] + 0.5 * sy / n];
                        let z = before[v as usize][2];
                        front.positions[v as usize] = [moved[0], moved[1], z];
                        back.positions[v as usize] = [moved[0], moved[1], z];
                    }
                }
            }
        }
        front.compute_normals();
        back.compute_normals();
        let back_picture = washed(&picture);
        Self { front, back, picture, back_picture, cell, cols, left, depth }
    }

    /// The body's half-thickness at a point of its plane; zero outside it.
    #[must_use]
    pub fn depth_at(&self, x: f32, y: f32) -> f32 {
        let (fi, fj) = ((x - self.left) / self.cell, (HEIGHT + self.cell - y) / self.cell);
        if fi < 0.0 || fj < 0.0 {
            return 0.0;
        }
        let (i, j) = (fi as usize, fj as usize);
        if i >= self.cols || (j + 1) * (self.cols + 1) + i + 1 >= self.depth.len() {
            return 0.0;
        }
        let at = |i: usize, j: usize| self.depth[j * (self.cols + 1) + i];
        let (tx, ty) = (fi - i as f32, fj - j as f32);
        (at(i, j) * (1.0 - tx) + at(i + 1, j) * tx) * (1.0 - ty) + (at(i, j + 1) * (1.0 - tx) + at(i + 1, j + 1) * tx) * ty
    }

    /// Where the skin is at a point of the body's plane: `(back, front)`.
    #[must_use]
    pub fn span_at(&self, x: f32, y: f32) -> (f32, f32) {
        let depth = self.depth_at(x, y);
        let (middle, fuller_front, fuller_back) = profile(x, y);
        (middle - depth * fuller_back, middle + depth * fuller_front)
    }

    /// Whether `p` is under the skin, with `margin` to spare.
    #[must_use]
    pub fn inside(&self, p: P, margin: f32) -> bool {
        let (back, front) = self.span_at(p[0], p[1]);
        p[2] > back + margin && p[2] < front - margin
    }
}

/// How many times the wash is spread: about 7 cm of blur.
const WASH: i32 = 7;

/// The picture with its drawing blurred away and its colours kept: what the
/// back of the body wears.
fn washed(picture: &Image) -> Image {
    let (pw, ph) = (picture.width() as usize, picture.height() as usize);
    let px = picture.pixels();
    let (w, h) = (pw / 8, ph / 8);
    // Shrink by eight, counting only what is opaque.
    let mut sum = vec![[0.0_f32; 4]; w * h];
    for y in 0..h * 8 {
        for x in 0..w * 8 {
            let s = &px[(y * pw + x) * 4..(y * pw + x) * 4 + 4];
            let a = f32::from(s[3]) / 255.0;
            let cell = &mut sum[(y / 8) * w + x / 8];
            for c in 0..3 {
                cell[c] += f32::from(s[c]) * a;
            }
            cell[3] += a;
        }
    }
    // Spread it, still weighted by opacity, so the colours run past
    // the outline and nothing transparent bleeds in.
    for _ in 0..WASH {
        let from = sum.clone();
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0_f32; 4];
                for (dx, dy) in [(0_isize, 0_isize), (-1, 0), (1, 0), (0, -1), (0, 1), (-2, 0), (2, 0), (0, -2), (0, 2)] {
                    let (nx, ny) = (x as isize + dx, y as isize + dy);
                    if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                        let s = from[ny as usize * w + nx as usize];
                        for c in 0..4 {
                            acc[c] += s[c];
                        }
                    }
                }
                sum[y * w + x] = acc;
            }
        }
    }
    // Half the picture's size. At the outline it is the picture itself, so
    // the two skins meet without a line; a few centimetres in, the wash.
    let full = 9.0_f32.powi(WASH) * 64.0;
    let (ow, oh) = (pw / 2, ph / 2);
    let mut out = vec![0_u8; ow * oh * 4];
    for y in 0..oh {
        for x in 0..ow {
            let (mut own, mut a) = ([0.0_f32; 3], 0.0_f32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let s = &px[((y * 2 + dy) * pw + x * 2 + dx) * 4..];
                let k = f32::from(s[3]) / 255.0;
                for c in 0..3 {
                    own[c] += f32::from(s[c]) * k;
                }
                a += k;
            }
            // The wash, read between its cells so no cell shows.
            let (fx, fy) = ((x as f32 + 0.5) / 4.0 - 0.5, (y as f32 + 0.5) / 4.0 - 0.5);
            let (x0, y0) = (fx.floor().clamp(0.0, (w - 1) as f32) as usize, fy.floor().clamp(0.0, (h - 1) as f32) as usize);
            let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
            let (tx, ty) = ((fx - x0 as f32).clamp(0.0, 1.0), (fy - y0 as f32).clamp(0.0, 1.0));
            let mut cell = [0.0_f32; 4];
            for c in 0..4 {
                cell[c] = (sum[y0 * w + x0][c] * (1.0 - tx) + sum[y0 * w + x1][c] * tx) * (1.0 - ty)
                    + (sum[y1 * w + x0][c] * (1.0 - tx) + sum[y1 * w + x1][c] * tx) * ty;
            }
            let covered = cell[3] / full;
            let t = ((covered - 0.52) / 0.34).clamp(0.0, 1.0);
            let t = if a < 0.5 { 1.0 } else { t * t * (3.0 - 2.0 * t) };
            for c in 0..3 {
                let front = if a > 1e-3 { own[c] / a } else { 0.0 };
                let wash = if cell[3] > 1e-3 { cell[c] / cell[3] * 0.84 } else { front };
                out[(y * ow + x) * 4 + c] = (front + (wash - front) * t).clamp(0.0, 255.0) as u8;
            }
            out[(y * ow + x) * 4 + 3] = 255;
        }
    }
    let (w, h) = (ow, oh);
    Image::from_rgba8(out, w as u32, h as u32)
}

/// One organ: what it is called, its shape, and how it is drawn.
pub struct Organ {
    /// The database's key for it.
    pub key: &'static str,
    pub color: Color,
    pub glow: f32,
    /// The box its field is sampled in.
    lo: P,
    hi: P,
    /// Its cells, in metres.
    cell: f32,
    field: fn(P) -> f32,
}

impl std::fmt::Debug for Organ {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.key)
    }
}

impl Organ {
    #[must_use]
    pub fn mesh(&self) -> Mesh {
        mesh_of(&self.field, self.lo, self.hi, self.cell)
    }
}

fn brain(p: P) -> f32 {
    let q = [p[0].abs(), p[1], p[2]];
    // Two hemispheres with the fissure between them, the cerebellum under
    // the back, and the stem running down.
    let mut d = ellipsoid(q, [0.024, 1.636, 0.000], [0.030, 0.044, 0.050]);
    d = smin(d, ellipsoid(q, [0.018, 1.596, -0.030], [0.022, 0.017, 0.021]), 0.008);
    d = smin(d, limb(q, [0.0, 1.606, -0.016], [0.0, 1.560, -0.016], 0.011, 0.008), 0.008);
    // The folds: shallow, regular, and only on the cortex.
    let folds = (p[0] * 150.0).sin() * (p[1] * 120.0 + p[2] * 40.0).sin() * (p[2] * 135.0).sin();
    d + 0.0025 * folds * (p[1] - 1.605).clamp(0.0, 0.02) * 50.0
}

fn thyroid(p: P) -> f32 {
    let q = [p[0].abs(), p[1], p[2]];
    let lobe = ellipsoid(q, [0.017, 1.468, 0.026], [0.010, 0.022, 0.009]);
    smin(lobe, limb(q, [0.0, 1.458, 0.031], [0.014, 1.458, 0.029], 0.005, 0.005), 0.006)
}

fn lung(p: P, side: f32) -> f32 {
    let q = [p[0] * side, p[1], p[2]];
    let mut d = ellipsoid(q, [0.076, 1.292, -0.006], [0.056, 0.128, 0.066]);
    // The base sits on the diaphragm, and the inner face leaves room for the
    // heart — more of it on the person's left.
    d = d.max(1.168 - q[1] + (q[0] - 0.07) * 0.25);
    let notch = if side > 0.0 { 0.052 } else { 0.040 };
    d = d.max(notch - len(sub(p, [0.018, 1.238, 0.030])));
    d.max(0.018 - q[0])
}

fn lungs_left(p: P) -> f32 {
    lung(p, 1.0)
}

fn lungs_right(p: P) -> f32 {
    // The windpipe and its fork ride with this side.
    let pipe = tube(p, &[[0.0, 1.445, 0.004], [0.0, 1.365, 0.0]], 0.010);
    let fork = tube(p, &[[0.03, 1.335, -0.004], [0.0, 1.365, 0.0], [-0.03, 1.335, -0.004]], 0.008);
    lung(p, -1.0).min(pipe).min(fork)
}

fn heart(p: P) -> f32 {
    // Ventricles tapering to the apex at the lower left, atria above and
    // behind, and the great vessels leaving the top.
    let mut d = limb(p, [0.008, 1.262, 0.026], [0.050, 1.196, 0.044], 0.040, 0.016);
    d = smin(d, ellipsoid(p, [-0.004, 1.276, 0.012], [0.032, 0.026, 0.026]), 0.012);
    let aorta = tube(p, &[[0.004, 1.288, 0.022], [0.002, 1.326, 0.018], [0.016, 1.338, -0.004], [0.022, 1.318, -0.022]], 0.011);
    let trunk = tube(p, &[[0.022, 1.286, 0.036], [0.034, 1.312, 0.026]], 0.010);
    smin(d, aorta.min(trunk), 0.008)
}

fn liver(p: P) -> f32 {
    // A wedge under the right ribs, thinning to a left lobe past the midline.
    let mut d = ellipsoid(p, [-0.050, 1.128, 0.004], [0.066, 0.046, 0.050]);
    d = smin(d, ellipsoid(p, [0.008, 1.140, 0.028], [0.050, 0.026, 0.038]), 0.02);
    // The underside slopes up toward the left.
    d.max(1.086 + p[0] * 0.22 - p[1])
}

fn gallbladder(p: P) -> f32 {
    limb(p, [-0.058, 1.092, 0.046], [-0.050, 1.060, 0.056], 0.008, 0.014)
}

fn stomach(p: P) -> f32 {
    // A J: the fundus high on the left, the body curving down and across.
    let mut d = ellipsoid(p, [0.058, 1.140, 0.010], [0.034, 0.030, 0.032]);
    d = smin(d, limb(p, [0.058, 1.130, 0.012], [0.042, 1.076, 0.030], 0.032, 0.026), 0.015);
    smin(d, limb(p, [0.042, 1.076, 0.030], [-0.004, 1.064, 0.036], 0.024, 0.012), 0.012)
}

fn spleen(p: P) -> f32 {
    ellipsoid(p, [0.088, 1.118, -0.018], [0.015, 0.038, 0.022])
}

fn pancreas(p: P) -> f32 {
    let head = limb(p, [-0.034, 1.040, 0.004], [-0.020, 1.052, 0.002], 0.019, 0.016);
    let body = limb(p, [-0.020, 1.052, 0.002], [0.040, 1.066, -0.008], 0.014, 0.011);
    let tail = limb(p, [0.040, 1.066, -0.008], [0.082, 1.086, -0.022], 0.011, 0.007);
    smin(smin(head, body, 0.008), tail, 0.008)
}

fn kidney(p: P, side: f32) -> f32 {
    let q = [p[0] * side, p[1], p[2]];
    // A bean: the hollow faces the spine.
    ellipsoid(q, [0.054, 1.052, -0.040], [0.023, 0.046, 0.018]).max(0.016 - len(sub(q, [0.027, 1.052, -0.038])))
}

fn kidney_left(p: P) -> f32 {
    kidney(p, 1.0)
}

fn kidney_right(p: P) -> f32 {
    kidney(p, -1.0)
}

fn intestines(p: P) -> f32 {
    // The large bowel frames the belly: up the right, across, down the left,
    // and in to the rectum.
    const COLON: [P; 8] = [
        [-0.078, 0.884, 0.022],
        [-0.082, 0.990, 0.026],
        [-0.066, 1.012, 0.034],
        [0.066, 1.012, 0.034],
        [0.082, 0.990, 0.026],
        [0.078, 0.900, 0.020],
        [0.036, 0.866, 0.004],
        [0.0, 0.840, -0.026],
    ];
    // The small bowel folds back and forth inside that frame.
    const COILS: [P; 12] = [
        [-0.046, 0.984, 0.046],
        [0.046, 0.980, 0.050],
        [0.050, 0.958, 0.044],
        [-0.046, 0.956, 0.054],
        [-0.050, 0.934, 0.046],
        [0.046, 0.932, 0.054],
        [0.048, 0.910, 0.046],
        [-0.044, 0.908, 0.052],
        [-0.044, 0.888, 0.044],
        [0.040, 0.886, 0.048],
        [0.034, 0.868, 0.040],
        [-0.070, 0.878, 0.030],
    ];
    tube(p, &COLON, 0.019).min(tube(p, &COILS, 0.0125))
}

fn bladder(p: P) -> f32 {
    ellipsoid(p, [0.0, 0.862, 0.040], [0.032, 0.028, 0.028])
}

fn reproductive(p: P) -> f32 {
    ellipsoid(p, [0.0, 0.850, -0.004], [0.026, 0.022, 0.018])
}

/// Where the spine runs at height `y`: curved back behind the chest,
/// forward in the loins, and forward again up the neck.
fn spine_z(y: f32) -> f32 {
    let t = ((y - 0.90) / 0.62).clamp(0.0, 1.0);
    let trunk = -0.050 - 0.012 * (t * std::f32::consts::PI * 1.25 - 0.5).sin();
    let neck = ((y - 1.36) / 0.14).clamp(0.0, 1.0);
    trunk + (-0.020 - trunk) * neck * neck * (3.0 - 2.0 * neck)
}

fn spine(p: P) -> f32 {
    // Twenty-four vertebrae, smaller toward the skull, then the sacrum.
    let step = 0.62 / 24.0;
    let i = ((p[1] - 0.90) / step).floor().clamp(0.0, 23.0);
    let mut d = f32::INFINITY;
    for n in [i - 1.0, i, i + 1.0] {
        if (0.0..24.0).contains(&n) {
            let y = 0.90 + (n + 0.5) * step;
            let r = 0.019 - 0.009 * (n / 23.0);
            d = d.min(ellipsoid(p, [0.0, y, spine_z(y)], [r, step * 0.40, r]));
            // The spinous process, pointing back and down.
            d = d.min(limb(p, [0.0, y, spine_z(y) - r], [0.0, y - 0.006, spine_z(y) - r - r * 0.6], 0.004, 0.003));
        }
    }
    d.min(limb(p, [0.0, 0.900, spine_z(0.90)], [0.0, 0.840, -0.050], 0.024, 0.008))
}

/// Every organ, in drawing order.
pub const ORGANS: &[Organ] = &[
    Organ { key: "brain", color: Color::rgb(232, 172, 168), glow: 0.30, lo: [-0.065, 1.54, -0.065], hi: [0.065, 1.69, 0.06], cell: 0.007, field: brain },
    Organ { key: "thyroid", color: Color::rgb(214, 96, 88), glow: 0.60, lo: [-0.035, 1.44, 0.010], hi: [0.035, 1.495, 0.042], cell: 0.004, field: thyroid },
    Organ { key: "lungs", color: Color::rgb(226, 160, 164), glow: 0.45, lo: [0.0, 1.14, -0.09], hi: [0.14, 1.43, 0.075], cell: 0.011, field: lungs_left },
    Organ { key: "lungs", color: Color::rgb(226, 160, 164), glow: 0.45, lo: [-0.14, 1.14, -0.09], hi: [0.04, 1.46, 0.075], cell: 0.01, field: lungs_right },
    Organ { key: "heart", color: Color::rgb(206, 62, 62), glow: 0.75, lo: [-0.045, 1.17, -0.04], hi: [0.075, 1.36, 0.075], cell: 0.0062, field: heart },
    Organ { key: "liver", color: Color::rgb(150, 62, 48), glow: 0.50, lo: [-0.13, 1.07, -0.06], hi: [0.065, 1.185, 0.08], cell: 0.009, field: liver },
    Organ { key: "liver_gall", color: Color::rgb(118, 176, 110), glow: 0.60, lo: [-0.08, 1.04, 0.03], hi: [-0.03, 1.105, 0.075], cell: 0.005, field: gallbladder },
    Organ { key: "stomach", color: Color::rgb(222, 150, 132), glow: 0.50, lo: [-0.025, 1.04, -0.03], hi: [0.10, 1.18, 0.07], cell: 0.0075, field: stomach },
    Organ { key: "spleen", color: Color::rgb(152, 84, 124), glow: 0.50, lo: [0.07, 1.07, -0.054], hi: [0.114, 1.165, 0.01], cell: 0.007, field: spleen },
    Organ { key: "pancreas", color: Color::rgb(232, 188, 110), glow: 0.55, lo: [-0.06, 1.015, -0.035], hi: [0.095, 1.10, 0.03], cell: 0.006, field: pancreas },
    Organ { key: "kidneys", color: Color::rgb(170, 70, 62), glow: 0.55, lo: [0.022, 1.0, -0.064], hi: [0.082, 1.104, -0.016], cell: 0.006, field: kidney_left },
    Organ { key: "kidneys", color: Color::rgb(170, 70, 62), glow: 0.55, lo: [-0.082, 1.0, -0.064], hi: [-0.022, 1.104, -0.016], cell: 0.006, field: kidney_right },
    Organ { key: "intestines", color: Color::rgb(226, 164, 128), glow: 0.45, lo: [-0.105, 0.81, -0.05], hi: [0.105, 1.04, 0.075], cell: 0.0072, field: intestines },
    Organ { key: "bladder", color: Color::rgb(236, 200, 110), glow: 0.50, lo: [-0.04, 0.828, 0.006], hi: [0.04, 0.896, 0.074], cell: 0.007, field: bladder },
    Organ { key: "reproductive", color: Color::rgb(190, 130, 176), glow: 0.45, lo: [-0.032, 0.824, -0.026], hi: [0.032, 0.876, 0.018], cell: 0.007, field: reproductive },
    Organ { key: "spine", color: Color::rgb(226, 220, 200), glow: 0.35, lo: [-0.03, 0.82, -0.095], hi: [0.03, 1.53, 0.0], cell: 0.0075, field: spine },
];

/// The anatomy a point on the skin belongs to: what a tap there means.
#[must_use]
pub fn region_of(p: P) -> &'static str {
    let (x, y, z) = (p[0], p[1], p[2]);
    let side = x.abs();
    // The arm hangs outside a line from the armpit to the hand.
    let arm = y < 1.40 && side > 0.165 + (1.40 - y) * 0.16;
    if arm {
        return if y > 1.10 { "muscles" } else if y > 0.86 { "bones" } else { "skin" };
    }
    if y > 1.61 {
        "brain"
    } else if y > 1.50 {
        if z < 0.0 {
            "head"
        } else if side > 0.058 {
            "ears"
        } else if y > 1.575 {
            "eyes"
        } else if y < 1.548 {
            "mouth"
        } else {
            "head"
        }
    } else if y > 1.425 {
        if z > 0.0 { "thyroid" } else { "spine" }
    } else if y > 1.165 {
        if z < -0.03 && side < 0.045 {
            "spine"
        } else if z > 0.0 && x > -0.03 && x < 0.07 && y < 1.32 {
            "heart"
        } else {
            "lungs"
        }
    } else if y > 1.02 {
        if z < -0.02 {
            if side < 0.025 { "spine" } else { "kidneys" }
        } else if x < -0.012 {
            "liver"
        } else if x > 0.075 {
            "spleen"
        } else if y > 1.07 {
            "stomach"
        } else {
            "pancreas"
        }
    } else if y > 0.875 {
        if z < -0.04 && side < 0.03 { "spine" } else { "intestines" }
    } else if y > 0.80 {
        if z > 0.0 { "bladder" } else { "reproductive" }
    } else if y > 0.56 {
        "muscles"
    } else if y > 0.10 {
        "bones"
    } else {
        "skin"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_a_body_from_every_side() {
        let body = Body::build();
        let (lo, hi) = body.front.bounds().expect("a surface");
        assert!(lo[1].abs() < 0.03 && (hi[1] - HEIGHT).abs() < 0.03, "heels to crown: {lo:?} {hi:?}");
        // Real depth where a cut-out had none: through the chest, the head,
        // a thigh and an upper arm.
        for (what, x, y, least, most) in [("chest", 0.0, 1.27, 0.19, 0.27), ("head", 0.0, 1.62, 0.16, 0.22), ("thigh", 0.09, 0.70, 0.10, 0.20), ("arm", 0.215, 1.20, 0.05, 0.14)] {
            let (back, front) = body.span_at(x, y);
            let through = front - back;
            assert!((least..=most).contains(&through), "the {what} is {through} m through");
        }
        // Thin at the outline, so front and back close on each other.
        assert!(body.depth_at(0.0, HEIGHT + 0.05) == 0.0 && body.depth_at(0.39, 1.0) == 0.0);
        // A person from the side: the face ahead of the neck, a hollow back
        // above the buttocks, heels behind the ankles and toes in front.
        assert!(body.span_at(0.0, 1.58).1 > body.span_at(0.0, 1.48).1 + 0.02, "the face is ahead of the neck");
        assert!(body.span_at(0.04, 0.92).0 < body.span_at(0.04, 1.06).0 - 0.02, "the buttocks are behind the waist");
        let toes = body.front.positions.iter().filter(|p| p[1] < 0.06).map(|p| p[2]).fold(f32::MIN, f32::max);
        let heels = body.back.positions.iter().filter(|p| p[1] < 0.06).map(|p| p[2]).fold(f32::MAX, f32::min);
        assert!(toes > 0.08 && heels < -0.03, "feet point forward: toes {toes}, heels {heels}");
        // The back has the front's points, and wears no drawing.
        assert_eq!(body.front.positions.len(), body.back.positions.len());
        assert!(body.back_picture.width() <= body.picture.width() / 2);
        let triangles = body.front.triangles() + body.back.triangles();
        assert!((8_000..=20_000).contains(&triangles), "{triangles} triangles");
    }

    #[test]
    fn every_organ_is_under_the_skin() {
        let body = Body::build();
        for organ in ORGANS {
            let mesh = organ.mesh();
            assert!(mesh.triangles() > 40, "{} has a surface ({} triangles)", organ.key, mesh.triangles());
            let out = mesh.positions.iter().filter(|p| !body.inside(**p, 0.003)).count();
            assert_eq!(out, 0, "{}: {out} of {} points reach the skin", organ.key, mesh.positions.len());
        }
    }

    #[test]
    fn the_organs_are_on_the_right_sides() {
        let centre = |key: &str| {
            let (mut sum, mut n) = ([0.0_f32; 3], 0.0_f32);
            for organ in ORGANS.iter().filter(|o| o.key == key) {
                for p in organ.mesh().positions {
                    sum = [sum[0] + p[0], sum[1] + p[1], sum[2] + p[2]];
                    n += 1.0;
                }
            }
            [sum[0] / n, sum[1] / n, sum[2] / n]
        };
        // The person's left is +x.
        assert!(centre("liver")[0] < -0.02, "the liver is on the right");
        assert!(centre("spleen")[0] > 0.08 && centre("stomach")[0] > 0.02, "spleen and stomach on the left");
        assert!(centre("heart")[0] > 0.0 && centre("heart")[0] < 0.04, "the heart, just left of centre");
        assert!(centre("lungs")[0].abs() < 0.02, "a lung each side");
        // Top to bottom.
        let y = |key: &str| centre(key)[1];
        assert!(y("brain") > y("thyroid") && y("thyroid") > y("heart") && y("heart") > y("liver"));
        assert!(y("liver") > y("intestines") && y("intestines") > y("bladder"));
        assert!(centre("kidneys")[2] < -0.03 && centre("spine")[2] < -0.04, "kidneys and spine at the back");
    }

    #[test]
    fn a_tap_anywhere_on_the_skin_names_a_region() {
        let known = [
            "brain", "spine", "heart", "lungs", "liver", "kidneys", "stomach", "intestines", "pancreas", "spleen",
            "thyroid", "reproductive", "bladder", "skin", "bones", "muscles", "eyes", "ears", "mouth", "head",
        ];
        for p in Body::build().front.positions {
            assert!(known.contains(&region_of(p)), "{p:?} -> {}", region_of(p));
        }
        assert_eq!(region_of([0.02, 1.25, 0.10]), "heart");
        assert_eq!(region_of([-0.09, 1.28, 0.09]), "lungs");
        assert_eq!(region_of([-0.07, 1.10, 0.08]), "liver");
        assert_eq!(region_of([0.0, 0.95, 0.09]), "intestines");
        assert_eq!(region_of([0.0, 1.69, 0.0]), "brain");
        assert_eq!(region_of([0.03, 1.59, 0.08]), "eyes");
        assert_eq!(region_of([0.0, 1.20, -0.10]), "spine");
        assert_eq!(region_of([0.30, 0.95, 0.0]), "bones");
    }
}
