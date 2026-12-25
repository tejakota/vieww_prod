//! The figure: a human body and its organs, modelled in three dimensions.
//!
//! Nothing here comes from a picture. The body is a signed distance field —
//! rounded limbs, a ribcage, a skull, blended where they meet — and the mesh
//! is that field's surface, so it is a body from the front, the side, the
//! back and above. Each organ is a field of its own, in the same space, at
//! its real place and size against a 1.72 m person. [`inside`] is the test
//! that keeps them honest: every organ vertex lies under the skin.
//!
//! Directions are the person's own, who faces `+z`: their left is `+x`, so
//! the heart leans to `+x` and the liver sits at `−x`, the way a clinician's
//! diagram shows someone facing you.

use vieww::foundation::Color;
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

/// `smin`'s opposite: the smooth intersection, for carving.
fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

/// The trunk's outline: at each height, its half-width, its half-depth, and
/// how far back its middle sits. From between the thighs to the neck.
const TRUNK: [(f32, f32, f32, f32); 12] = [
    (0.70, 0.040, 0.050, -0.004),
    (0.79, 0.124, 0.092, -0.006),
    (0.86, 0.150, 0.102, -0.008),
    (0.93, 0.157, 0.104, -0.008),
    (1.02, 0.146, 0.098, -0.002),
    (1.10, 0.140, 0.096, 0.000),
    (1.20, 0.152, 0.104, -0.004),
    (1.30, 0.166, 0.112, -0.010),
    (1.365, 0.168, 0.104, -0.014),
    (1.405, 0.142, 0.086, -0.016),
    (1.44, 0.098, 0.066, -0.016),
    (1.48, 0.050, 0.052, -0.014),
];

/// A smooth curve through the outline's points: no flat rings at the keys.
fn outline(y: f32) -> (f32, f32, f32) {
    let n = TRUNK.len();
    let i = TRUNK.windows(2).position(|w| y <= w[1].0).unwrap_or(n - 2);
    let at = |k: isize| TRUNK[(i as isize + k).clamp(0, n as isize - 1) as usize];
    let (p0, p1, p2, p3) = (at(-1), at(0), at(1), at(2));
    let t = ((y - p1.0) / (p2.0 - p1.0)).clamp(0.0, 1.0);
    // Catmull-Rom, with tangents scaled for the uneven spacing.
    let curve = |v0: f32, v1: f32, v2: f32, v3: f32| {
        let h = p2.0 - p1.0;
        let m1 = if p2.0 > p0.0 { (v2 - v0) / (p2.0 - p0.0) * h } else { 0.0 };
        let m2 = if p3.0 > p1.0 { (v3 - v1) / (p3.0 - p1.0) * h } else { 0.0 };
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * v1 + (t3 - 2.0 * t2 + t) * m1 + (-2.0 * t3 + 3.0 * t2) * v2 + (t3 - t2) * m2
    };
    (curve(p0.1, p1.1, p2.1, p3.1), curve(p0.2, p1.2, p2.2, p3.2), curve(p0.3, p1.3, p2.3, p3.3))
}

/// The trunk: an ellipse at every height, following [`TRUNK`].
fn trunk(p: P) -> f32 {
    let (bottom, top) = (TRUNK[0].0, TRUNK[TRUNK.len() - 1].0);
    let (w, d, c) = outline(p[1].clamp(bottom, top));
    let e = ((p[0] / w).powi(2) + ((p[2] - c) / d).powi(2)).sqrt();
    let radial = (e - 1.0) * w.min(d);
    // Rounded off above and below.
    let over = (p[1] - top).max(bottom - p[1]).max(0.0);
    (radial.max(0.0).powi(2) + over * over).sqrt() + radial.min(0.0)
}

/// The body, as a distance: negative inside the skin.
#[must_use]
pub fn body(p: P) -> f32 {
    // One side is modelled; the other is its mirror.
    let p = [p[0].abs(), p[1], p[2]];

    // Head: a skull, a jaw and chin, a brow, a nose, lips, an ear, and the
    // hollow of an eye.
    let mut d = ellipsoid(p, [0.0, 1.630, -0.008], [0.074, 0.090, 0.090]);
    d = smin(d, ellipsoid(p, [0.0, 1.562, 0.018], [0.054, 0.054, 0.060]), 0.035);
    d = smin(d, ellipsoid(p, [0.026, 1.640, 0.068], [0.030, 0.010, 0.014]), 0.02);
    d = smin(d, limb(p, [0.0, 1.626, 0.076], [0.0, 1.590, 0.094], 0.007, 0.011), 0.014);
    d = smin(d, ellipsoid(p, [0.0, 1.566, 0.074], [0.020, 0.008, 0.010]), 0.012);
    d = smin(d, ellipsoid(p, [0.077, 1.606, -0.010], [0.007, 0.027, 0.015]), 0.008);
    d = smax(d, 0.011 - len(sub(p, [0.030, 1.622, 0.090])), 0.014);
    // Neck, then the trunk.
    d = smin(d, limb(p, [0.0, 1.545, -0.014], [0.0, 1.45, -0.016], 0.046, 0.050), 0.025);
    d = smin(d, trunk(p), 0.035);

    // Arm: held a little away from the side, palm in. Joints meet at one
    // radius, so nothing swells where the bones change.
    let (shoulder, elbow, wrist) = ([0.200, 1.362, -0.016], [0.262, 1.100, -0.022], [0.316, 0.862, 0.014]);
    let mut a = limb(p, shoulder, elbow, 0.050, 0.040).min(limb(p, elbow, wrist, 0.040, 0.025));
    a = smin(a, ellipsoid(p, [0.190, 1.356, -0.016], [0.054, 0.062, 0.055]), 0.045);
    a = smin(a, ellipsoid(p, [0.282, 1.010, -0.012], [0.033, 0.080, 0.034]), 0.035);
    a = smin(a, ellipsoid(p, [0.332, 0.784, 0.028], [0.020, 0.074, 0.034]), 0.02);
    d = smin(d, a, 0.03);

    // Leg: thigh, knee, calf, ankle, foot.
    let (hip, knee, ankle) = ([0.084, 0.830, -0.006], [0.092, 0.490, 0.002], [0.092, 0.078, -0.018]);
    let mut l = limb(p, hip, knee, 0.084, 0.054).min(limb(p, knee, ankle, 0.054, 0.033));
    l = smin(l, ellipsoid(p, [0.092, 0.494, 0.010], [0.043, 0.048, 0.044]), 0.04);
    l = smin(l, ellipsoid(p, [0.092, 0.340, -0.026], [0.048, 0.110, 0.050]), 0.03);
    l = smin(l, limb(p, [0.092, 0.036, -0.028], [0.102, 0.026, 0.118], 0.035, 0.026), 0.025);
    // Soles on the ground: nothing below the floor.
    l = l.max(-p[1]);
    smin(d, l, 0.055)
}

/// Whether `p` is inside the skin, with `margin` to spare.
#[must_use]
pub fn inside(p: P, margin: f32) -> bool {
    body(p) < -margin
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

/// The body's cells, in metres.
const BODY_CELL: f32 = 0.019;
/// The head's: its features are small.
const HEAD_CELL: f32 = 0.0075;
/// Where the head's finer mesh takes over: a whole number of body cells up.
const COLLAR: f32 = -0.008 + 78.0 * BODY_CELL;

/// The body's surface, as the app draws it: everything below the collar in
/// 2 cm cells, and the head in cells under 1 cm. Both sample one field, and
/// the head starts two cells lower, so they overlap on the neck.
#[must_use]
pub fn body_meshes() -> [Mesh; 2] {
    let body_cells = [(0.80 / BODY_CELL).ceil() as usize, 78, (0.34 / BODY_CELL).ceil() as usize];
    // Under the head's mesh the body's draws a few millimetres in, so the
    // finer one is what is seen where both are.
    let tucked = |p: P| body(p) + 0.004 * ((p[1] - (COLLAR - 3.0 * BODY_CELL)) / BODY_CELL).clamp(0.0, 1.0);
    [
        surface(&tucked, [-0.40, -0.008, -0.17], body_cells, BODY_CELL),
        mesh_of(&body, [-0.105, COLLAR - 2.0 * BODY_CELL, -0.12], [0.105, HEIGHT + 0.02, 0.12], HEAD_CELL),
    ]
}

/// The whole surface at one cell size, for tests.
#[must_use]
pub fn body_mesh(step: f32) -> Mesh {
    mesh_of(&body, [-0.40, -0.01, -0.17], [0.40, HEIGHT + 0.02, 0.17], step)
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
    let mut d = ellipsoid(q, [0.027, 1.642, -0.008], [0.035, 0.050, 0.070]);
    d = smin(d, ellipsoid(q, [0.020, 1.593, -0.048], [0.026, 0.020, 0.026]), 0.008);
    d = smin(d, limb(q, [0.0, 1.606, -0.022], [0.0, 1.560, -0.020], 0.011, 0.008), 0.008);
    // The folds: shallow, regular, and only on the cortex.
    let folds = (p[0] * 150.0).sin() * (p[1] * 120.0 + p[2] * 40.0).sin() * (p[2] * 135.0).sin();
    d + 0.0025 * folds * (p[1] - 1.60).clamp(0.0, 0.02) * 50.0
}

fn thyroid(p: P) -> f32 {
    let q = [p[0].abs(), p[1], p[2]];
    let lobe = ellipsoid(q, [0.017, 1.468, 0.026], [0.010, 0.022, 0.009]);
    smin(lobe, limb(q, [0.0, 1.458, 0.031], [0.014, 1.458, 0.029], 0.005, 0.005), 0.006)
}

fn lung(p: P, side: f32) -> f32 {
    let q = [p[0] * side, p[1], p[2]];
    let mut d = ellipsoid(q, [0.076, 1.292, -0.008], [0.056, 0.128, 0.072]);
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
    let mut d = ellipsoid(p, [-0.052, 1.128, 0.008], [0.070, 0.046, 0.062]);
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
    ellipsoid(p, [0.092, 1.118, -0.022], [0.016, 0.040, 0.026])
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
    ellipsoid(q, [0.056, 1.052, -0.044], [0.023, 0.046, 0.018]).max(0.016 - len(sub(q, [0.029, 1.052, -0.042])))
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
    Organ { key: "brain", color: Color::rgb(232, 172, 168), glow: 0.30, lo: [-0.075, 1.54, -0.09], hi: [0.075, 1.70, 0.075], cell: 0.007, field: brain },
    Organ { key: "thyroid", color: Color::rgb(214, 96, 88), glow: 0.60, lo: [-0.035, 1.44, 0.010], hi: [0.035, 1.495, 0.042], cell: 0.004, field: thyroid },
    Organ { key: "lungs", color: Color::rgb(226, 160, 164), glow: 0.45, lo: [0.0, 1.14, -0.09], hi: [0.14, 1.43, 0.075], cell: 0.011, field: lungs_left },
    Organ { key: "lungs", color: Color::rgb(226, 160, 164), glow: 0.45, lo: [-0.14, 1.14, -0.09], hi: [0.04, 1.46, 0.075], cell: 0.01, field: lungs_right },
    Organ { key: "heart", color: Color::rgb(206, 62, 62), glow: 0.75, lo: [-0.045, 1.17, -0.04], hi: [0.075, 1.36, 0.075], cell: 0.0062, field: heart },
    Organ { key: "liver", color: Color::rgb(150, 62, 48), glow: 0.50, lo: [-0.13, 1.07, -0.06], hi: [0.065, 1.185, 0.08], cell: 0.009, field: liver },
    Organ { key: "liver_gall", color: Color::rgb(118, 176, 110), glow: 0.60, lo: [-0.08, 1.04, 0.03], hi: [-0.03, 1.105, 0.075], cell: 0.005, field: gallbladder },
    Organ { key: "stomach", color: Color::rgb(222, 150, 132), glow: 0.50, lo: [-0.025, 1.04, -0.03], hi: [0.10, 1.18, 0.07], cell: 0.0075, field: stomach },
    Organ { key: "spleen", color: Color::rgb(152, 84, 124), glow: 0.50, lo: [0.07, 1.07, -0.054], hi: [0.114, 1.165, 0.01], cell: 0.007, field: spleen },
    Organ { key: "pancreas", color: Color::rgb(232, 188, 110), glow: 0.55, lo: [-0.06, 1.015, -0.035], hi: [0.095, 1.10, 0.03], cell: 0.006, field: pancreas },
    Organ { key: "kidneys", color: Color::rgb(170, 70, 62), glow: 0.55, lo: [0.024, 1.0, -0.068], hi: [0.084, 1.104, -0.02], cell: 0.006, field: kidney_left },
    Organ { key: "kidneys", color: Color::rgb(170, 70, 62), glow: 0.55, lo: [-0.084, 1.0, -0.068], hi: [-0.024, 1.104, -0.02], cell: 0.006, field: kidney_right },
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
        let mesh = body_mesh(0.024);
        let (lo, hi) = mesh.bounds().expect("a surface");
        assert!(lo[1].abs() < 0.03 && (hi[1] - HEIGHT).abs() < 0.03, "heels to crown: {lo:?} {hi:?}");
        // Real depth everywhere a slab would have none: front to back at the
        // chest, the head and the thigh.
        for (at, least) in [([0.0, 1.27], 0.19), ([0.0, 1.62], 0.16), ([0.09, 0.70], 0.13)] {
            let front = (0..200).map(|i| i as f32 * 0.002).find(|z| body([at[0], at[1], *z]) > 0.0).unwrap();
            let back = (0..200).map(|i| i as f32 * 0.002).find(|z| body([at[0], at[1], -*z]) > 0.0).unwrap();
            assert!(front + back > least, "{at:?} is {} deep", front + back);
        }
        // And it is the same person seen from behind: mirrored left to right.
        for p in [[0.1, 1.3, 0.05], [0.25, 1.1, -0.02], [0.09, 0.3, 0.0]] {
            assert!((body(p) - body([-p[0], p[1], p[2]])).abs() < 1e-6);
        }
    }

    #[test]
    fn every_organ_is_under_the_skin() {
        for organ in ORGANS {
            let mesh = organ.mesh();
            assert!(mesh.triangles() > 40, "{} has a surface ({} triangles)", organ.key, mesh.triangles());
            let out = mesh.positions.iter().filter(|p| !inside(**p, 0.004)).count();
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
        for p in body_mesh(0.03).positions {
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
