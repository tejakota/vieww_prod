//! The figure: a human body and its organs, in three dimensions.
//!
//! The geometry is BodyParts3D — an anatomical atlas in which every muscle,
//! bone and organ is its own mesh — cut down for a phone by
//! `tools/figure/build.py` into `assets/figure/figure.bin`:
//!
//! * the **shell**, what is seen of a person without skin: the outermost
//!   surface of the muscles, tendons, bones and cartilage, and nothing under
//!   it. Muscles carry texture coordinates for [`fibre_texture`];
//! * the **organs**, one mesh per region the database knows. Three are
//!   *layers* — the whole skeleton, the vessels, the nerves — drawn only
//!   when they are what was asked for.
//!
//! Two regions have no mesh in that atlas and are modelled here instead, as
//! signed distance fields at the right place: the thyroid, and a neutral
//! marker for the reproductive organs (the atlas is of a male body; the
//! database's topics are not).
//!
//! Directions are the person's own, who faces `+z`: their left is `+x`. The
//! heels are at `y = 0` and the figure is [`HEIGHT`] tall.
//!
//! BodyParts3D, © The Database Center for Life Science, licensed under
//! CC Attribution-Share Alike 2.1 Japan. The meshes here are adapted from it
//! and are offered under the same licence (`assets/figure/LICENSE.md`).

use std::sync::OnceLock;

use vieww::foundation::{Color, Image};
use vieww_mesh::implicit::smin;
use vieww_mesh::Mesh;

type P = [f32; 3];

/// The figure's height. The heels are at `y = 0`.
pub const HEIGHT: f32 = 1.72;

/// The meshes, as `tools/figure/build.py` wrote them.
const DATA: &[u8] = include_bytes!("../assets/figure/figure.bin");

/// How a region's mesh is drawn: its key, colour, glow.
const LOOKS: &[(&str, Color, f32)] = &[
    ("brain", Color::rgb(232, 172, 168), 0.30),
    ("lungs", Color::rgb(226, 160, 164), 0.45),
    ("heart", Color::rgb(206, 62, 62), 0.75),
    ("liver", Color::rgb(150, 62, 48), 0.50),
    ("liver_gall", Color::rgb(118, 176, 110), 0.60),
    ("stomach", Color::rgb(222, 150, 132), 0.50),
    ("spleen", Color::rgb(152, 84, 124), 0.50),
    ("pancreas", Color::rgb(232, 188, 110), 0.55),
    ("kidneys", Color::rgb(170, 70, 62), 0.55),
    ("intestines", Color::rgb(226, 164, 128), 0.45),
    ("bladder", Color::rgb(236, 200, 110), 0.50),
    ("spine", Color::rgb(226, 220, 200), 0.35),
    ("eyes", Color::rgb(236, 236, 230), 0.40),
    ("ears", Color::rgb(214, 170, 150), 0.35),
    ("mouth", Color::rgb(236, 230, 214), 0.40),
    ("bones", Color::rgb(228, 220, 198), 0.30),
    ("blood", Color::rgb(196, 48, 56), 0.60),
    ("nerves", Color::rgb(240, 214, 110), 0.60),
    ("thyroid", Color::rgb(214, 96, 88), 0.60),
    ("reproductive", Color::rgb(190, 130, 176), 0.45),
];

/// One region's mesh.
pub struct Organ {
    /// The database's key for it.
    pub key: &'static str,
    pub color: Color,
    pub glow: f32,
    /// Drawn only when it is the region asked for.
    pub layer: bool,
    pub mesh: Mesh,
}

impl std::fmt::Debug for Organ {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({} triangles)", self.key, self.mesh.triangles())
    }
}

/// The body and everything in it.
#[derive(Debug)]
pub struct Figure {
    /// The body's surface, for a picture that will be looked at.
    pub shell: Mesh,
    /// The same surface in a third of the triangles, for the frames of a
    /// camera in flight, which are each seen for a sixtieth of a second.
    pub shell_moving: Mesh,
    pub organs: Vec<Organ>,
}

/// Reads `DATA` a field at a time.
struct Reader(usize);

impl Reader {
    fn bytes(&mut self, n: usize) -> &'static [u8] {
        let at = self.0;
        self.0 += n;
        &DATA[at..at + n]
    }

    fn u8(&mut self) -> u8 {
        self.bytes(1)[0]
    }

    fn u16(&mut self) -> u16 {
        let b = self.bytes(2);
        u16::from_le_bytes([b[0], b[1]])
    }

    fn u32(&mut self) -> u32 {
        let b = self.bytes(4);
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }

    fn f32(&mut self) -> f32 {
        f32::from_bits(self.u32())
    }

    /// The next mesh: its key, whether it is a layer, and its geometry.
    fn mesh(&mut self) -> (&'static str, bool, Mesh) {
        let len = usize::from(self.u8());
        let key = std::str::from_utf8(self.bytes(len)).unwrap_or("");
        let layer = self.u8() != 0;
        let textured = self.u8() != 0;
        let (vertices, triangles) = (self.u32() as usize, self.u32() as usize);
        let lo = [self.f32(), self.f32(), self.f32()];
        let hi = [self.f32(), self.f32(), self.f32()];
        let mut mesh = Mesh::default();
        mesh.positions.reserve(vertices);
        for _ in 0..vertices {
            let q = [self.u16(), self.u16(), self.u16()];
            mesh.positions.push([0, 1, 2].map(|a| lo[a] + (hi[a] - lo[a]) * f32::from(q[a]) / 65535.0));
        }
        if textured {
            mesh.uvs.reserve(vertices);
            for _ in 0..vertices {
                let (u, v) = (self.f32(), self.f32());
                mesh.uvs.push([u, v * FIBRE_SCALE]);
            }
        }
        mesh.indices.reserve(triangles * 3);
        for _ in 0..triangles * 3 {
            let i = if vertices > 65535 { self.u32() } else { u32::from(self.u16()) };
            mesh.indices.push(i);
        }
        mesh.compute_normals();
        (key, layer, mesh)
    }
}

impl Figure {
    /// Read the meshes, and model the two the atlas does not have.
    ///
    /// # Panics
    ///
    /// If the embedded file is not what `build.py` writes, which a test
    /// would catch.
    #[must_use]
    pub fn load() -> Self {
        let mut reader = Reader(0);
        assert_eq!(reader.bytes(8), b"SOMAFIG1", "assets/figure/figure.bin");
        let count = reader.u32();
        let (mut shell, mut shell_moving) = (Mesh::default(), Mesh::default());
        let mut organs = Vec::new();
        for _ in 0..count {
            let (key, layer, mesh) = reader.mesh();
            if key == "shell" {
                shell = mesh;
            } else if key == "shell_moving" {
                shell_moving = mesh;
            } else if let Some(&(key, color, glow)) = LOOKS.iter().find(|look| look.0 == key) {
                organs.push(Organ { key, color, glow, layer, mesh });
            }
        }
        for (key, field, lo, hi, cell) in [
            ("thyroid", thyroid as fn(P) -> f32, [-0.04, 1.42, 0.0], [0.04, 1.49, 0.045], 0.0035),
            ("reproductive", reproductive, [-0.035, 0.84, -0.075], [0.035, 0.90, -0.02], 0.006),
        ] {
            let &(key, color, glow) = LOOKS.iter().find(|look| look.0 == key).expect("a look for every modelled organ");
            organs.push(Organ { key, color, glow, layer: false, mesh: mesh_of(&field, lo, hi, cell) });
        }
        Self { shell, shell_moving, organs }
    }
}

/// The texture's `v` is across a muscle's fibres: the file counts it in
/// 11 mm, and one height of the texture is 4.5 cm of muscle, so its lines are
/// a few millimetres apart — fine enough to read as fibre close up, coarse
/// enough not to shimmer when the whole figure is on screen.
const FIBRE_SCALE: f32 = 0.011 / 0.045;

/// The shell's texture. Left half: three reds of muscle, each running from
/// belly to tendon left to right, with fibres drawn as lines along `u` (so
/// they repeat down `v`). Right half: eight flat columns, named below.
#[must_use]
pub fn fibre_texture() -> Image {
    const W: usize = 240;
    const H: usize = 64;
    // A pale figure, like a plaster study cast: the muscles are told apart
    // by their shape, their fibres and a little shade, not by the colour of
    // flesh. A red, skinless body is accurate and, to most people opening a
    // health app, frightening.
    const BELLY: [[f32; 3]; 3] = [[196.0, 199.0, 206.0], [205.0, 208.0, 214.0], [186.0, 190.0, 198.0]];
    const TENDON: [f32; 3] = [224.0, 224.0, 222.0];
    const FLAT: [[f32; 3]; 8] = [
        [224.0, 224.0, 222.0], // tendon
        [236.0, 234.0, 226.0], // bone
        [222.0, 228.0, 234.0], // cartilage
        [246.0, 246.0, 242.0], // tooth
        [244.0, 245.0, 246.0], // the white of the eye
        [120.0, 132.0, 150.0], // the iris
        [214.0, 214.0, 220.0], // gum
        [212.0, 215.0, 222.0], // the ear
    ];
    // Fibres: a fixed, irregular run of lighter and darker lines.
    let line = |y: usize| {
        let t = y as f32 / H as f32 * std::f32::consts::TAU;
        1.0 + 0.028 * (t * 3.0).sin() + 0.02 * (t * 7.0 + 1.3).sin() + 0.01 * (t * 13.0 + 0.4).sin()
    };
    let mut px = vec![0_u8; W * H * 4];
    for y in 0..H {
        for x in 0..W {
            let rgb = if x < W / 2 {
                let band = x / (W / 6);
                let t = (x % (W / 6)) as f32 / (W / 6 - 1) as f32;
                // Belly to tendon, eased, with the fibres fading as it pales.
                let t = t * t * (3.0 - 2.0 * t);
                let fibre = 1.0 + (line(y) - 1.0) * (1.0 - 0.6 * t);
                [0, 1, 2].map(|c| (BELLY[band][c] + (TENDON[c] - BELLY[band][c]) * t) * fibre)
            } else {
                FLAT[(x - W / 2) / (W / 16)]
            };
            let at = (y * W + x) * 4;
            for c in 0..3 {
                px[at + c] = rgb[c].clamp(0.0, 255.0) as u8;
            }
            px[at + 3] = 255;
        }
    }
    Image::from_rgba8(px, W as u32, H as u32)
}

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

/// The thyroid: a lobe each side of the windpipe, joined across its front.
fn thyroid(p: P) -> f32 {
    let q = [p[0].abs(), p[1], p[2]];
    let lobe = ellipsoid(q, [0.019, 1.456, 0.020], [0.009, 0.022, 0.010]);
    smin(lobe, limb(q, [0.0, 1.448, 0.034], [0.016, 1.450, 0.028], 0.005, 0.005), 0.006)
}

/// The reproductive organs' place: low in the pelvis, behind the bladder.
fn reproductive(p: P) -> f32 {
    ellipsoid(p, [0.0, 0.868, -0.048], [0.024, 0.020, 0.017])
}

/// Where each region lies, for [`region_of`]: the box that holds the middle
/// nine tenths of its mesh along each axis, so a thin part that runs far
/// (the gullet above the stomach, the ureters under the kidneys) does not
/// claim what it passes.
fn boxes() -> &'static [(&'static str, P, P)] {
    static BOXES: OnceLock<Vec<(&'static str, P, P)>> = OnceLock::new();
    BOXES.get_or_init(|| {
        Figure::load()
            .organs
            .iter()
            .filter(|o| !o.layer)
            .map(|o| {
                let mut lo = [0.0; 3];
                let mut hi = [0.0; 3];
                for a in 0..3 {
                    let mut along: Vec<f32> = o.mesh.positions.iter().map(|p| p[a]).collect();
                    along.sort_by(f32::total_cmp);
                    lo[a] = along[along.len() / 20];
                    hi[a] = along[along.len() - 1 - along.len() / 20];
                }
                (o.key, lo, hi)
            })
            .collect()
    })
}

/// The anatomy a point on the body's surface belongs to: what a tap there
/// means. The limbs and the head go by where the point is; on the trunk it is
/// the organ that lies under it.
#[must_use]
pub fn region_of(p: P) -> &'static str {
    let (x, y, z) = (p[0], p[1], p[2]);
    let side = x.abs();
    let under = |key: &str, margin: f32| {
        boxes().iter().any(|(k, lo, hi)| {
            *k == key && x > lo[0] - margin && x < hi[0] + margin && y > lo[1] - margin && y < hi[1] + margin
        })
    };
    // The arm hangs outside a line from the armpit to the hand.
    if y < 1.42 && side > 0.185 + (1.42 - y) * 0.07 {
        return if y > 1.12 { "muscles" } else if y > 0.88 { "bones" } else { "skin" };
    }
    if y < 0.80 {
        return if y > 0.56 { "muscles" } else if y > 0.10 { "bones" } else { "skin" };
    }
    if y > 1.50 {
        return if side > 0.066 && under("ears", 0.01) {
            "ears"
        } else if z < 0.0 {
            if y > 1.56 { "brain" } else { "head" }
        } else if under("eyes", 0.008) {
            "eyes"
        } else if under("mouth", 0.0) && y < 1.565 {
            "mouth"
        } else if y > 1.635 {
            "brain"
        } else {
            "head"
        };
    }
    if y > 1.425 {
        return if z > 0.0 { "thyroid" } else { "spine" };
    }
    if z < -0.03 {
        // The back.
        return if side < 0.035 {
            "spine"
        } else if under("kidneys", 0.01) {
            "kidneys"
        } else if under("lungs", 0.0) {
            "lungs"
        } else {
            "muscles"
        };
    }
    // The front of the trunk: the organ under the point, the nearer the
    // surface or the smaller first.
    for key in ["bladder", "heart", "spleen", "stomach", "liver", "pancreas", "intestines", "lungs"] {
        if under(key, 0.0) {
            return key;
        }
    }
    if y < 0.90 { "reproductive" } else { "muscles" }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn centre(mesh: &Mesh) -> P {
        let n = mesh.positions.len() as f32;
        let sum = mesh.positions.iter().fold([0.0_f32; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
        [sum[0] / n, sum[1] / n, sum[2] / n]
    }

    #[test]
    fn it_is_a_body_from_every_side() {
        let figure = Figure::load();
        let (lo, hi) = figure.shell.bounds().expect("a surface");
        assert!(lo[1].abs() < 0.03 && (hi[1] - HEIGHT).abs() < 0.03, "heels to crown: {lo:?} {hi:?}");
        // As deep as a person is, not a cut-out: front to back at the chest,
        // and the feet point forward.
        let chest: Vec<f32> = figure.shell.positions.iter().filter(|p| (p[1] - 1.30).abs() < 0.02 && p[0].abs() < 0.1).map(|p| p[2]).collect();
        let (back, front) = chest.iter().fold((f32::MAX, f32::MIN), |(lo, hi), z| (lo.min(*z), hi.max(*z)));
        assert!((0.19..0.30).contains(&(front - back)), "the chest is {} m through", front - back);
        let toes = figure.shell.positions.iter().filter(|p| p[1] < 0.05).map(|p| p[2]).fold(f32::MIN, f32::max);
        assert!(toes > 0.10, "toes at {toes}");
        // Every vertex is used, every triangle is in range, and the muscles
        // can be textured.
        assert_eq!(figure.shell.uvs.len(), figure.shell.positions.len());
        assert_eq!(figure.shell.normals.len(), figure.shell.positions.len());
        assert!(figure.shell.indices.iter().all(|i| (*i as usize) < figure.shell.positions.len()));
        assert!(figure.shell.uvs.iter().all(|uv| (0.0..=1.0).contains(&uv[0])));
        // The moving shell is the same body, in fewer triangles.
        let (mlo, mhi) = figure.shell_moving.bounds().expect("a surface");
        assert!((0..3).all(|a| (mlo[a] - lo[a]).abs() < 0.02 && (mhi[a] - hi[a]).abs() < 0.02), "{mlo:?} {mhi:?}");
        assert!(figure.shell_moving.triangles() * 2 < figure.shell.triangles());
        assert_eq!(figure.shell_moving.uvs.len(), figure.shell_moving.positions.len());
    }

    #[test]
    fn every_region_the_look_table_names_has_a_mesh_inside_the_body() {
        let figure = Figure::load();
        let (lo, hi) = figure.shell.bounds().expect("a surface");
        for (key, _, _) in LOOKS {
            let organ = figure.organs.iter().find(|o| o.key == *key).unwrap_or_else(|| panic!("no mesh for {key}"));
            assert!(organ.mesh.triangles() > 40, "{organ:?}");
            let (olo, ohi) = organ.mesh.bounds().expect("a surface");
            for a in 0..3 {
                assert!(olo[a] > lo[a] - 0.005 && ohi[a] < hi[a] + 0.005, "{key} leaves the body on axis {a}: {olo:?} {ohi:?}");
            }
        }
        let layers: Vec<&str> = figure.organs.iter().filter(|o| o.layer).map(|o| o.key).collect();
        assert_eq!(layers, ["bones", "blood", "nerves"]);
    }

    #[test]
    fn the_organs_are_on_the_right_sides() {
        let figure = Figure::load();
        let at = |key: &str| centre(&figure.organs.iter().find(|o| o.key == key).expect(key).mesh);
        // The person's left is +x.
        // The liver reaches across the midline; most of it is on the right.
        assert!(at("liver")[0] < -0.008, "the liver is on the right: {:?}", at("liver"));
        assert!(at("spleen")[0] > 0.05 && at("stomach")[0] > 0.02, "spleen and stomach on the left");
        assert!(at("heart")[0] > 0.0 && at("heart")[0] < 0.05, "the heart, just left of centre");
        assert!(at("lungs")[0].abs() < 0.03, "a lung each side");
        // Top to bottom.
        let y = |key: &str| at(key)[1];
        assert!(y("brain") > y("thyroid") && y("thyroid") > y("heart") && y("heart") > y("liver"));
        assert!(y("liver") > y("intestines") && y("intestines") > y("bladder"));
        assert!(at("kidneys")[2] < 0.0 && at("spine")[2] < -0.02, "kidneys and spine at the back");
        // The modelled thyroid sits on the real windpipe.
        let lungs = &figure.organs.iter().find(|o| o.key == "lungs").expect("lungs").mesh;
        let windpipe_top = lungs.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert!((at("thyroid")[1] - windpipe_top).abs() < 0.04, "thyroid at {}, windpipe top {windpipe_top}", at("thyroid")[1]);
    }

    #[test]
    fn a_tap_anywhere_on_the_body_names_a_region() {
        let known = [
            "brain", "spine", "heart", "lungs", "liver", "kidneys", "stomach", "intestines", "pancreas", "spleen",
            "thyroid", "reproductive", "bladder", "skin", "bones", "muscles", "eyes", "ears", "mouth", "head",
        ];
        for p in &Figure::load().shell.positions {
            assert!(known.contains(&region_of(*p)), "{p:?} -> {}", region_of(*p));
        }
        assert_eq!(region_of([0.03, 1.30, 0.11]), "heart");
        assert_eq!(region_of([-0.09, 1.34, 0.10]), "lungs");
        assert_eq!(region_of([-0.07, 1.16, 0.10]), "liver");
        assert_eq!(region_of([0.0, 0.95, 0.10]), "intestines");
        assert_eq!(region_of([0.0, 1.69, 0.0]), "brain");
        assert_eq!(region_of([0.03, 1.60, 0.08]), "eyes");
        assert_eq!(region_of([0.0, 1.20, -0.10]), "spine");
        assert_eq!(region_of([0.30, 0.95, 0.0]), "bones");
    }

    #[test]
    fn the_texture_runs_from_muscle_to_tendon() {
        let image = fibre_texture();
        let px = image.pixels();
        let at = |x: usize, y: usize| &px[(y * image.width() as usize + x) * 4..][..3];
        // Pale, and no redder than it is blue: not the colour of flesh.
        assert!(at(1, 0).iter().all(|c| *c > 170) && at(1, 0)[0] <= at(1, 0)[2], "belly is pale: {:?}", at(1, 0));
        assert!(at(38, 0)[1] > at(1, 0)[1], "tendon is paler still: {:?}", at(38, 0));
        assert!((0..64).any(|y| at(1, y) != at(1, 0)), "fibres vary down the texture");
        assert!((0..64).all(|y| at(150, y) == at(150, 0)), "bone is flat");
    }
}
