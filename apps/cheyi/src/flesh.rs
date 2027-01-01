//! The hand, in the flesh: a rigged model of a human hand, drawn live.
//!
//! The shape and its twenty-five joints are the WebXR input profiles' generic
//! hand (MIT, `assets/hand/`). Everything that makes it look alive is made
//! here from the shape itself: creases where it bends, the lines of the palm,
//! nails that grow out of a fold of it, blood under the skin, gorintaku, bangles.
//!
//! # Why a renderer of its own
//!
//! `vieww-3d` draws any scene; this draws one object, sixty times a second,
//! on a phone's processor. So it does what one hand needs and nothing else:
//! skin that light goes a little way into, a soft shadow from the key light,
//! and darkness where fingers come close ([`Occluder`]s: each bone is a
//! capsule, and how much of the sky a capsule hides has a formula).

use std::sync::OnceLock;

use vieww_3d::skin::{deform, SkinnedMesh, Skinning};
use vieww_3d::{Mat4, Quat, Vec3};
use vieww_mesh::Mesh;

/// How a hand is bent: degrees, and a scale at the end.
///
/// For the first to the little finger, three each: how far it is bent at the
/// knuckle, at the two joints after it, and to the side. Then the thumb:
/// across the palm, away from it, rolled, and bent at its two joints. Then
/// the whole hand: turned, nodded and tilted.
pub const N: usize = 4 * 3 + 5 + 4;
pub(crate) const THUMB: usize = 12;
pub(crate) const YAW: usize = 17;
pub(crate) const PITCH: usize = 18;
pub(crate) const ROLL: usize = 19;
pub(crate) const SCALE: usize = 20;

/// Whose hand it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Build {
    /// Slim, with bangles.
    #[default]
    Woman,
    /// Broad, with thicker fingers and stronger tendons, and a steel kada.
    Man,
}

/// How one hand looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Skin {
    pub build: Build,
    /// Linear colour of the back of the hand; the palm is worked out from it.
    pub tone: [f32; 3],
    /// Gorintaku: stained fingertips and a moon in the palm.
    pub henna: bool,
}

/// Five to choose from, light to deep.
pub const TONES: [[f32; 3]; 5] = [
    [0.80, 0.52, 0.39],
    [0.66, 0.375, 0.245],
    [0.49, 0.25, 0.145],
    [0.29, 0.135, 0.075],
    [0.135, 0.060, 0.035],
];

const BONES: usize = 25;
/// Which joint each hangs from.
const PARENT: [usize; BONES] = [0, 0, 1, 2, 3, 0, 5, 6, 7, 8, 0, 10, 11, 12, 13, 0, 15, 16, 17, 18, 0, 20, 21, 22, 23];
/// The first joint after the palm of each finger, thumb first.
const KNUCKLE: [usize; 5] = [2, 6, 11, 16, 21];

struct Model {
    skin: SkinnedMesh,
    /// Vertices past this are worn, and not skin.
    flesh: usize,
    /// 0 skin, 1 gold, 2 glass, 3 steel, 4 nail; one per vertex.
    stuff: Vec<u8>,
    /// From a joint to the one it hangs from, at rest.
    hung: [Mat4; BONES],
    /// From the model's space to one with fingers up and the palm forward.
    face: Mat4,
}

/// What is painted on the skin, one byte each: relief, blush, henna, and
/// how much of a palm it is.
struct Marks {
    side: usize,
    texel: Vec<[u8; 4]>,
}

/// Each hand twice: as fine as it gets, for a still one, and with a quarter
/// of the triangles, for one that is moving. What is painted on it is shared.
static MODELS: [OnceLock<Model>; 2] = [OnceLock::new(), OnceLock::new()];
static LIGHT: [OnceLock<Model>; 2] = [OnceLock::new(), OnceLock::new()];
static MARKS: [OnceLock<Marks>; 2] = [OnceLock::new(), OnceLock::new()];

fn model(build: Build) -> &'static Model {
    MODELS[build as usize].get_or_init(|| load(build, true))
}

fn light(build: Build) -> &'static Model {
    LIGHT[build as usize].get_or_init(|| {
        let _ = model(build);
        load(build, false)
    })
}

/// Whether the hand has been read and painted: a fraction of a second's work,
/// for a thread that is not the screen's.
#[must_use]
pub fn is_ready(build: Build) -> bool {
    LIGHT[build as usize].get().is_some()
}

/// Do that work.
pub fn prepare(build: Build) {
    let _ = light(build);
}

const fn v(a: [f32; 3]) -> Vec3 {
    Vec3::from_array(a)
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far `y` runs along the arm past the model's own wrist.
const ARM: f32 = 0.055;

fn load(build: Build, fine: bool) -> Model {
    let gltf = vieww_mesh::gltf::parse_glb(include_bytes!("../assets/hand/hand.glb")).expect("the hand is part of the app");
    let part = &gltf.meshes[0].primitives[0];
    let bind = &gltf.skins[0];
    let inverse: Vec<Mat4> = bind.inverse_bind.iter().map(Mat4::from_cols_array).collect();
    let mut rest = [Mat4::IDENTITY; BONES];
    for (at, m) in rest.iter_mut().zip(&inverse) {
        *at = m.inverse().unwrap_or(Mat4::IDENTITY);
    }
    let hung = std::array::from_fn(|k| if k == 0 { rest[0] } else { rest[PARENT[k]].inverse().unwrap_or(Mat4::IDENTITY) * rest[k] });

    let mut mesh = part.mesh.clone();
    let (mut joints, mut weights) = (part.joints.clone(), part.weights.clone());
    // The flat end of the wrist goes; the arm runs on a little instead, from
    // the rim that end had.
    let is_end = |t: &[u32]| t.iter().all(|i| mesh.normals[*i as usize][1] > 0.9);
    let rim: Vec<[f32; 3]> = mesh.indices.chunks(3).filter(|t| is_end(t)).flatten().map(|i| mesh.positions[*i as usize]).collect();
    mesh.indices = mesh.indices.chunks(3).filter(|t| !is_end(t)).flatten().copied().collect();
    for p in &mut mesh.positions {
        if rim.iter().any(|r| (v(*r) - v(*p)).length() < 1e-5) {
            p[1] += ARM;
        }
    }
    if fine {
        refine(&mut mesh, &mut joints, &mut weights, |_| true);
    }
    // The ends of the fingers are the roundest and the most looked at.
    let ends: Vec<Vec3> = [4, 9, 14, 19, 24].iter().map(|k| rest[*k].get_translation()).collect();
    refine(&mut mesh, &mut joints, &mut weights, |p| ends.iter().any(|e| (*e - p).length() < 0.0125));
    shape(&mut mesh, &rest, build);
    let nails: Vec<Nail> = [3, 8, 13, 18, 23].iter().map(|k| Nail::on(&mesh, &rest[*k], *k, build)).collect();
    for nail in &nails {
        nail.seat(&mut mesh, &rest[nail.bone]);
    }

    // Fingers up, the palm towards whoever is looking.
    let up = rest[0].transform_vector(Vec3::new(0.0, 0.0, -1.0)).normalize();
    let forward = rest[0].transform_vector(Vec3::new(0.0, -1.0, 0.0)).normalize();
    let right = up.cross(forward);
    let middle = rest[11].get_translation().lerp(rest[0].get_translation(), 0.18);
    let turn = Mat4::from_cols_array(&[right.x, up.x, forward.x, 0.0, right.y, up.y, forward.y, 0.0, right.z, up.z, forward.z, 0.0, 0.0, 0.0, 0.0, 1.0]);
    let face = turn * Mat4::translation(middle * -1.0);

    if fine {
        let _ = MARKS[build as usize].set(paint(&mesh, &rest, &face, build, &nails));
    }
    let mut stuff = vec![0; mesh.positions.len()];
    for nail in &nails {
        nail.add_to(&mut mesh, &rest[nail.bone]);
        stuff.resize(mesh.positions.len(), 4);
        joints.resize(mesh.positions.len(), [u16::try_from(nail.bone).unwrap_or(0), 0, 0, 0]);
    }
    let flesh = mesh.positions.len();
    let near = mesh.positions.iter().filter(|p| (p[1] - 0.060).abs() < 0.012).map(|p| v(*p));
    let wrist = near.fold((Vec3::splat(9.0), Vec3::splat(-9.0)), |(l, h), p| (l.min(p), h.max(p)));
    let worn: &[(f32, f32, u8)] = match build {
        Build::Woman => &[(0.0520, 0.0024, 1), (0.0577, 0.0019, 2), (0.0626, 0.0019, 2), (0.0683, 0.0024, 1)],
        Build::Man => &[(0.0600, 0.0030, 3)],
    };
    for (y, thick, what) in worn {
        bangle(&mut mesh, wrist, *y, *thick);
        stuff.resize(mesh.positions.len(), *what);
    }
    joints.resize(mesh.positions.len(), [0; 4]);
    weights.resize(mesh.positions.len(), [1.0, 0.0, 0.0, 0.0]);
    let skin = SkinnedMesh::skinned(mesh, joints, weights, (0..BONES).map(vieww_3d::scene::NodeId).collect(), inverse).with_skinning(Skinning::DualQuaternion);
    Model { skin, flesh, stuff, hung, face }
}

/// Cut every triangle in four, rounding the new points out to the curve the
/// normals describe (Phong tessellation), so an outline is not made of
/// corners.
///
/// Only edges with both ends `within` are cut, and a triangle beside one is
/// cut to match, so no gap opens between fine and coarse.
fn refine(mesh: &mut Mesh, joints: &mut Vec<[u16; 4]>, weights: &mut Vec<[f32; 4]>, within: impl Fn(Vec3) -> bool) {
    let mut middles = std::collections::HashMap::new();
    let fine: Vec<bool> = mesh.positions.iter().map(|p| within(v(*p))).collect();
    let old = std::mem::take(&mut mesh.indices);
    let mut between = |a: u32, b: u32, mesh: &mut Mesh| -> u32 {
        *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
            let (i, j) = (a as usize, b as usize);
            let (p, q) = (v(mesh.positions[i]), v(mesh.positions[j]));
            let (n, m) = (v(mesh.normals[i]), v(mesh.normals[j]));
            let mid = p.lerp(q, 0.5);
            let flat = |to: Vec3, n: Vec3| mid - n * (mid - to).dot(n);
            let round = flat(p, n).lerp(flat(q, m), 0.5);
            mesh.positions.push(mid.lerp(round, 0.75).to_array());
            mesh.normals.push((n + m).normalize().to_array());
            mesh.uvs.push([(mesh.uvs[i][0] + mesh.uvs[j][0]) / 2.0, (mesh.uvs[i][1] + mesh.uvs[j][1]) / 2.0]);
            // The four joints that pull hardest, of up to eight.
            let mut pulls: Vec<(u16, f32)> = Vec::new();
            for k in [i, j] {
                for (joint, w) in joints[k].into_iter().zip(weights[k]) {
                    match pulls.iter_mut().find(|p| p.0 == joint) {
                        Some(p) => p.1 += w,
                        None => pulls.push((joint, w)),
                    }
                }
            }
            pulls.sort_by(|a, b| b.1.total_cmp(&a.1));
            pulls.resize(4, (0, 0.0));
            let sum: f32 = pulls.iter().map(|p| p.1).sum::<f32>().max(1e-6);
            joints.push(std::array::from_fn(|k| pulls[k].0));
            weights.push(std::array::from_fn(|k| pulls[k].1 / sum));
            u32::try_from(mesh.positions.len() - 1).unwrap_or(0)
        })
    };
    let mut new = Vec::with_capacity(old.len() * 4);
    for t in old.chunks(3) {
        let (a, b, c) = (t[0], t[1], t[2]);
        let cut = |i: u32, j: u32| fine[i as usize] && fine[j as usize];
        match (cut(a, b), cut(b, c), cut(c, a)) {
            (true, true, true) => {
                let (ab, bc, ca) = (between(a, b, mesh), between(b, c, mesh), between(c, a, mesh));
                new.extend([a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
            }
            // Two ends within is one edge; all three is the case above.
            (true, ..) => {
                let m = between(a, b, mesh);
                new.extend([a, m, c, m, b, c]);
            }
            (_, true, _) => {
                let m = between(b, c, mesh);
                new.extend([b, m, a, m, c, a]);
            }
            (.., true) => {
                let m = between(c, a, mesh);
                new.extend([c, m, b, m, a, b]);
            }
            _ => new.extend([a, b, c]),
        }
    }
    mesh.indices = new;
}

/// Make the hand a woman's or a man's: flesh put on or taken off along the
/// way the surface faces, which leaves every joint where it was.
fn shape(mesh: &mut Mesh, rest: &[Mat4; BONES], build: Build) {
    // Millimetres on the fingers, at their joints, on the palm, on the arm.
    let (finger, knuckle, palm, arm) = match build {
        Build::Woman => (-0.85, 0.25, -0.9, -1.8),
        Build::Man => (1.15, 0.30, 2.6, 3.0),
    };
    let joints: Vec<Vec3> = [2, 3, 7, 8, 12, 13, 17, 18, 22, 23].iter().map(|k| rest[*k].get_translation()).collect();
    for (p, n) in mesh.positions.iter_mut().zip(&mesh.normals) {
        let at = v(*p);
        // Fingers run up the model from here, the thumb out to the side.
        let out = smooth(-0.022, -0.052, at.y).max(smooth(-0.018, -0.042, at.z));
        let low = smooth(0.030, 0.062, at.y);
        let by = finger * out + (palm + (arm - palm) * low) * (1.0 - out);
        let near = joints.iter().map(|j| (*j - at).length()).fold(f32::MAX, f32::min);
        let bone = knuckle * smooth(0.016, 0.008, near) * out;
        *p = (at + v(*n) * ((by + bone) * 0.001)).to_array();
    }
}

/// A nail: a curved plate that comes out from under the skin at its root and
/// ends just past the tip of the finger. Lengths are metres along, across and
/// up from the last joint.
struct Nail {
    bone: usize,
    /// Half its width.
    wide: f32,
    /// Where the middle of its root is, and of its free edge.
    root: f32,
    end: f32,
    /// How far the root and the free edge curve back at the sides.
    bow: (f32, f32),
    /// Where it stops lying on the finger.
    bed: f32,
    /// Its height along the middle: `up[0] + up[1] s + up[2] s²`.
    up: [f32; 3],
    /// And how that falls away to the sides.
    round: f32,
}

impl Nail {
    const ALONG: u32 = 16;
    const ACROSS: u32 = 14;

    /// Measure the finger, and fit one to it.
    #[allow(clippy::cast_precision_loss)]
    fn on(mesh: &Mesh, rest: &Mat4, bone: usize, build: Build) -> Self {
        let home = rest.inverse().unwrap_or(Mat4::IDENTITY);
        let near: Vec<Vec3> = mesh.positions.iter().map(|p| home.transform_point(v(*p))).filter(|q| q.x.hypot(q.y) < 0.013 && q.z < 0.002 && q.z > -0.04).collect();
        let reach = near.iter().map(|q| -q.z).fold(0.0, f32::max);
        // The skin's height over `(x, s)`, from what is near it there.
        let height = |x: f32, s: f32| {
            let (sum, w) = near.iter().filter(|q| q.y > 0.0).fold((0.0, 1e-12), |(sum, w), q| {
                let d = ((q.x - x) / 0.0016).powi(2) + ((-q.z - s) / 0.0016).powi(2);
                let k = (-d).exp();
                (sum + q.y * k, w + k)
            });
            sum / w
        };
        let half = near.iter().filter(|q| (-q.z - reach * 0.62).abs() < 0.0025).map(|q| q.x.abs()).fold(0.0, f32::max);
        let thumb = bone == 3;
        let (share, start, past, bow) = match build {
            Build::Woman => (0.77, if thumb { 0.44 } else { 0.47 }, 0.0007, (0.62, 0.80)),
            Build::Man => (0.77, if thumb { 0.46 } else { 0.50 }, -0.0006, (0.55, 0.50)),
        };
        let wide = half * share;
        let (root, end) = (reach * start, reach + past);
        let bed = reach * 0.86;
        // A parabola along the middle, through root, middle and end of the
        // bed; and one across.
        let (s0, s1, s2) = (root, (root + bed) / 2.0, bed);
        let (h0, h1, h2) = (height(0.0, s0), height(0.0, s1), height(0.0, s2));
        let (d01, d12) = ((h1 - h0) / (s1 - s0), (h2 - h1) / (s2 - s1));
        let curve = ((d12 - d01) / (s2 - s0)).clamp(-28.0, 0.0);
        let slope = d01 - curve * (s0 + s1);
        let up = [h0 - slope * s0 - curve * s0 * s0, slope, curve];
        let x = wide * 0.8;
        let sides = (height(x, s1) + height(-x, s1)) / 2.0;
        let round = ((h1 - sides) / (x * x)).clamp(30.0, 130.0);
        Self { bone, wide, root, end, bow: (wide * bow.0, wide * bow.1), bed, up, round }
    }

    /// Its height over the finger, or over where the finger would go on to.
    fn lie(&self, x: f32, s: f32) -> f32 {
        let on = |s: f32| self.up[0] + self.up[1] * s + self.up[2] * s * s;
        let over = (s - self.bed).max(0.0);
        on(s.min(self.bed)) + (self.up[1] + 2.0 * self.up[2] * self.bed) * over * 0.8 - self.round * x * x
    }

    /// Press the skin that is under it down to where it is under it.
    fn seat(&self, mesh: &mut Mesh, rest: &Mat4) {
        let home = rest.inverse().unwrap_or(Mat4::IDENTITY);
        for p in &mut mesh.positions {
            let q = home.transform_point(v(*p));
            if q.x.hypot(q.y) > 0.014 || q.y < 0.0 || q.z > -self.root + 0.001 || q.z < -0.045 {
                continue;
            }
            let deep = smooth(0.10, -0.9, self.outside(q.x, -q.z));
            let most = self.lie(q.x, -q.z) - 0.00042;
            if deep > 0.0 && q.y > most {
                *p = rest.transform_point(Vec3::new(q.x, q.y + (most - q.y) * deep, q.z)).to_array();
            }
        }
    }

    /// Across `u` in -1..=1 and along `t` in 0..=1, in the joint's space.
    fn at(&self, u: f32, t: f32) -> Vec3 {
        let back = 1.0 - (1.0 - (u * 0.985).powi(2)).max(0.0).sqrt();
        let (from, to) = (self.root + self.bow.0 * back, self.end - self.bow.1 * back);
        let s = from + (to - from) * t;
        // Narrower at the root, and again where the finger narrows.
        let x = u * self.wide * (0.90 + 0.10 * smooth(0.0, 0.35, t)) * (1.0 - 0.13 * smooth(0.45, 1.0, t));
        let along = self.lie(x, s);
        // Under the skin at the root and down both sides; clear of it between.
        let lift = -0.00030 + 0.00062 * smooth(0.0, 0.10, t) - 0.00045 * u.powi(8) * smooth(1.0, 0.75, t);
        Vec3::new(x, along + lift, -s)
    }

    /// How far, in millimetres, a point on the skin is outside its outline;
    /// less than nothing is beneath it.
    fn outside(&self, x: f32, s: f32) -> f32 {
        let u = x / self.wide;
        let back = 1.0 - (1.0 - u.powi(2)).max(0.0).sqrt();
        let below = self.root + self.bow.0 * back - s;
        (((u.abs() - 1.0) * self.wide).max(below)) * 1000.0
    }

    #[allow(clippy::cast_precision_loss)]
    fn add_to(&self, mesh: &mut Mesh, rest: &Mat4) {
        let first = u32::try_from(mesh.positions.len()).unwrap_or(0);
        let place = |u: f32, t: f32| rest.transform_point(self.at(u, t));
        for i in 0..=Self::ALONG {
            for k in 0..=Self::ACROSS {
                let (t, u) = (i as f32 / Self::ALONG as f32, k as f32 / Self::ACROSS as f32 * 2.0 - 1.0);
                let e = 0.02;
                let along = place(u, (t + e).min(1.0)) - place(u, (t - e).max(0.0));
                let across = place((u + e).min(1.0), t) - place((u - e).max(-1.0), t);
                mesh.positions.push(place(u, t).to_array());
                mesh.normals.push(across.cross(along).normalize().to_array());
                mesh.uvs.push([u * 0.5 + 0.5, t]);
            }
        }
        // The free edge has a thickness: one more row, turned under.
        for k in 0..=Self::ACROSS {
            let u = k as f32 / Self::ACROSS as f32 * 2.0 - 1.0;
            let p = self.at(u, 1.0) + Vec3::new(0.0, -0.00042, 0.00012);
            mesh.positions.push(rest.transform_point(p).to_array());
            mesh.normals.push(rest.transform_vector(Vec3::new(0.0, -0.3, -1.0)).normalize().to_array());
            mesh.uvs.push([u * 0.5 + 0.5, 1.0]);
        }
        let row = Self::ACROSS + 1;
        for i in 0..=Self::ALONG {
            for k in 0..Self::ACROSS {
                let a = first + i * row + k;
                mesh.indices.extend([a, a + 1, a + row, a + row, a + 1, a + row + 1]);
            }
        }
    }
}

/// A ring round the wrist at `y`, as wide as the wrist is there.
#[allow(clippy::cast_precision_loss)]
fn bangle(mesh: &mut Mesh, (lo, hi): (Vec3, Vec3), y: f32, thick: f32) {
    const ROUND: u32 = 56;
    const TUBE: u32 = 10;
    let (c, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
    let (rx, rz) = (half.x + thick * 0.8, half.z + thick * 0.8);
    let first = u32::try_from(mesh.positions.len()).unwrap_or(0);
    // Each sits a little askew, as they do.
    let lean = (y * 900.0).sin() * 0.05;
    for i in 0..ROUND {
        let a = i as f32 / ROUND as f32 * std::f32::consts::TAU;
        let out = Vec3::new(a.cos() * rz, 0.0, a.sin() * rx).normalize();
        for k in 0..TUBE {
            let b = k as f32 / TUBE as f32 * std::f32::consts::TAU;
            let n = out * b.cos() + Vec3::new(0.0, b.sin(), 0.0);
            let p = Vec3::new(c.x + a.cos() * rx, y + a.sin() * rz * lean, c.z + a.sin() * rz) + n * thick;
            mesh.positions.push(p.to_array());
            mesh.normals.push(n.to_array());
            mesh.uvs.push([0.0, 0.0]);
            let (i2, k2) = ((i + 1) % ROUND, (k + 1) % TUBE);
            let at = |i: u32, k: u32| first + i * TUBE + k;
            mesh.indices.extend([at(i, k), at(i, k2), at(i2, k), at(i2, k), at(i, k2), at(i2, k2)]);
        }
    }
}

// ---- painting the skin ---------------------------------------------------------

fn hash(x: i32, y: i32, z: i32) -> f32 {
    #[allow(clippy::cast_sign_loss)]
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    #[allow(clippy::cast_precision_loss)]
    let f = ((h ^ (h >> 15)) & 0xffff) as f32 / 65535.0;
    f
}

/// Smooth noise in 0..1, a new hill every unit.
#[allow(clippy::cast_possible_truncation)]
fn noise(p: Vec3) -> f32 {
    let (fx, fy, fz) = (p.x.floor(), p.y.floor(), p.z.floor());
    let (x, y, z) = (fx as i32, fy as i32, fz as i32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, w, q) = (s(p.x - fx), s(p.y - fy), s(p.z - fz));
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let face = |z: i32| mix(mix(hash(x, y, z), hash(x + 1, y, z), u), mix(hash(x, y + 1, z), hash(x + 1, y + 1, z), u), w);
    mix(face(z), face(z + 1), q)
}

/// How far `p` is from the line through `points`.
fn from_line(p: (f32, f32), points: &[(f32, f32)]) -> f32 {
    points
        .windows(2)
        .map(|s| {
            let (a, b) = (s[0], s[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (p.0 - a.0 - dx * t).hypot(p.1 - a.1 - dy * t)
        })
        .fold(f32::MAX, f32::min)
}

/// Work out what the skin looks like at every texel, from where on the hand
/// that texel is.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn paint(mesh: &Mesh, rest: &[Mat4; BONES], face: &Mat4, build: Build, nails: &[Nail]) -> Marks {
    // A man's hand is worked harder: deeper folds, tendons that stand out.
    let hard = if build == Build::Man { 1.0 } else { 0.0 };
    const SIDE: usize = 1024;
    // Where each texel is on the hand at rest, and which way it faces.
    let mut place = vec![(Vec3::ZERO, Vec3::ZERO); SIDE * SIDE];
    for t in mesh.indices.chunks(3) {
        let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
        let uv = |i: usize| (mesh.uvs[i][0] * SIDE as f32, mesh.uvs[i][1] * SIDE as f32);
        let (p, q, r) = (uv(a), uv(b), uv(c));
        let area = (q.0 - p.0) * (r.1 - p.1) - (r.0 - p.0) * (q.1 - p.1);
        if area.abs() < 1e-6 {
            continue;
        }
        let low = |f: f32| (f.floor() as isize - 2).max(0) as usize;
        let high = |f: f32| ((f.ceil() as isize + 2).max(0) as usize).min(SIDE - 1);
        for y in low(p.1.min(q.1).min(r.1))..=high(p.1.max(q.1).max(r.1)) {
            for x in low(p.0.min(q.0).min(r.0))..=high(p.0.max(q.0).max(r.0)) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let u = ((q.0 - px) * (r.1 - py) - (r.0 - px) * (q.1 - py)) / area;
                let w = ((r.0 - px) * (p.1 - py) - (p.0 - px) * (r.1 - py)) / area;
                let k = 1.0 - u - w;
                // A little past the edge as well, so a seam does not show.
                let reach = u.min(w).min(k);
                if reach < -0.6 || (reach < -0.001 && place[y * SIDE + x].1 != Vec3::ZERO) {
                    continue;
                }
                let at = |f: &[[f32; 3]]| v(f[a]) * u + v(f[b]) * w + v(f[c]) * k;
                place[y * SIDE + x] = (at(&mesh.positions), at(&mesh.normals).normalize());
            }
        }
    }
    let home: Vec<Mat4> = rest.iter().map(|m| m.inverse().unwrap_or(Mat4::IDENTITY)).collect();
    let long: Vec<f32> = (0..BONES).map(|k| if k + 1 < BONES && PARENT[k + 1] == k { (rest[k + 1].get_translation() - rest[k].get_translation()).length() } else { 0.0 }).collect();
    let texel_of = |i: usize| -> [u8; 4] {
        let (p, n) = place[i];
        if n == Vec3::ZERO {
            return [128, 90, 0, 0];
        }
        let out = face.transform_vector(n);
        let mm = p * 1000.0;
        // Which bone it is on: the nearest.
        let (mut bone, mut near, mut along) = (0, f32::MAX, 0.0);
        for k in [2, 3, 6, 7, 8, 11, 12, 13, 16, 17, 18, 21, 22, 23] {
            let q = home[k].transform_point(p);
            let reach = if PARENT[k + 1] == k && long[k] > 0.0 { long[k] } else { 0.02 };
            let s = (-q.z).clamp(0.0, reach);
            let d = q.x.hypot(q.y).hypot(-q.z - s);
            if d < near {
                (bone, near, along) = (k, d, -q.z);
            }
        }
        let local = home[bone].transform_point(p);
        let facing = home[bone].transform_vector(n);
        let on_finger = near < 0.0145 && (along > 0.0 || !KNUCKLE.contains(&bone));
        // Front of the hand to back; the thumb faces another way, so on a
        // finger its own bone says.
        // Where one grows out of the palm, the two answers are blended.
        let (as_palm, as_finger) = (smooth(-0.3, 0.45, out.z), smooth(-0.35, 0.5, -facing.y));
        let grown = if !on_finger {
            0.0
        } else if KNUCKLE.contains(&bone) {
            smooth(0.0, 0.024, along)
        } else {
            1.0
        };
        let front = as_palm + (as_finger - as_palm) * grown;
        let back = 1.0 - front;
        let wobble = (noise(mm * 0.35) - 0.5) * (1.0 - hard * 0.45);

        // Relief: the grain of skin, coarser behind.
        let mut relief = (noise(mm * 2.6) - 0.5) * 0.13 + (noise(mm * 5.5) - 0.5) * 0.12;
        relief += back * ((noise(mm * 1.25) - 0.5) * 0.16);
        let mut blush = 0.34 + (noise(mm * 0.12) - 0.5) * 0.22 + (noise(mm * 0.45) - 0.5) * 0.12;
        let mut henna = 0.0_f32;
        let line = |d_mm: f32, wide: f32| (-(d_mm / wide).powi(2)).exp();
        // The mounds of the palm are redder than its hollow, and fingers as red.
        let q = face.transform_point(p) * 1000.0;
        blush += front * smooth(12.0, 42.0, (q.x * 0.9).hypot(q.y + 6.0)) * 0.17;

        if on_finger {
            let s = along * 1000.0;
            let len = long[bone] * 1000.0;
            let last = matches!(bone, 3 | 8 | 13 | 18 | 23);
            // Creases across the front of each joint, wrinkles behind it.
            for (at, deep) in [(0.0, if KNUCKLE.contains(&bone) { 0.0 } else { 1.0 }), (len, if last { 0.0 } else { 1.0 })] {
                let d = s - at + wobble * 1.8 + local.x * 1000.0 * 0.04;
                relief -= front * deep * (line(d, 0.55) * 0.75 + line(d - 2.1, 0.4) * 0.42 + line(d + 1.9, 0.35) * 0.25);
                blush += front * deep * line(d, 1.6) * 0.16;
                let bend = line(s - at, 5.5) * back * deep;
                relief += bend * ((d * 2.3 + (noise(mm * 0.8) - 0.5) * 5.0).sin() * 0.24 - 0.05);
                blush += bend * 0.2;
            }
            // Where a finger meets the palm.
            if KNUCKLE.contains(&bone) && bone != 2 {
                let d = s - 22.5 + wobble * 1.5;
                relief -= front * (line(d, 0.6) * 0.8 + line(d - 2.4, 0.4) * 0.4);
                blush += front * line(d, 1.8) * 0.14;
            }
            if last {
                blush += smooth(len * 0.2, len * 1.1, s) * (0.34 - hard * 0.17);
                // The fold of skin the nail grows out of.
                if let Some(nail) = nails.iter().find(|n| n.bone == bone).filter(|_| facing.y > -0.1) {
                    let d = nail.outside(local.x, along);
                    let there = smooth(nail.end, nail.end - 0.004, along);
                    relief = relief * smooth(-0.2, 1.8, d) + (line(d - 0.75, 0.55) * 0.34 - line(d, 0.32) * 0.7) * there;
                    blush += line(d - 0.4, 1.1) * 0.15 * there;
                }
                // Gorintaku covers the tip, down to the last crease.
                henna = smooth(len * 0.12, len * 0.12 + 0.9, s + wobble * 1.6);
            }
        } else {
            let at = (q.x + wobble * 1.2, q.y);
            // The lines of the palm: heart, head, life, and the wrist's.
            for (points, wide, deep) in [
                (&[(-42.0, 13.0), (-30.0, 11.0), (-16.0, 12.5), (-3.0, 18.0), (6.0, 27.0), (9.0, 33.0)][..], 0.95, 0.8),
                (&[(-34.0, -13.0), (-20.0, -7.0), (-4.0, 0.0), (12.0, 7.0), (24.0, 11.5), (33.0, 13.0)][..], 0.9, 0.7),
                (&[(33.0, 12.0), (24.0, 9.0), (15.0, 1.0), (9.0, -10.0), (6.0, -23.0), (7.0, -36.0), (11.0, -49.0)][..], 1.05, 0.9),
                (&[(-22.0, -66.0), (0.0, -63.0), (22.0, -66.0)][..], 0.8, 0.6),
            ] {
                let d = from_line(at, points);
                relief -= front * line(d, wide) * deep * 0.8;
                blush += front * line(d, 2.2) * 0.09 * deep;
            }
            // Small lines, every way.
            let fine = (noise(Vec3::new(mm.y * 0.9, mm.z * 0.25, 3.0)) - 0.5).abs().min((noise(Vec3::new(mm.y * 0.3, mm.z * 0.8, 9.0)) - 0.5).abs());
            relief -= front * smooth(0.035, 0.0, fine) * 0.2;
            // Tendons behind, from the wrist to each knuckle, and knuckles.
            for k in [6, 11, 16, 21] {
                let (from, to) = (face.transform_point(rest[0].get_translation()) * 1000.0, face.transform_point(rest[k].get_translation()) * 1000.0);
                let d = from_line((q.x, q.y), &[(from.x * 0.3 + to.x * 0.7, from.y * 0.45 + to.y * 0.55), (to.x, to.y)]);
                relief += back * line(d, 2.6) * (0.26 + hard * 0.5);
                let far = (q.x - to.x).hypot(q.y - to.y);
                blush += back * line(far, 7.0) * 0.2;
                relief += back * line(far, 6.5) * ((q.y * 1.7 + (noise(mm * 0.5) - 0.5) * 6.0).sin() * 0.13);
            }
            let vein = (noise(Vec3::new(mm.z * 0.07, mm.y * 0.03, 1.0)) - 0.5).abs();
            relief += back * smooth(0.07, 0.0, vein) * (0.06 + hard * 0.32);
            blush -= back * smooth(0.08, 0.0, vein) * 0.05;
            // The moon in the palm, and small ones round it.
            let (mx, my) = (q.x + 3.0, q.y + 9.0);
            let far = mx.hypot(my) + wobble * 0.7;
            henna = smooth(12.6, 11.9, far);
            for i in 0..12_u8 {
                let a = f32::from(i) * std::f32::consts::TAU / 12.0;
                henna = henna.max(smooth(2.35, 1.75, (mx - a.cos() * 17.6).hypot(my - a.sin() * 17.6) + wobble * 0.4));
            }
            henna *= smooth(0.0, 0.3, out.z);
        }
        relief *= smooth(0.076, 0.070, p.y) * (0.86 + hard * 0.16);
        // Henna takes unevenly, and is darker in the folds.
        henna *= 0.86 + 0.28 * (noise(mm * 0.9) - 0.5);
        let byte = |f: f32| (f.clamp(0.0, 1.0) * 255.0) as u8;
        [byte(0.5 + relief * 0.5), byte(blush), byte(henna), byte(front)]
    };
    let mut texel = vec![[0; 4]; SIDE * SIDE];
    let threads = threads();
    let rows = SIDE.div_ceil(threads) * SIDE;
    std::thread::scope(|s| {
        for (i, some) in texel.chunks_mut(rows).enumerate() {
            let texel_of = &texel_of;
            s.spawn(move || {
                for (k, t) in some.iter_mut().enumerate() {
                    *t = texel_of(i * rows + k);
                }
            });
        }
    });
    Marks { side: SIDE, texel }
}

fn threads() -> usize {
    static THREADS: OnceLock<usize> = OnceLock::new();
    *THREADS.get_or_init(|| std::thread::available_parallelism().map_or(2, std::num::NonZero::get).clamp(1, 6))
}

impl Marks {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    fn at(&self, u: f32, v: f32) -> [f32; 4] {
        let top = (self.side - 2) as f32;
        let (x, y) = ((u * self.side as f32 - 0.5).clamp(0.0, top), (v * self.side as f32 - 0.5).clamp(0.0, top));
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f32, y - j as f32);
        let row = j * self.side + i;
        let (a, b, c, d) = (self.texel[row], self.texel[row + 1], self.texel[row + self.side], self.texel[row + self.side + 1]);
        std::array::from_fn(|k| {
            let top = f32::from(a[k]) + (f32::from(b[k]) - f32::from(a[k])) * fx;
            let low = f32::from(c[k]) + (f32::from(d[k]) - f32::from(c[k])) * fx;
            (top + (low - top) * fy) / 255.0
        })
    }
}

// ---- bending --------------------------------------------------------------------

/// Every joint's place, bent as `p` says, with the hand turned to face out.
fn bend(m: &Model, p: &[f32; N]) -> [Mat4; BONES] {
    let turn = |x: f32, y: f32, z: f32| {
        let q = |axis: Vec3, a: f32| Mat4::rotation(Quat::from_axis_angle(axis, a.to_radians()));
        q(Vec3::new(0.0, 1.0, 0.0), y) * q(Vec3::new(0.0, 0.0, 1.0), z) * q(Vec3::new(1.0, 0.0, 0.0), x)
    };
    let mut own = [Mat4::IDENTITY; BONES];
    for f in 0..4 {
        let (knuckle, rest, side) = (p[f * 3], p[f * 3 + 1], p[f * 3 + 2]);
        let first = KNUCKLE[f + 1];
        own[first] = turn(-knuckle, side, 0.0);
        own[first + 1] = turn(-rest, 0.0, 0.0);
        // The last joint follows the one before it, and cannot help it.
        own[first + 2] = turn(-rest * 0.62, 0.0, 0.0);
    }
    let t = &p[THUMB..];
    own[1] = turn(-t[0], t[1], t[2]);
    own[2] = turn(-t[3], 0.0, 0.0);
    own[3] = turn(-t[4], 0.0, 0.0);
    let q = |axis: Vec3, a: f32| Mat4::rotation(Quat::from_axis_angle(axis, a.to_radians()));
    let whole = q(Vec3::new(0.0, 0.0, 1.0), -p[ROLL]) * q(Vec3::new(1.0, 0.0, 0.0), p[PITCH]) * q(Vec3::new(0.0, 1.0, 0.0), p[YAW]);
    let mut at = [Mat4::IDENTITY; BONES];
    at[0] = whole * m.face * m.hung[0] * own[0];
    for k in 1..BONES {
        at[k] = at[PARENT[k]] * m.hung[k] * own[k];
    }
    at
}

/// The camera: straight on, a little way off, so a finger that comes forward
/// is larger.
const EYE: f32 = 0.62;
/// Half of what is seen, at the hand.
const HALF: f32 = 0.122;

/// The other hand: this one's mirror, or, to shake it, this one turned round.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Other {
    /// How far it has come: 0 out of sight, 1 there.
    pub there: f32,
    /// How far this one is from the middle, in metres, and towards the eye.
    pub apart: f32,
    pub near: f32,
    /// How both are turned, as one thing, in degrees.
    pub yaw: f32,
    pub pitch: f32,
    pub turned: bool,
    /// How far each wrist is bent towards its little finger, in degrees.
    pub wrist: f32,
    /// And how far bent back, so that the arms open under palms that meet.
    pub back: f32,
    /// The other's own fingers and thumb, where they do not do the same.
    pub fingers: Option<[f32; YAW]>,
}

impl Other {
    /// Where a point of this hand is once it has made room for the other, and
    /// where the same point of the other is.
    fn place(&self, p: Vec3) -> [Vec3; 2] {
        let t = self.there;
        let turn = |p: Vec3| self.turn(p);
        let here = Vec3::new(p.x - self.apart * t, p.y, p.z + self.near * t);
        let there = Vec3::new(self.apart - p.x + (1.0 - t) * 0.26, p.y, if self.turned { -p.z - self.near } else { p.z + self.near });
        [turn(here), turn(there)]
    }

    fn normals(&self, n: Vec3) -> [Vec3; 2] {
        [self.turn(n), self.turn(Vec3::new(-n.x, n.y, if self.turned { -n.z } else { n.z }))]
    }

    fn turn(&self, p: Vec3) -> Vec3 {
        let (a, b) = ((self.yaw * self.there).to_radians(), (self.pitch * self.there).to_radians());
        let p = Vec3::new(p.x * a.cos() + p.z * a.sin(), p.y, p.z * a.cos() - p.x * a.sin());
        Vec3::new(p.x, p.y * b.cos() - p.z * b.sin(), p.y * b.sin() + p.z * b.cos())
    }
}

fn project(p: Vec3, zoom: f32) -> (f32, f32) {
    // Its size is a matter of the picture: bones do not stretch.
    let near = zoom * EYE / (EYE - p.z);
    (0.5 + p.x * near / HALF * 0.5, 0.515 - p.y * near / HALF * 0.5)
}

/// Where fingertip `f` (thumb first) is, across and down a square of one.
#[must_use]
pub fn tip(pose: &[f32; N], f: usize) -> (f32, f32) {
    let m = model(Build::Woman);
    let at = bend(m, pose);
    // On the pad, half way up the last bone.
    let k = KNUCKLE[f] + if f == 0 { 1 } else { 2 };
    let pad = at[k].transform_point(Vec3::new(0.0, -0.007, -0.0125));
    project(pad, pose[SCALE])
}

// ---- drawing ----------------------------------------------------------------------

/// A bone, for what it hides of the sky from the skin beside it.
#[derive(Clone, Copy)]
struct Occluder {
    a: Vec3,
    b: Vec3,
    r: f32,
    bone: usize,
}

#[derive(Clone, Copy, Default)]
struct Vertex {
    x: f32,
    y: f32,
    /// One over the distance from the eye.
    w: f32,
    at: Vec3,
    n: Vec3,
    uv: [f32; 2],
    /// How open to the sky, 0..1.
    open: f32,
    /// How far down the arm, 0 at the wrist to 1 where it has faded out.
    arm: f32,
}

const KEY: Vec3 = Vec3::new(-0.52, 0.62, 0.59);
const RIM: Vec3 = Vec3::new(0.80, 0.35, -0.49);

/// How deep the hand is from the light's side.
struct Shade {
    side: usize,
    depth: Vec<f32>,
    x: Vec3,
    y: Vec3,
    /// Half of how much of the world it covers, in metres.
    reach: f32,
    /// How many places a shadow's edge is felt for.
    taps: usize,
}

impl Shade {
    #[allow(clippy::cast_precision_loss)]
    fn to(&self, p: Vec3) -> (f32, f32, f32) {
        let s = self.side as f32;
        ((p.dot(self.x) / self.reach * 0.5 + 0.5) * s, (p.dot(self.y) / self.reach * 0.5 + 0.5) * s, p.dot(KEY))
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    fn cast(side: usize, reach: f32, taps: usize, mesh: &Mesh) -> Self {
        let x = Vec3::new(0.0, 1.0, 0.0).cross(KEY).normalize();
        let mut shade = Self { side, depth: vec![f32::MIN; side * side], x, y: KEY.cross(x), reach, taps };
        let seen: Vec<_> = mesh.positions.iter().map(|p| shade.to(v(*p))).collect();
        for t in mesh.indices.chunks(3) {
            let (a, b, c) = (seen[t[0] as usize], seen[t[1] as usize], seen[t[2] as usize]);
            let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
            if area.abs() < 1e-9 {
                continue;
            }
            let (x0, x1) = (a.0.min(b.0).min(c.0).max(0.0) as usize, (a.0.max(b.0).max(c.0).max(0.0) as usize).min(side - 1));
            let (y0, y1) = (a.1.min(b.1).min(c.1).max(0.0) as usize, (a.1.max(b.1).max(c.1).max(0.0) as usize).min(side - 1));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let u = ((b.0 - px) * (c.1 - py) - (c.0 - px) * (b.1 - py)) / area;
                    let w = ((c.0 - px) * (a.1 - py) - (a.0 - px) * (c.1 - py)) / area;
                    let k = 1.0 - u - w;
                    if u >= -0.02 && w >= -0.02 && k >= -0.02 {
                        let at = &mut shade.depth[y * side + x];
                        *at = at.max(a.2 * u + b.2 * w + c.2 * k);
                    }
                }
            }
        }
        shade
    }

    /// How much of the key light gets to `p`, with a soft edge.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    fn lit(&self, p: Vec3, n: Vec3) -> f32 {
        const TAPS: [(f32, f32); 8] = [(-0.94, -0.4), (0.95, -0.77), (-0.09, -0.93), (0.35, 0.29), (-0.92, 0.46), (-0.38, 0.28), (0.44, -0.97), (0.54, 0.95)];
        // Turned well away from the light, there is none to keep out.
        if n.dot(KEY) < -0.45 {
            return 0.0;
        }
        // Off the surface, or it would shade itself: the further, the coarser
        // the map is.
        let texel = 2.0 * self.reach / self.side as f32;
        let (x, y, d) = self.to(p + n * (0.0013 + texel * 1.9));
        let wide = self.side as f32 / 90.0;
        let mut sum = 0.0;
        for (dx, dy) in &TAPS[..self.taps] {
            // Compared at four texels and blended, not at one: the edge is a
            // slope and not a staircase.
            let (sx, sy) = ((x + dx * wide - 0.5).max(0.0), (y + dy * wide - 0.5).max(0.0));
            let (i, j) = (sx as usize, sy as usize);
            let (fx, fy) = (sx - i as f32, sy - j as f32);
            let clear = |i: usize, j: usize| {
                let hit = if i < self.side && j < self.side { self.depth[j * self.side + i] } else { f32::MIN };
                1.0 - smooth(texel * 0.6, 0.0014 + texel * 1.8, hit - d)
            };
            let (a, b, c, e) = (clear(i, j), clear(i + 1, j), clear(i, j + 1), clear(i + 1, j + 1));
            sum += (a + (b - a) * fx) * (1.0 - fy) + (c + (e - c) * fx) * fy;
        }
        sum / self.taps as f32
    }
}

/// The hand in `pose`, as straight-alpha pixels in a square.
#[must_use]
pub fn render(pose: &[f32; N], side: usize, mirror: bool, skin: &Skin) -> Vec<u8> {
    draw(pose, None, 0.0, side, mirror, skin, false)
}

/// The same, moved `across` of the picture, with an `other` if there is one;
/// `quick` for one of many a second.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::too_many_lines)]
pub fn draw(pose: &[f32; N], other: Option<&Other>, across: f32, side: usize, mirror: bool, skin: &Skin, quick: bool) -> Vec<u8> {
    let m = if quick { light(skin.build) } else { model(skin.build) };
    let marks = MARKS[skin.build as usize].get().expect("painted with the model");
    let at = bend(m, pose);
    let mats: Vec<Mat4> = at.iter().zip(&m.skin.inverse_bind).map(|(a, i)| *a * *i).collect();
    let mut mesh = deform(&m.skin, &mats, &[]);
    let one = mesh.positions.len();
    // What the other hand is made from: this one, or this one gripping in its
    // own way.
    let theirs = other.and_then(|o| o.fingers.map(|f| (o, f))).map(|(o, fingers)| {
        let mut pose = *pose;
        for (p, f) in pose.iter_mut().zip(fingers) {
            *p += (f - *p) * o.there;
        }
        let at = bend(m, &pose);
        let mats: Vec<Mat4> = at.iter().zip(&m.skin.inverse_bind).map(|(a, i)| *a * *i).collect();
        (deform(&m.skin, &mats, &[]), at)
    });

    // Bones as capsules: the palm's four as well as the fingers'. The other
    // hand's are numbered on from this one's.
    let mut bones: Vec<Occluder> = (1..BONES)
        .filter(|k| !matches!(k, 4 | 9 | 14 | 19 | 24))
        .map(|k| Occluder {
            a: at[k].get_translation(),
            b: at[k + 1].get_translation(),
            r: match k {
                1 | 5 | 10 | 15 | 20 => 0.012,
                2 | 3 => 0.0098,
                6 | 11 | 16 => 0.0088,
                21..=23 => 0.0068,
                _ => 0.0074,
            },
            bone: k,
        })
        .collect();
    if let Some(other) = other {
        // A bent wrist: the arm goes on another way than the hand.
        let (pivot, axis) = (at[0].get_translation(), at[0].transform_vector(Vec3::new(0.0, -1.0, 0.0)).normalize());
        let across = at[0].transform_vector(Vec3::new(1.0, 0.0, 0.0)).normalize();
        let arm = |i: usize, p: Vec3, n: Vec3| {
            let t = smooth(0.034, 0.066, m.skin.base.positions[i][1]);
            if t <= 0.0 || (other.wrist == 0.0 && other.back == 0.0) {
                return (p, n);
            }
            let by = |axis: Vec3, a: f32| Mat4::rotation(Quat::from_axis_angle(axis, (a * other.there * t).to_radians()));
            let turn = by(across, other.back) * by(axis, other.wrist);
            // Wrists that meet keep their bangles apart.
            let clear = axis * (-0.010 * (other.back.abs() / 50.0).min(1.0) * other.there * t);
            (pivot + turn.transform_vector(p - pivot) + clear, turn.transform_vector(n))
        };
        for i in 0..one {
            let here = arm(i, v(mesh.positions[i]), v(mesh.normals[i]));
            let there = theirs.as_ref().map_or(here, |(t, _)| arm(i, v(t.positions[i]), v(t.normals[i])));
            let p = [other.place(here.0)[0], other.place(there.0)[1]];
            let n = [other.normals(here.1)[0], other.normals(there.1)[1]];
            (mesh.positions[i], mesh.normals[i]) = (p[0].to_array(), n[0].to_array());
            mesh.positions.push(p[1].to_array());
            mesh.normals.push(n[1].to_array());
        }
        let first = u32::try_from(one).unwrap_or(0);
        for t in 0..mesh.indices.len() / 3 {
            let [a, b, c] = [mesh.indices[t * 3] + first, mesh.indices[t * 3 + 1] + first, mesh.indices[t * 3 + 2] + first];
            // A mirror turns a triangle inside out; turning round does not.
            mesh.indices.extend(if other.turned { [a, b, c] } else { [a, c, b] });
        }
        for k in 0..bones.len() {
            let Occluder { a, b, r, bone } = bones[k];
            let (c, d) = theirs.as_ref().map_or((a, b), |(_, at)| (at[bone].get_translation(), at[bone + 1].get_translation()));
            (bones[k].a, bones[k].b) = (other.place(a)[0], other.place(b)[0]);
            bones.push(Occluder { a: other.place(c)[1], b: other.place(d)[1], r, bone: bone + BONES });
        }
    }
    let finger_of = |k: usize| if k == 0 { usize::MAX } else { k / 5 };
    let s = side as f32;
    let work = |i: usize| -> Vertex {
        let (p, n) = (v(mesh.positions[i]), v(mesh.normals[i]));
        let (x, y) = project(p, pose[SCALE]);
        let x = x + across;
        let mut open = 1.0;
        let (theirs, i) = (i >= one, i % one);
        if i < m.flesh {
            let own = m.skin.joints[i][0] as usize;
            for o in &bones {
                let bone = o.bone % BONES;
                let mine = (o.bone >= BONES) == theirs;
                // Its own finger bends in on itself only a joint away; the
                // palm's bones are inside the palm.
                let same = finger_of(bone) == finger_of(own);
                if mine && ((same && bone.abs_diff(own) <= 1) || (matches!(bone, 1 | 5 | 10 | 15 | 20) && matches!(own, 0 | 1 | 5 | 10 | 15 | 20))) {
                    continue;
                }
                let ab = o.b - o.a;
                let t = ((p - o.a).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0);
                let to = o.a + ab * t - p;
                let d = to.length().max(1e-5);
                let facing = (n.dot(to * (1.0 / d)) * 0.7 + 0.3).clamp(0.0, 1.0);
                let hides = facing * (o.r * o.r / (d * d)).min(1.0);
                open *= 1.0 - hides * 0.62;
            }
        }
        let arm = smooth(0.0705, 0.0925, m.skin.base.positions[i][1]);
        Vertex { x: if mirror { (1.0 - x) * s } else { x * s }, y: y * s, w: 1.0 / (EYE - p.z), at: p, n, uv: m.skin.base.uvs[i], open, arm }
    };
    let mut seen = vec![Vertex::default(); mesh.positions.len()];
    // A moving hand shares the phone with everything else that is moving.
    let threads = if quick { threads().div_ceil(2) } else { threads() };
    let some = seen.len().div_ceil(threads);
    let shade = std::thread::scope(|scope| {
        let shade = scope.spawn(|| Shade::cast(if quick { (side / 2).clamp(160, 256) } else { (side * 3 / 4).clamp(224, 1024) }, if other.is_some() { 0.21 } else { 0.15 }, if quick { 4 } else { 8 }, &mesh));
        for (i, part) in seen.chunks_mut(some).enumerate() {
            let work = &work;
            scope.spawn(move || {
                for (k, v) in part.iter_mut().enumerate() {
                    *v = work(i * some + k);
                }
            });
        }
        shade.join().unwrap_or_else(|_| Shade { side: 1, depth: vec![f32::MIN], x: Vec3::ZERO, y: Vec3::ZERO, reach: 0.15, taps: 1 })
    });

    // Triangles facing the eye, and the rows each is on.
    let faces: Vec<(usize, f32, f32, f32)> = mesh
        .indices
        .chunks(3)
        .enumerate()
        .filter_map(|(i, t)| {
            let (a, b, c) = (&seen[t[0] as usize], &seen[t[1] as usize], &seen[t[2] as usize]);
            let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
            let front = if mirror { area > 0.0 } else { area < 0.0 };
            (front && area.abs() > 1e-6).then(|| (i, area, a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y)))
        })
        .collect();
    let mut out = vec![0_u8; side * side * 4];
    // Narrow bands, dealt out like cards: the fingers' rows cost more.
    let band = 16.min(side.max(1));
    let bands: std::sync::Mutex<Vec<(usize, &mut [u8])>> = std::sync::Mutex::new(out.chunks_mut(band * side * 4).enumerate().collect());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut depth = vec![(0.0_f32, u32::MAX, 0.0_f32, 0.0_f32); band * side * 2];
                loop {
                    let next = bands.lock().unwrap_or_else(std::sync::PoisonError::into_inner).pop();
                    let Some((i, rows)) = next else { break };
                    fill(m, marks, skin, &mesh, &seen, &faces, &shade, side, i * band, rows, &mut depth);
                }
            });
        }
    });
    soften(&mut out, side);
    out
}

type Nearest = (f32, u32, f32, f32);

/// One band of rows: first what is nearest at each pixel, then its colour,
/// so nothing is coloured twice.
#[allow(clippy::too_many_arguments, clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn fill(m: &Model, marks: &Marks, skin: &Skin, mesh: &Mesh, seen: &[Vertex], faces: &[(usize, f32, f32, f32)], shade: &Shade, side: usize, top: usize, rows: &mut [u8], depth: &mut [Nearest]) {
    let high = rows.len() / (side * 4);
    let depth = &mut depth[..high * side];
    depth.fill((0.0, u32::MAX, 0.0, 0.0));
    let (from, to) = (top as f32, (top + high) as f32);
    for &(i, area, y0, y1) in faces {
        if y1 < from || y0 > to {
            continue;
        }
        let t = &mesh.indices[i * 3..i * 3 + 3];
        let (a, b, c) = (&seen[t[0] as usize], &seen[t[1] as usize], &seen[t[2] as usize]);
        let (x0, x1) = (a.x.min(b.x).min(c.x).max(0.0) as usize, (a.x.max(b.x).max(c.x).max(0.0) as usize).min(side - 1));
        let (r0, r1) = ((y0.max(from) - from) as usize, ((y1.min(to) - from).max(0.0) as usize).min(high - 1));
        for r in r0..=r1 {
            let py = (top + r) as f32 + 0.5;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let u = ((b.x - px) * (c.y - py) - (c.x - px) * (b.y - py)) / area;
                let w = ((c.x - px) * (a.y - py) - (a.x - px) * (c.y - py)) / area;
                let k = 1.0 - u - w;
                if u < 0.0 || w < 0.0 || k < 0.0 {
                    continue;
                }
                let near = a.w * u + b.w * w + c.w * k;
                let slot = &mut depth[r * side + x];
                if near > slot.0 {
                    *slot = (near, i as u32, u, w);
                }
            }
        }
    }
    for (slot, pixel) in depth.iter().zip(rows.as_chunks_mut::<4>().0) {
        let &(near, i, u, w) = slot;
        if i == u32::MAX {
            continue;
        }
        let i = i as usize * 3;
        let t = &mesh.indices[i..i + 3];
        let first = t[0] as usize;
        let (a, b, c) = (&seen[first], &seen[t[1] as usize], &seen[t[2] as usize]);
        let k = 1.0 - u - w;
        // Straight in space, not on the screen.
        let (u, w, k) = (u * a.w / near, w * b.w / near, k * c.w / near);
        let mix = |x: f32, y: f32, z: f32| x * u + y * w + z * k;
        let p = a.at * u + b.at * w + c.at * k;
        let n = (a.n * u + b.n * w + c.n * k).normalize();
        let open = mix(a.open, b.open, c.open);
        let look = (Vec3::new(0.0, 0.0, EYE) - p).normalize();
        let lit = shade.lit(p, n);
        let what = m.stuff[first % m.stuff.len()];
        let color = if what == 4 {
            nail_at(skin, n, look, lit, open, mix(a.uv[0], b.uv[0], c.uv[0]), mix(a.uv[1], b.uv[1], c.uv[1]))
        } else if what == 0 {
            let uv = [mix(a.uv[0], b.uv[0], c.uv[0]), mix(a.uv[1], b.uv[1], c.uv[1])];
            skin_at(marks, skin, n, look, lit, open, uv, (a, b, c))
        } else {
            metal(what, n, look, lit)
        };
        let fade = mix(a.arm, b.arm, c.arm);
        for (to, c) in pixel.iter_mut().zip(color) {
            *to = encode(c);
        }
        pixel[3] = ((1.0 - fade) * 255.0) as u8;
    }
}

/// Filmic, then the screen's own curve.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn encode(c: f32) -> u8 {
    static CURVE: OnceLock<Vec<u8>> = OnceLock::new();
    #[allow(clippy::cast_precision_loss)]
    let curve = CURVE.get_or_init(|| {
        (0..4096)
            .map(|i| {
                let x = i as f32 / 4095.0 * 4.0;
                let film = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
                (film.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8
            })
            .collect()
    });
    curve[((c * 1023.75) as usize).min(4095)]
}

/// A highlight's strength: GGX, with the usual approximations.
fn shine(n: Vec3, light: Vec3, look: Vec3, rough: f32, f0: f32) -> f32 {
    let h = (light + look).normalize();
    let (nl, nh, vh) = (n.dot(light).max(0.0), n.dot(h).max(0.0), look.dot(h).max(0.0));
    let a2 = rough.powi(4);
    let d = a2 / (std::f32::consts::PI * (nh * nh * (a2 - 1.0) + 1.0).powi(2));
    let f = f0 + (1.0 - f0) * (1.0 - vh).powi(5);
    d * f * nl / (4.0 * (vh * vh).max(0.12))
}

/// `x` in `0..=1` to each of the powers the skin's light needs, looked up:
/// worked out, they were most of what a pixel cost.
fn powers(x: f32) -> [f32; 5] {
    static TABLE: OnceLock<Vec<[f32; 5]>> = OnceLock::new();
    #[allow(clippy::cast_precision_loss)]
    let table = TABLE.get_or_init(|| (0..=512).map(|i| [0.62, 1.12, 0.72, 1.25, 1.4].map(|p| (i as f32 / 512.0).powf(p))).collect());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    table[(x.clamp(0.0, 1.0) * 512.0 + 0.5) as usize]
}

#[allow(clippy::too_many_arguments)]
fn skin_at(marks: &Marks, skin: &Skin, n: Vec3, look: Vec3, lit: f32, open: f32, uv: [f32; 2], (a, b, c): (&Vertex, &Vertex, &Vertex)) -> [f32; 3] {
    let [relief, blush, henna, front] = marks.at(uv[0], uv[1]);
    // Relief tilts the surface: how it changes along the triangle's own two
    // sides says which way, with no tangents to keep.
    let (e1, e2) = (b.at - a.at, c.at - a.at);
    let (u1, v1, u2, v2) = (b.uv[0] - a.uv[0], b.uv[1] - a.uv[1], c.uv[0] - a.uv[0], c.uv[1] - a.uv[1]);
    let det = u1 * v2 - u2 * v1;
    let mut bumped = n;
    if det.abs() > 1e-12 {
        const STEP: f32 = 1.0 / 1024.0;
        let (du, dv) = ((e1 * v2 - e2 * v1) * (1.0 / det), (e2 * u1 - e1 * u2) * (1.0 / det));
        let (hu, hv) = (marks.at(uv[0] + STEP, uv[1])[0] - relief, marks.at(uv[0], uv[1] + STEP)[0] - relief);
        // As deep, in metres, as relief of one is.
        const DEEP: f32 = 0.0011;
        let (lu, lv) = (du.dot(du).max(1e-9), dv.dot(dv).max(1e-9));
        let slope = du * (hu * DEEP / STEP / lu) + dv * (hv * DEEP / STEP / lv);
        // No fold is a cliff: seen edge on, one would glitter.
        let steep = slope.length();
        bumped = (n - slope * (0.75 / steep.max(0.75))).normalize();
    }

    // The colour of it: a palm is paler and pinker than its back, and the
    // darker the skin the more so.
    let red = blush - 0.34;
    let tone = skin.tone;
    let dark = 1.0 - tone[0];
    let paler = 0.24 + dark * 0.10;
    let palm = [tone[0] + (0.74 - tone[0]) * paler, tone[1] + (0.42 - tone[1]) * paler, tone[2] + (0.31 - tone[2]) * paler * 0.9];
    let mut color: [f32; 3] = std::array::from_fn(|i| tone[i] + (palm[i] - tone[i]) * front);
    for (c, by) in color.iter_mut().zip([0.12, -0.62, -0.55]) {
        *c *= 1.0 + red * by * 1.35;
    }
    let henna = if skin.henna { henna } else { 0.0 };
    // A stain lies in the skin: what is under it still shows a little.
    let stain = [0.235, 0.026, 0.012];
    for (c, stain) in color.iter_mut().zip(stain) {
        *c += (stain * (0.72 + *c * 0.5) - *c) * henna * 0.93;
    }
    // Folds hold shadow.
    let fold = 1.0 - (0.5 - relief).max(0.0) * 0.85;

    // Light goes in and comes out a little further on, red furthest: each
    // colour wraps round the turn by its own amount, and sees less relief.
    let soft = n.lerp(bumped, 0.45).normalize();
    let (nl, nl_soft) = (bumped.dot(KEY), soft.dot(KEY));
    let wrap = |x: f32, by: f32| ((x + by) / (1.0 + by)).max(0.0);
    let through = [wrap(n.dot(KEY) * 0.5 + nl_soft * 0.5, 0.42), wrap(nl_soft, 0.16), wrap(nl, 0.08)];
    let ([red_lit, blue_lit, ..], [.., c0, c1, c2]) = (powers(lit), powers(open));
    let shadow = [red_lit, lit, blue_lit];
    // Ears, webs and fingertips: thin places glow against the light.
    let thin = (1.0 - n.dot(look).max(0.0)).powi(3) * (n.dot(RIM) * 0.5 + 0.5).max(0.0);
    let sky = soft.y * 0.5 + 0.5;
    let near = open * open;
    // Closed-in places are lit by the skin around them, so warmly.
    let closed = [c0, c1, c2];
    let gleam = {
        let f = 0.028;
        let rough = 0.47 + (relief - 0.5) * -0.12 - front * 0.02;
        shine(bumped, KEY, look, rough, f) * lit * 1.5 + shine(bumped, KEY, look, rough * 0.62, f) * lit * 0.35 + shine(soft, RIM, look, 0.46, f) * near * 1.7
            + (1.0 - soft.dot(look).max(0.0)).powi(5) * 0.10 * near * (0.4 + sky)
    };
    let key = [1.62, 1.50, 1.34];
    let above = [0.34, 0.35, 0.47];
    let below = [0.23, 0.14, 0.16];
    std::array::from_fn(|i| {
        let diffuse = key[i] * through[i] * shadow[i] * (0.55 + 0.45 * closed[i]) + (below[i] + (above[i] - below[i]) * sky) * closed[i] + thin * [0.55, 0.16, 0.10][i] * near;
        color[i] * diffuse * fold + gleam * [1.0, 0.97, 0.94][i]
    })
}

/// A nail: horn one can see into, pink from the blood under it, paler over
/// the moon at its root and past where it leaves the finger, and polished
/// only by use.
fn nail_at(skin: &Skin, n: Vec3, look: Vec3, lit: f32, open: f32, u: f32, t: f32) -> [f32; 3] {
    // Light comes through it from the finger, so it is never black in its fold.
    let (lit, open) = (lit.max(0.30), open.max(0.62));
    let x = u * 2.0 - 1.0;
    let dark = 1.0 - skin.tone[0];
    let bed = [0.62 - dark * 0.24, 0.285 - dark * 0.10, 0.225 - dark * 0.085];
    let mut color: [f32; 3] = std::array::from_fn(|i| (bed[i] * 0.70 + skin.tone[i] * 0.30) * 0.86);
    let mut toward = |to: [f32; 3], by: f32| {
        for (c, to) in color.iter_mut().zip(to) {
            *c += (to - *c) * by;
        }
    };
    // The moon, and the free edge, which starts in a curve of its own.
    let moon = smooth(0.23, 0.13, t + x * x * 0.17);
    toward([0.70 - dark * 0.2, 0.45 - dark * 0.15, 0.37 - dark * 0.13], moon * 0.42);
    let (from, to) = if skin.build == Build::Woman { (0.83, 0.93) } else { (0.89, 0.97) };
    toward([0.72, 0.54, 0.43], smooth(from, to, t - x * x * 0.03) * 0.55);
    if skin.henna {
        // Gorintaku takes to a nail more brightly than to skin.
        toward([0.27, 0.030, 0.010], 0.90);
    }
    // Under the fold of skin, at the root and down both sides.
    let tucked = smooth(0.0, 0.07, t) * smooth(1.0, 0.90, x.abs());
    let shade = 0.80 + 0.20 * tucked;
    // Fine ridges, root to edge: felt in the light and not seen.
    let ridge = (x * 46.0).sin() * 0.010 + (x * 71.0 + 1.3).sin() * 0.007;
    let n = (n + Vec3::new(ridge, 0.0, 0.0)).normalize();
    let wrap = |by: f32| ((n.dot(KEY) + by) / (1.0 + by)).max(0.0);
    let through = [wrap(0.34), wrap(0.18), wrap(0.14)];
    let sky = n.y * 0.5 + 0.5;
    let gleam = shine(n, KEY, look, 0.36, 0.045) * lit * 1.05 + shine(n, RIM, look, 0.40, 0.045) * open * 0.9 + (1.0 - n.dot(look).max(0.0)).powi(4) * 0.13 * open * (0.4 + sky);
    let (key, above, below) = ([1.62, 1.50, 1.34], [0.34, 0.35, 0.47], [0.23, 0.14, 0.16]);
    std::array::from_fn(|i| color[i] * shade * (key[i] * through[i] * lit + (below[i] + (above[i] - below[i]) * sky) * open) + gleam * tucked)
}

/// Gold, steel or red glass: mostly what is reflected in it.
fn metal(what: u8, n: Vec3, look: Vec3, lit: f32) -> [f32; 3] {
    let r = n * (2.0 * n.dot(look)) - look;
    // A small room: a window high on the left, a floor, a glow behind.
    let window = smooth(0.72, 0.93, r.dot(KEY)) * 3.6;
    let strip = smooth(0.12, 0.0, (r.y - 0.12).abs()) * 0.55;
    let glow = smooth(0.4, 1.0, r.dot(RIM)) * 1.3;
    let room = 0.10 + 0.42 * smooth(-0.3, 0.9, r.y) + strip + glow;
    let edge = (1.0 - n.dot(look).max(0.0)).powi(4);
    if what != 2 {
        let gold = if what == 1 { [1.0, 0.62, 0.20] } else { [0.74, 0.77, 0.82] };
        std::array::from_fn(|i| (room * (0.55 + 0.45 * lit) + window * lit) * (gold[i] + (1.0 - gold[i]) * edge))
    } else {
        let glass = [0.52, 0.010, 0.045];
        let deep = 0.35 + 0.9 * n.dot(KEY).max(0.0) * lit + 0.5 * n.dot(RIM).max(0.0);
        std::array::from_fn(|i| glass[i] * deep + (room * 0.35 + window * lit) * (0.05 + 0.6 * edge))
    }
}

/// Round off the outline: a pixel on the edge takes a share of what is
/// beside it.
fn soften(out: &mut [u8], side: usize) {
    if side < 3 {
        return;
    }
    let was = out.to_vec();
    for y in 1..side - 1 {
        for x in 1..side - 1 {
            let i = (y * side + x) * 4;
            let around = [i - 4, i + 4, i - side * 4, i + side * 4];
            let mine = u32::from(was[i + 3]);
            if around.iter().all(|j| u32::from(was[j + 3]).abs_diff(mine) < 40) {
                continue;
            }
            let (mut sum, mut color) = (mine * 2, [0; 3]);
            for (k, c) in color.iter_mut().enumerate() {
                *c = u32::from(was[i + k]) * mine * 2;
            }
            for j in around {
                let a = u32::from(was[j + 3]);
                sum += a;
                for (k, c) in color.iter_mut().enumerate() {
                    *c += u32::from(was[j + k]) * a;
                }
            }
            for (k, c) in color.iter().enumerate() {
                out[i + k] = u8::try_from(c.checked_div(sum).unwrap_or(0)).unwrap_or(255);
            }
            out[i + 3] = u8::try_from(sum / 6).unwrap_or(255);
        }
    }
}



/// Where joint `k` is, and which way its pad faces: for fitting poses.
#[doc(hidden)]
#[must_use]
pub fn joint(pose: &[f32; N], k: usize) -> ([f32; 3], [f32; 3]) {
    let at = bend(model(Build::Woman), pose);
    (at[k].get_translation().to_array(), at[k].transform_vector(Vec3::new(0.0, -1.0, 0.0)).to_array())
}

/// Where the pads of finger `f` are, from its first joint to its tip: for
/// fitting poses.
#[doc(hidden)]
#[must_use]
pub fn pads(pose: &[f32; N], f: usize) -> [Vec3; 3] {
    let at = bend(model(Build::Woman), pose);
    let k = KNUCKLE[f];
    let last = k + if f == 0 { 1 } else { 2 };
    [at[k].transform_point(Vec3::new(0.0, -0.0085, -0.02)), at[last - 1].transform_point(Vec3::new(0.0, -0.0075, -0.012)), at[last].transform_point(Vec3::new(0.0, -0.0062, -0.014))]
}
