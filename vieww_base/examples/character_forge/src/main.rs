//! Character Forge — a game character made end to end in vieww, with no
//! other tool in the loop:
//!
//! 1. **Blockout** from signed-distance primitives (`implicit`).
//! 2. **Sculpt** with brushes driven through front/side/back views (`sculpt`).
//! 3. **Unwrap** into a UV atlas (`uv`).
//! 4. **Paint** the texture: region colours, cavity, grime, details (`texpaint`).
//! 5. **Rig**: a skeleton and bone-heat automatic weights (`skin`).
//! 6. **Animate**: stalk (walk), idle and search clips, keyed in code.
//! 7. **Export** one `.glb` (`gltf::write_glb`), then **read it back** and
//!    render it with `vieww-3d`, so every picture is of the exported file.
//!
//! The character is an assassin for *The Crimson Trail*: a tall, faceless
//! man in a long coat, the silhouette of INSIDE's masked adults.
//!
//! ```text
//! cargo run --release -p character_forge -- <out-dir>
//! ```

use std::f32::consts::TAU;
use std::path::{Path as FsPath, PathBuf};
use std::time::Instant;

use vieww_3d::{
    apply_animation, import_gltf_textured, Camera, Content, Light, Material, Node, Renderer, Rgb,
    Scene, Texture as Tex3, Vec3,
};
use vieww_foundation::Color;
use vieww_image::codec::png;
use vieww_mesh::decimate::decimate;
use vieww_mesh::geom::Bvh;
use vieww_mesh::gltf::{
    parse_glb, write_glb, Animation, Channel, Gltf, GltfImage, GltfMaterial, GltfMesh, GltfNode,
    Interpolation, Path, Primitive, Skin,
};
use vieww_mesh::implicit::{polygonize, smin, Field, Sdf};
use vieww_mesh::sculpt::{Brush, BrushKind, Falloff, SculptMesh, View};
use vieww_mesh::skin::{auto_weights, qmul, qrot, quat_axis_angle, Skeleton, SkinWeights};
use vieww_mesh::texpaint::{cavity, fbm, Painter, Texture};
use vieww_mesh::uv::{angle_distortion, overlap_fraction, unwrap, UnwrapOptions};
use vieww_mesh::Mesh;

// ── proportions (metres; Y up, facing +Z, the character's left is +X) ──

const SHOULDER: [f32; 3] = [0.185, 1.44, -0.01];
const HIP: [f32; 3] = [0.095, 0.92, 0.0];
const KNEE: [f32; 3] = [0.105, 0.50, 0.012];
const ANKLE: [f32; 3] = [0.11, 0.085, 0.0];

fn arm_points() -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
    // Arms rest 50° below horizontal (an A-pose: easy to weight, and
    // halfway to both "hanging" and "reaching").
    let d = norm([0.643, -0.766, 0.06]);
    let e = add(SHOULDER, scale(d, 0.285));
    let d2 = norm([0.62, -0.78, 0.10]);
    let w = add(e, scale(d2, 0.255));
    let t = add(w, scale(d2, 0.17));
    (SHOULDER, e, w, t)
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    scale(a, 1.0 / l)
}

// ── 1. blockout ──────────────────────────────────────────────────────────

/// Body parts, each a distance field, so painting can later ask "which
/// part is this point nearest to".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Coat,
    Trousers,
    Boots,
    Gloves,
}

struct Body {
    parts: Vec<(Part, Sdf, f32)>, // part, shape, blend radius into the body
    coat_skirt: Sdf,
    /// Where each sleeve ends: a point on the cut and the forearm direction.
    cuffs: Vec<([f32; 3], [f32; 3])>,
}

impl Body {
    fn new() -> Self {
        let (s, e, w, _) = arm_points();
        let rc = |a: [f32; 3], b: [f32; 3], ra: f32, rb: f32| Sdf::RoundCone { a, b, ra, rb };
        let along = norm(sub(w, e));
        let mut parts = vec![
            // (The head and neck are their own, finer mesh: see `Head`.)
            // Torso under the coat.
            (
                Part::Coat,
                Sdf::Ellipsoid {
                    center: [0.0, 1.31, -0.005],
                    radii: [0.168, 0.20, 0.115],
                },
                0.06,
            ),
            (
                Part::Coat,
                Sdf::Ellipsoid {
                    center: [0.0, 1.12, 0.0],
                    radii: [0.150, 0.17, 0.105],
                },
                0.06,
            ),
            (
                Part::Coat,
                Sdf::Capsule {
                    a: [-0.165, 1.445, -0.012],
                    b: [0.165, 1.445, -0.012],
                    radius: 0.062,
                },
                0.05,
            ),
            // The high collar that hides the jaw.
            (
                Part::Coat,
                rc([0.0, 1.43, -0.008], [0.0, 1.48, -0.012], 0.088, 0.060),
                0.02,
            ),
        ];
        for side in [1.0f32, -1.0] {
            let m = |p: [f32; 3]| [p[0] * side, p[1], p[2]];
            parts.push((Part::Coat, rc(m(s), m(e), 0.062, 0.050), 0.03));
            // The forearm sleeve runs a little past the wrist; its open cuff
            // (cut in `value`) takes the separately modelled glove.
            parts.push((
                Part::Coat,
                rc(m(e), m(add(w, scale(along, 0.012))), 0.050, 0.047),
                0.02,
            ));
            parts.push((Part::Trousers, rc(m(HIP), m(KNEE), 0.085, 0.060), 0.03));
            parts.push((Part::Trousers, rc(m(KNEE), m(ANKLE), 0.063, 0.05), 0.02));
            parts.push((
                Part::Boots,
                rc(
                    m([0.11, 0.095, -0.025]),
                    m([0.113, 0.045, 0.15]),
                    0.055,
                    0.040,
                ),
                0.02,
            ));
        }
        // The coat's skirt: a flared cone, flattened front-to-back.
        let coat_skirt = rc([0.0, 1.06, 0.0], [0.0, 0.20, -0.012], 0.162, 0.232);
        // Each sleeve is cut flat just past the wrist: the cut plane's
        // point and outward normal along the forearm.
        let cuffs = [1.0f32, -1.0]
            .map(|side| {
                let m = |p: [f32; 3]| [p[0] * side, p[1], p[2]];
                (m(add(w, scale(along, 0.004))), m(along))
            })
            .to_vec();
        Self {
            parts,
            coat_skirt,
            cuffs,
        }
    }

    fn skirt(&self, p: [f32; 3]) -> f32 {
        // Flattened front-to-back, and cut straight at the hem (0.47 m).
        let k = 1.45;
        (self.coat_skirt.value([p[0], p[1], p[2] * k]) / k).max(0.47 - p[1])
    }

    /// Nearest part (for painting).
    fn part_at(&self, p: [f32; 3], hand: &Hand) -> Part {
        // On the glove's own surface it is the glove, whatever the (uncut)
        // sleeve shape says.
        let on_hand = hand.both(p);
        if on_hand < 0.004 {
            return Part::Gloves;
        }
        let mut best = (Part::Gloves, on_hand);
        let sk = self.skirt(p);
        if sk < best.1 {
            best = (Part::Coat, sk);
        }
        for (part, sdf, _) in &self.parts {
            let d = sdf.value(p);
            if d < best.1 {
                best = (*part, d);
            }
        }
        best.0
    }
}

impl Field for Body {
    fn value(&self, p: [f32; 3]) -> f32 {
        let mut d = self.skirt(p);
        for (_, sdf, k) in &self.parts {
            d = smin(d, sdf.value(p), *k);
        }
        for (c, n) in &self.cuffs {
            // Remove what lies beyond the cut, within 7 cm of the forearm axis.
            let v = sub(p, *c);
            let along = v[0] * n[0] + v[1] * n[1] + v[2] * n[2];
            let radial = len3(sub(v, scale(*n, along)));
            let beyond = (-along).max(radial - 0.07);
            d = d.max(-beyond);
        }
        // Flat soles.
        d.max(-p[1])
    }
}

// ── hands ────────────────────────────────────────────────────────────────

/// A gloved hand, modelled in its own frame and polygonised finer than the
/// body (fingers are ~2 cm thick; the body's 8 mm voxels would melt them
/// together). Local axes: x toward the thumb, y from the wrist to the
/// fingertips, z out of the palm. Proportions are an adult man's: 19 cm
/// from wrist to fingertip, an 8.5 cm palm, fingers in a relaxed curl.
struct Hand {
    origin: [f32; 3],
    axes: [[f32; 3]; 3],
    shape: Sdf,
}

impl Hand {
    /// The left hand at the end of the A-pose arm (palm toward the body,
    /// thumb forward). The right is its mirror image.
    fn left() -> Self {
        let (_, e, w, _) = arm_points();
        let along = norm(sub(w, e));
        let inward = [-1.0, 0.0, 0.0];
        let d = inward[0] * along[0] + inward[1] * along[1] + inward[2] * along[2];
        let palm = norm(sub(inward, scale(along, d)));
        let thumb = cross(palm, along);
        let rc = |a: [f32; 3], b: [f32; 3], ra: f32, rb: f32| Sdf::RoundCone { a, b, ra, rb };
        // One finger: knuckle position, spread (rad), phalanx lengths,
        // cumulative curl toward the palm (deg), base and tip radius.
        let finger = |x: f32,
                      y: f32,
                      spread: f32,
                      lens: [f32; 3],
                      curl: [f32; 3],
                      r0: f32,
                      r1: f32|
         -> Vec<Sdf> {
            let mut out = Vec::new();
            let mut p = [x, y, -0.002];
            let total: f32 = lens.iter().sum();
            let mut done = 0.0;
            for i in 0..3 {
                let c = curl[i].to_radians();
                let dir = [spread.sin() * c.cos(), spread.cos() * c.cos(), c.sin()];
                let q = add(p, scale(dir, lens[i]));
                let ra = r0 + (r1 - r0) * done / total;
                done += lens[i];
                let rb = r0 + (r1 - r0) * done / total;
                out.push(rc(p, q, ra, rb));
                p = q;
            }
            out
        };
        let mut fingers = Vec::new();
        fingers.extend(finger(
            0.029,
            0.096,
            0.06,
            [0.042, 0.025, 0.021],
            [12.0, 35.0, 50.0],
            0.0098,
            0.0082,
        ));
        fingers.extend(finger(
            0.009,
            0.099,
            0.0,
            [0.046, 0.029, 0.022],
            [15.0, 40.0, 57.0],
            0.0103,
            0.0086,
        ));
        fingers.extend(finger(
            -0.011,
            0.096,
            -0.05,
            [0.043, 0.027, 0.021],
            [18.0, 45.0, 62.0],
            0.0098,
            0.0081,
        ));
        fingers.extend(finger(
            -0.030,
            0.088,
            -0.12,
            [0.033, 0.019, 0.018],
            [22.0, 50.0, 67.0],
            0.0088,
            0.0073,
        ));
        let thumb_parts = vec![
            rc([0.030, 0.012, 0.006], [0.052, 0.045, 0.022], 0.015, 0.0125),
            rc([0.052, 0.045, 0.022], [0.062, 0.072, 0.034], 0.012, 0.011),
            rc([0.062, 0.072, 0.034], [0.064, 0.094, 0.043], 0.0105, 0.009),
            Sdf::Ellipsoid {
                center: [0.022, 0.032, 0.010],
                radii: [0.022, 0.032, 0.013],
            },
        ];
        let shape = Sdf::SmoothUnion(
            vec![
                // Wrist, running 5 cm up into the sleeve.
                rc([0.0, -0.055, 0.0], [0.0, 0.012, 0.0], 0.027, 0.031),
                Sdf::Box {
                    center: [0.0, 0.05, 0.0],
                    half: [0.041, 0.05, 0.0145],
                    round: 0.012,
                },
                Sdf::SmoothUnion(thumb_parts, 0.008),
                Sdf::Union(fingers),
            ],
            0.008,
        );
        Self {
            origin: w,
            axes: [thumb, along, palm],
            shape,
        }
    }

    fn local(&self, p: [f32; 3]) -> [f32; 3] {
        let d = sub(p, self.origin);
        self.axes.map(|a| a[0] * d[0] + a[1] * d[1] + a[2] * d[2])
    }

    /// Distance to either hand (the right is the mirror of the left).
    fn both(&self, p: [f32; 3]) -> f32 {
        self.shape
            .value(self.local(p))
            .min(self.shape.value(self.local([-p[0], p[1], p[2]])))
    }

    /// The world-space box around the left hand.
    fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for x in [-0.07f32, 0.10] {
            for y in [-0.075f32, 0.21] {
                for z in [-0.05f32, 0.08] {
                    let p = add(
                        self.origin,
                        add(
                            add(scale(self.axes[0], x), scale(self.axes[1], y)),
                            scale(self.axes[2], z),
                        ),
                    );
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
            }
        }
        (lo, hi)
    }

    /// Both hands as one mesh, polygonised at `cell` metres.
    fn mesh(&self, cell: f32) -> Mesh {
        let (lo, hi) = self.bounds();
        let ext = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let res = (ext / cell).ceil() as usize;
        let left_field = |p: [f32; 3]| self.shape.value(self.local(p));
        let left = polygonize(&left_field, lo, hi, res, 0.0, false);
        // The right hand: mirror positions and normals, flip winding.
        let mut both = left.clone();
        let off = u32::try_from(both.positions.len()).unwrap_or(0);
        both.positions
            .extend(left.positions.iter().map(|p| [-p[0], p[1], p[2]]));
        both.normals
            .extend(left.normals.iter().map(|n| [-n[0], n[1], n[2]]));
        for t in left.indices.chunks(3) {
            both.indices
                .extend_from_slice(&[t[0] + off, t[2] + off, t[1] + off]);
        }
        both
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn concat(a: &Mesh, b: &Mesh) -> Mesh {
    let mut m = a.clone();
    let off = u32::try_from(m.positions.len()).unwrap_or(0);
    m.positions.extend_from_slice(&b.positions);
    if a.normals.len() == a.positions.len() && b.normals.len() == b.positions.len() {
        m.normals.extend_from_slice(&b.normals);
    } else {
        m.normals.clear();
    }
    m.uvs.clear();
    m.indices.extend(b.indices.iter().map(|i| i + off));
    if m.normals.is_empty() {
        m.compute_normals();
    }
    m
}

// ── head ─────────────────────────────────────────────────────────────────

/// A man's head and neck, built to adult anthropometry and polygonised at
/// 1.8 mm (facial features are millimetres across). Eyes sit at half the
/// head's height, 64 mm apart; the nose is 53 mm from bridge to base; the
/// mouth 52 mm wide; head breadth 155 mm, length 200 mm. The neck runs
/// down into the coat's collar, which hides the join.
struct Head {
    shape: Sdf,
    eyes: [[f32; 3]; 2],
}

const EYE_R: f32 = 0.0122;

impl Head {
    #[allow(clippy::too_many_lines)]
    fn new() -> Self {
        let rc = |a: [f32; 3], b: [f32; 3], ra: f32, rb: f32| Sdf::RoundCone { a, b, ra, rb };
        let el = |c: [f32; 3], r: [f32; 3]| Sdf::Ellipsoid {
            center: c,
            radii: r,
        };
        let sp = |c: [f32; 3], r: f32| Sdf::Sphere {
            center: c,
            radius: r,
        };
        let both = |f: &dyn Fn(f32) -> Sdf| vec![f(1.0), f(-1.0)];
        // Skull, face mass, jaw, chin, neck.
        let mut core = vec![
            el([0.0, 1.711, -0.012], [0.077, 0.090, 0.098]),
            // A forehead that rises steeply before the skull curves back.
            el([0.0, 1.735, 0.020], [0.066, 0.060, 0.065]),
            el([0.0, 1.640, 0.022], [0.063, 0.072, 0.068]),
            sp([0.0, 1.577, 0.072], 0.019),
        ];
        core.extend(both(&|s| {
            rc(
                [0.049 * s, 1.618, -0.010],
                [0.022 * s, 1.573, 0.062],
                0.014,
                0.015,
            )
        }));
        let core = Sdf::SmoothUnion(core, 0.02);
        // A slim neck (≈9 cm across), joined under the jaw with a tight blend.
        let core = Sdf::SmoothUnion(
            vec![
                core,
                rc([0.0, 1.45, -0.030], [0.0, 1.60, -0.014], 0.047, 0.043),
            ],
            0.008,
        );
        // Bony landmarks and the muzzle.
        let mut feat = vec![
            core,
            sp([0.0, 1.699, 0.081], 0.0095),
            el([0.0, 1.627, 0.068], [0.033, 0.028, 0.026]),
        ];
        // Cheekbone running back as the zygomatic arch.
        feat.extend(both(&|s| {
            rc(
                [0.045 * s, 1.664, 0.046],
                [0.064 * s, 1.663, -0.004],
                0.013,
                0.010,
            )
        }));
        // Flesh around each eye, closing just in front of the eyeball.
        feat.extend(both(&|s| {
            el([0.032 * s, 1.684, 0.066], [0.019, 0.0145, 0.0135])
        }));
        feat.extend(both(&|s| {
            rc(
                [0.008 * s, 1.703, 0.083],
                [0.050 * s, 1.706, 0.064],
                0.0095,
                0.008,
            )
        }));
        feat.push(sp([0.0, 1.556, 0.031], 0.0075)); // larynx
        let feat = Sdf::SmoothUnion(feat, 0.012);
        // Nose.
        let mut nose = vec![
            rc([0.0, 1.697, 0.086], [0.0, 1.653, 0.109], 0.0075, 0.0095),
            sp([0.0, 1.651, 0.107], 0.011),
            rc([0.0, 1.646, 0.106], [0.0, 1.641, 0.094], 0.0045, 0.0045),
        ];
        nose.extend(both(&|s| sp([0.0125 * s, 1.645, 0.095], 0.009)));
        let nose = Sdf::SmoothUnion(nose, 0.006);
        // Lips.
        let mut lip_parts = Vec::new();
        lip_parts.extend(both(&|s| {
            rc(
                [0.025 * s, 1.6215, 0.081],
                [0.0, 1.6258, 0.0915],
                0.0028,
                0.0052,
            )
        }));
        lip_parts.extend(both(&|s| {
            rc(
                [0.022 * s, 1.6195, 0.081],
                [0.0, 1.6152, 0.0895],
                0.0028,
                0.0060,
            )
        }));
        let lips = Sdf::SmoothUnion(lip_parts, 0.004);
        let face = Sdf::SmoothUnion(vec![feat, nose, lips], 0.005);
        // Eye sockets, then the eyes in them.
        let eyes = [[0.032, 1.683, 0.064], [-0.032, 1.683, 0.064]];
        // The lid aperture: an almond opening through the skin in front of
        // each eye (outer corner a little higher), so only the eyeball
        // between the lids shows.
        let apertures = Sdf::Union(both(&|s| {
            Sdf::SmoothUnion(
                vec![
                    el([0.0305 * s, 1.6832, 0.081], [0.0105, 0.0050, 0.012]),
                    el([0.0365 * s, 1.6840, 0.078], [0.0085, 0.0045, 0.012]),
                ],
                0.002,
            )
        }));
        let carved = Sdf::Subtract(Box::new(face), Box::new(apertures));
        let eyeballs = Sdf::Union(eyes.iter().map(|c| sp(*c, EYE_R)).collect());
        let with_eyes = Sdf::Union(vec![carved, eyeballs]);
        // Mouth line and nostrils.
        let mut cuts = vec![Sdf::Box {
            center: [0.0, 1.6205, 0.10],
            half: [0.0235, 0.0013, 0.016],
            round: 0.0012,
        }];
        cuts.extend(both(&|s| {
            el([0.0072 * s, 1.6405, 0.1005], [0.0040, 0.0022, 0.0055])
        }));
        let mut shape = Sdf::Subtract(Box::new(with_eyes), Box::new(Sdf::Union(cuts)));
        // Ears: a shell with the concha hollowed out.
        let ears = Sdf::Union(both(&|s| {
            Sdf::Subtract(
                Box::new(el([0.072 * s, 1.668, -0.010], [0.008, 0.030, 0.018])),
                Box::new(el([0.0785 * s, 1.664, -0.006], [0.0055, 0.016, 0.010])),
            )
        }));
        shape = Sdf::SmoothUnion(vec![shape, ears], 0.006);
        Self { shape, eyes }
    }

    fn mesh(&self, cell: f32) -> Mesh {
        let (lo, hi) = ([-0.105, 1.45, -0.125], [0.105, 1.83, 0.135]);
        let longest = hi[1] - lo[1];
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let res = (longest / cell).ceil() as usize;
        // Closed flat under the collar, so the mesh has no open border.
        let f = |p: [f32; 3]| self.shape.value(p).max(1.462 - p[1]);
        polygonize(&f, lo, hi, res, 0.0, false)
    }

    /// Skin, hair, brows, lips and eyes, by position on the head.
    #[allow(clippy::many_single_char_names)]
    fn color(&self, p: [f32; 3], n: [f32; 3]) -> [f32; 3] {
        let mix = |a: [f32; 3], b: [f32; 3], t: f32| {
            let t = t.clamp(0.0, 1.0);
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]
        };
        let smooth = |e0: f32, e1: f32, x: f32| {
            let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let fine = fbm(scale(p, 400.0), 2, 21);
        let mid = fbm(scale(p, 60.0), 3, 22);
        // Eyes: sclera, iris, pupil, looking ahead and a touch down.
        for e in &self.eyes {
            let d = sub(p, *e);
            if len3(d) < EYE_R + 0.0012 && d[2] > 0.0 {
                let look = norm([0.0, -0.08, 1.0]);
                let c = (d[0] * look[0] + d[1] * look[1] + d[2] * look[2]) / len3(d).max(1e-6);
                let a = c.clamp(-1.0, 1.0).acos();
                return if a < 0.20 {
                    [0.03, 0.03, 0.03]
                } else if a < 0.50 {
                    let ring = smooth(0.40, 0.50, a);
                    mix(
                        [0.33 + 0.08 * mid, 0.28 + 0.05 * mid, 0.22],
                        [0.12, 0.11, 0.10],
                        ring,
                    )
                } else {
                    mix(
                        [0.76, 0.73, 0.69],
                        [0.66, 0.55, 0.52],
                        smooth(0.9, 1.3, a) * 0.6,
                    )
                };
            }
        }
        // Skin: pale and cool, warmer on nose, cheeks and ears.
        let mut c = [0.63, 0.545, 0.505];
        let warm = (smooth(0.03, 0.0, len3(sub(p, [0.0, 1.650, 0.110]))) * 0.8
            + smooth(
                0.035,
                0.0,
                len3(sub(p, [0.045 * p[0].signum(), 1.655, 0.065])),
            ) * 0.5
            + smooth(
                0.03,
                0.0,
                len3(sub(p, [0.078 * p[0].signum(), 1.668, -0.008])),
            ) * 0.6)
            .min(1.0);
        c = mix(c, [0.66, 0.50, 0.46], warm * 0.4);
        // Shadowed hollows under the eyes.
        let under = smooth(
            0.016,
            0.004,
            len3(sub(p, [0.033 * p[0].signum(), 1.672, 0.068])),
        );
        c = mix(c, [0.52, 0.45, 0.44], under * 0.45);
        // Lips.
        let lip_d = ((p[0] / 0.026).powi(2) + ((p[1] - 1.6205) / 0.0115).powi(2)).sqrt();
        if p[2] > 0.08 && lip_d < 1.0 {
            c = mix(c, [0.55, 0.43, 0.41], smooth(1.0, 0.7, lip_d) * 0.6);
        }
        // Stubble on the jaw, chin and upper lip.
        let jaw =
            smooth(1.634, 1.606, p[1]) * smooth(-0.03, 0.0, p[2]) * (1.0 - smooth(1.0, 0.8, lip_d));
        let lip_top = smooth(0.012, 0.0, (p[1] - 1.634).abs())
            * smooth(0.03, 0.0, p[0].abs())
            * smooth(0.08, 0.095, p[2]);
        let stub = (jaw.max(lip_top * 0.7) * (0.2 + 0.3 * fine)).min(0.38);
        c = mix(c, [0.36, 0.34, 0.33], stub);
        // Eyebrows: an arch over each eye, thinning outward.
        let ax = p[0].abs();
        if ax > 0.010 && ax < 0.056 && p[2] > 0.06 {
            let t = (ax - 0.010) / 0.046;
            let cy = 1.7055 + 0.0045 * (std::f32::consts::PI * t).sin() - 0.002 * t;
            let half = 0.0038 * (1.0 - 0.55 * t);
            let b = smooth(half, half * 0.3, (p[1] - cy).abs()) * (0.35 + 0.5 * fine);
            c = mix(c, [0.17, 0.14, 0.12], b);
        }
        // Cropped hair: hairline high at the front, over the ears, down the nape.
        let front = smooth(-0.045, 0.06, p[2]);
        let side = smooth(0.05, 0.072, p[0].abs()) * smooth(0.07, 0.0, p[2].abs());
        let line = 1.625 + (1.752 - 1.625) * front - (1.752 - 1.708) * side * front.min(1.0);
        let ear = len3(sub([p[0].abs(), p[1], p[2]], [0.078, 1.668, -0.008])) < 0.036;
        if !ear && p[1] > line - 0.004 {
            let h = smooth(line - 0.004, line + 0.006, p[1]) * (0.75 + 0.25 * fine);
            c = mix(c, [0.105, 0.09, 0.08], h);
        }
        // Neck going into the collar: a little cooler.
        if p[1] < 1.56 {
            c = mix(c, [0.58, 0.49, 0.45], smooth(1.56, 1.50, p[1]) * 0.6);
        }
        let _ = n;
        c.map(|v| v * (0.96 + 0.08 * mid))
    }
}

fn sculpt_head(s: &mut SculptMesh) -> usize {
    let front = View::front();
    let carve = |r: f32, k: f32| Brush::new(BrushKind::Crease, r, k).inverted();
    let mut n = 0;
    // Nasolabial folds, from the nostril wing to beside the mouth corner.
    n += s.stroke_view(
        &carve(0.0045, 0.6),
        &front,
        &[[0.019, 1.646], [0.027, 1.632], [0.031, 1.617]],
    );
    // The philtrum's two ridges.
    n += s.stroke_view(
        &Brush::new(BrushKind::Draw, 0.0022, 0.5),
        &front,
        &[[0.0042, 1.640], [0.0052, 1.6315]],
    );
    // Mouth corners tucked in.
    for _ in 0..2 {
        if let Some(p) = s.pick(&front, [0.026, 1.621]) {
            s.dab(&Brush::new(BrushKind::Draw, 0.004, 0.8).inverted(), p);
            n += 1;
        }
    }
    // Soft bags under the eyes and the crease under them.
    n += s.stroke_view(
        &Brush::new(BrushKind::Draw, 0.006, 0.25),
        &front,
        &[[0.022, 1.6735], [0.042, 1.674]],
    );
    n += s.stroke_view(
        &carve(0.003, 0.35),
        &front,
        &[[0.024, 1.6685], [0.041, 1.6695]],
    );
    // Upper-lid crease.
    n += s.stroke_view(
        &carve(0.0025, 0.4),
        &front,
        &[[0.022, 1.6925], [0.032, 1.6945], [0.043, 1.6915]],
    );
    // Two faint forehead lines and the frown between the brows.
    for y in [1.733f32, 1.743] {
        n += s.stroke_view(
            &carve(0.0028, 0.25),
            &front,
            &[[0.0, y], [0.022, y + 0.001], [0.038, y - 0.001]],
        );
    }
    n += s.stroke_view(
        &carve(0.0025, 0.35),
        &front,
        &[[0.006, 1.700], [0.0075, 1.711]],
    );
    // Chin cleft and the mentolabial groove.
    n += s.stroke_view(
        &carve(0.004, 0.35),
        &front,
        &[[-0.012, 1.602], [0.0, 1.600], [0.012, 1.602]],
    );
    // Sternocleidomastoid ridges on the neck.
    n += s.stroke_view(
        &Brush::new(BrushKind::Draw, 0.006, 0.2),
        &front,
        &[[0.036, 1.59], [0.016, 1.51]],
    );
    // Settle everything with a light relax.
    s.relax(1, 0.25);
    n
}

// ── 2. sculpt ────────────────────────────────────────────────────────────

fn sculpt(s: &mut SculptMesh) -> usize {
    let mut dabs = 0;
    let front = View::front();
    let back = View::back();
    let left = View::left();
    let carve = |r: f32, k: f32| Brush::new(BrushKind::Crease, r, k).inverted();

    // Coat: the front opening, lapels, the belt, folds falling from the belt.
    dabs += s.stroke_view(
        &carve(0.016, 1.0),
        &front,
        &[[0.0, 1.33], [0.0, 1.10], [0.004, 0.47]],
    );
    dabs += s.stroke_view(
        &Brush::new(BrushKind::Draw, 0.034, 0.5),
        &front,
        &[[0.04, 1.39], [0.11, 1.25]],
    );
    dabs += s.stroke_view(&carve(0.012, 0.7), &front, &[[0.045, 1.40], [0.125, 1.245]]);
    for v in [front, back] {
        for _ in 0..2 {
            dabs += s.stroke_view(
                &Brush::new(BrushKind::Clay, 0.022, 1.0),
                &v,
                &[[-0.16, 1.06], [0.16, 1.06]],
            );
        }
        dabs += s.stroke_view(&carve(0.008, 0.8), &v, &[[-0.17, 1.082], [0.17, 1.082]]);
        dabs += s.stroke_view(&carve(0.008, 0.8), &v, &[[-0.17, 1.038], [0.17, 1.038]]);
        for (x0, x1) in [(0.06, 0.10), (0.14, 0.21)] {
            for _ in 0..2 {
                dabs += s.stroke_view(
                    &carve(0.026, 0.9),
                    &v,
                    &[[x0, 1.00], [(x0 + x1) * 0.5, 0.75], [x1, 0.50]],
                );
            }
            dabs += s.stroke_view(
                &Brush::new(BrushKind::Draw, 0.03, 0.5),
                &v,
                &[
                    [x0 + 0.035, 0.98],
                    [(x0 + x1) * 0.5 + 0.04, 0.75],
                    [x1 + 0.04, 0.52],
                ],
            );
        }
    }
    // A vent up the back of the coat.
    dabs += s.stroke_view(&carve(0.012, 1.0), &back, &[[0.0, 0.47], [0.0, 0.80]]);
    // Side seam and pocket flap.
    dabs += s.stroke_view(&carve(0.009, 0.8), &left, &[[0.0, 1.0], [0.0, 0.48]]);
    dabs += s.stroke_view(
        &Brush::new(BrushKind::Clay, 0.018, 1.0),
        &left,
        &[[-0.06, 0.93], [0.05, 0.93]],
    );

    // Sleeves: wrinkles across the elbow and a cuff.
    let (_, e, w, _) = arm_points();
    let along = norm(sub(w, e));
    let across = [along[1], -along[0], 0.0];
    for k in [-0.05f32, -0.02, 0.015, 0.045] {
        let c = add(e, scale(along, k));
        let a = add(c, scale(across, 0.045));
        let b = sub(c, scale(across, 0.045));
        dabs += s.stroke_view(&carve(0.011, 0.9), &front, &[[a[0], a[1]], [b[0], b[1]]]);
    }
    let cuff = sub(w, scale(along, 0.03));
    let (a, b) = (
        add(cuff, scale(across, 0.05)),
        sub(cuff, scale(across, 0.05)),
    );
    dabs += s.stroke_view(
        &Brush::new(BrushKind::Clay, 0.012, 1.0),
        &front,
        &[[a[0], a[1]], [b[0], b[1]]],
    );

    // Trousers: folds at the shin; boots: the sole line.
    for y in [0.36f32, 0.28, 0.20] {
        dabs += s.stroke_view(&carve(0.010, 0.8), &front, &[[0.07, y], [0.15, y - 0.012]]);
    }
    dabs += s.stroke_view(&carve(0.007, 0.9), &left, &[[0.08, 0.028], [-0.16, 0.028]]);

    // Shape passes: broader shoulders, a hunched upper back, smooth joins.
    for x in [0.15f32, 0.2] {
        if let Some(p) = s.pick(&front, [x, 1.47]) {
            s.dab(&Brush::new(BrushKind::Inflate, 0.07, 0.7), p);
        }
    }
    s.grab(
        &Brush::new(BrushKind::Grab, 0.16, 1.0),
        [0.0, 1.42, -0.12],
        [0.0, 1.445, -0.135],
    );
    s.grab(
        &Brush::new(BrushKind::Grab, 0.24, 1.0),
        [0.0, 0.52, -0.17],
        [0.0, 0.50, -0.205],
    );
    for p in [[0.12f32, 1.38], [0.07, 1.5], [0.26, 1.34]] {
        if let Some(q) = s.pick(&front, p) {
            s.dab(
                &Brush::new(BrushKind::Smooth, 0.05, 0.6).with_falloff(Falloff::Sphere),
                q,
            );
        }
    }
    dabs
}

// ── 4. paint ─────────────────────────────────────────────────────────────

fn srgb(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

/// Where a front-view ray at `(x, y)` meets the mesh.
fn front_hit(bvh: &Bvh, x: f32, y: f32) -> Option<[f32; 3]> {
    bvh.raycast([x, y, 5.0], [0.0, 0.0, -1.0], 0.0, 10.0)
        .map(|h| h.point)
}

fn paint(
    mesh: &Mesh,
    high: &Mesh,
    head_high: &Mesh,
    body: &Body,
    hand: &Hand,
    head: &Head,
    size: u32,
) -> (Texture, Painter) {
    let painter = Painter::new(mesh, size, size);
    let mut tex = Texture::new(size, size, [0.5, 0.5, 0.5, 1.0]);
    painter.fill(&mut tex, |p, n| {
        // Head or body: whichever surface this point lies closer to (a fixed
        // tolerance misses neck points the decimation moved a few mm).
        if p[1] > 1.40 && head.shape.value(p).abs() < body.value(p).abs() {
            return Some(srgb(head.color(p, n)));
        }
        let part = body.part_at(p, hand);
        let grain = fbm(scale(p, 22.0), 4, 11);
        let fine = fbm(scale(p, 90.0), 2, 5);
        let mut c = match part {
            Part::Coat => {
                let belt = p[1] > 1.036 && p[1] < 1.084 && p[0].abs() < 0.2;
                if belt {
                    [0.20, 0.14, 0.10]
                } else {
                    [0.215, 0.225, 0.245]
                }
            }
            Part::Trousers => [0.13, 0.13, 0.14],
            Part::Boots => [0.075, 0.068, 0.062],
            Part::Gloves => [0.105, 0.092, 0.084],
        };
        let mottle = 0.88 + 0.24 * grain + 0.06 * (fine - 0.5);
        c = c.map(|v| v * mottle);
        if part == Part::Coat && p[1] < 0.49 {
            // The underside of the hem is in shadow.
            c = c.map(|v| v * 0.45);
        } else if part == Part::Coat && p[1] < 0.68 {
            // Dust climbing the hem.
            let k =
                ((0.68 - p[1]) / 0.2).clamp(0.0, 1.0) * (0.25 + 0.35 * fbm(scale(p, 9.0), 3, 2));
            c = [
                c[0] + (0.34 - c[0]) * k,
                c[1] + (0.31 - c[1]) * k,
                c[2] + (0.26 - c[2]) * k,
            ];
        }

        Some(srgb(c))
    });
    // Details are placed where front-view rays meet the surface.
    let bvh = Bvh::new(&mesh.positions, &mesh.indices);
    let facing = Some([0.0, 0.0, 1.0]);
    for y in [1.37f32, 1.27, 1.17, 0.96, 0.86] {
        for x in [0.034f32, -0.034] {
            if let Some(p) = front_hit(&bvh, x, y) {
                painter.dab(
                    &mut tex,
                    p,
                    0.011,
                    [0.05, 0.05, 0.05, 1.0],
                    1.0,
                    Falloff::Sharp,
                    facing,
                );
            }
        }
    }
    if let Some(p) = front_hit(&bvh, 0.0, 1.06) {
        painter.dab(
            &mut tex,
            p,
            0.022,
            [0.42, 0.40, 0.36, 1.0],
            0.9,
            Falloff::Constant,
            facing,
        );
    }
    // Cavity from the full-resolution sculpt: folds the game mesh no
    // longer has in its geometry come back as shading.
    let head_cav = cavity(head_high, 1);
    painter.bake_from(&mut tex, head_high, &head_cav, 0.004, |v, b| {
        let c = v[0] * b[0] + v[1] * b[1] + v[2] * b[2];
        if c > 0.0 {
            Some([0.12, 0.05, 0.04, (c * 1.3).min(0.38)])
        } else {
            Some([1.0, 0.95, 0.9, (-c * 0.6).min(0.08)])
        }
    });
    let cav = cavity(high, 2);
    painter.bake_from(&mut tex, high, &cav, 0.008, |v, b| {
        let c = v[0] * b[0] + v[1] * b[1] + v[2] * b[2];
        if c > 0.0 {
            Some([0.0, 0.0, 0.0, (c * 2.6).min(0.62)])
        } else {
            Some([1.0, 1.0, 1.0, (-c * 1.2).min(0.12)])
        }
    });
    tex.dilate(&painter.covered, 8);
    (tex, painter)
}

/// The UV atlas: each chart a flat colour.
fn uv_layout(mesh: &Mesh, chart_of_face: &[u32], size: u32) -> Vec<u8> {
    let painter = Painter::new(mesh, size, size);
    let mut tex = Texture::new(size, size, [0.12, 0.12, 0.13, 1.0]);
    let colors: Vec<[f32; 4]> = chart_of_face
        .iter()
        .map(|c| {
            #[allow(clippy::cast_precision_loss)]
            let h = (*c as f32 * 0.618_034) % 1.0;
            let v = fbm([h * 40.0, 0.0, 0.0], 1, 3);
            [0.45 + 0.5 * h, 0.5 + 0.4 * v, 0.95 - 0.5 * h, 1.0]
        })
        .collect();
    for t in &painter.texels {
        tex.pixels[t.index as usize] = colors[t.triangle as usize];
    }
    tex.to_rgba8()
}

// ── 5. rig ───────────────────────────────────────────────────────────────

fn skeleton() -> Skeleton {
    let (s, e, w, t) = arm_points();
    let mut k = Skeleton::default();
    let hips = k.add("Hips", None, [0.0, 0.95, 0.0], [0.0, 1.05, 0.0]);
    let lb = k.add("LowerBack", Some(hips), [0.0, 1.05, 0.0], [0.0, 1.18, 0.0]);
    let sp = k.add("Spine", Some(lb), [0.0, 1.18, 0.0], [0.0, 1.32, 0.0]);
    let sp1 = k.add("Spine1", Some(sp), [0.0, 1.32, 0.0], [0.0, 1.48, 0.0]);
    let neck = k.add("Neck", Some(sp1), [0.0, 1.50, -0.005], [0.0, 1.58, 0.0]);
    k.add("Head", Some(neck), [0.0, 1.58, 0.0], [0.0, 1.80, 0.0]);
    for (side, name) in [(1.0f32, "Left"), (-1.0, "Right")] {
        let m = |p: [f32; 3]| [p[0] * side, p[1], p[2]];
        let sh = k.add(
            &format!("{name}Shoulder"),
            Some(sp1),
            m([0.03, 1.44, -0.01]),
            m(s),
        );
        let ua = k.add(&format!("{name}Arm"), Some(sh), m(s), m(e));
        let fa = k.add(&format!("{name}ForeArm"), Some(ua), m(e), m(w));
        k.add(&format!("{name}Hand"), Some(fa), m(w), m(t));
        let ul = k.add(&format!("{name}UpLeg"), Some(hips), m(HIP), m(KNEE));
        let ll = k.add(&format!("{name}Leg"), Some(ul), m(KNEE), m(ANKLE));
        let ft = k.add(
            &format!("{name}Foot"),
            Some(ll),
            m(ANKLE),
            m([0.112, 0.035, 0.11]),
        );
        k.add(
            &format!("{name}ToeBase"),
            Some(ft),
            m([0.112, 0.035, 0.11]),
            m([0.113, 0.03, 0.17]),
        );
    }
    k
}

// ── 6. animate ───────────────────────────────────────────────────────────

const FPS: f32 = 30.0;
const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn rx(deg: f32) -> [f32; 4] {
    quat_axis_angle([1.0, 0.0, 0.0], deg.to_radians())
}
fn ry(deg: f32) -> [f32; 4] {
    quat_axis_angle([0.0, 1.0, 0.0], deg.to_radians())
}
fn rz(deg: f32) -> [f32; 4] {
    quat_axis_angle([0.0, 0.0, 1.0], deg.to_radians())
}

/// A pose: one local rotation per joint and the hips' offset from rest.
type Pose = (Vec<[f32; 4]>, [f32; 3]);

// ── gait data ─────────────────────────────────────────────────────────────
//
// Joint angles over one stride (0 = this foot's heel strike, 1 = the next),
// after Winter's normative adult walking data ("Biomechanics and Motor
// Control of Human Movement"): hip flexion (+ thigh forward), knee flexion
// (+ bent), ankle dorsiflexion (+ toes up), toe extension at push-off.
// A stalking walk uses them at a slightly reduced amplitude.

const G_HIP: [(f32, f32); 11] = [
    (0.0, 25.0),
    (0.1, 22.0),
    (0.2, 15.0),
    (0.3, 7.0),
    (0.4, 0.0),
    (0.5, -9.0),
    (0.6, -4.0),
    (0.7, 14.0),
    (0.8, 25.0),
    (0.9, 28.0),
    (1.0, 25.0),
];
const G_KNEE: [(f32, f32); 13] = [
    (0.0, 5.0),
    (0.1, 15.0),
    (0.15, 18.0),
    (0.2, 16.0),
    (0.3, 8.0),
    (0.4, 4.0),
    (0.5, 9.0),
    (0.6, 35.0),
    (0.7, 57.0),
    (0.75, 60.0),
    (0.8, 52.0),
    (0.9, 22.0),
    (1.0, 5.0),
];
const G_ANKLE: [(f32, f32); 12] = [
    (0.0, 0.0),
    (0.07, -6.0),
    (0.15, 0.0),
    (0.3, 6.0),
    (0.45, 10.0),
    (0.52, 5.0),
    (0.6, -12.0),
    (0.65, -15.0),
    (0.72, -8.0),
    (0.8, -2.0),
    (0.9, 2.0),
    (1.0, 0.0),
];
const G_TOE: [(f32, f32); 7] = [
    (0.0, 0.0),
    (0.4, 0.0),
    (0.5, 15.0),
    (0.58, 28.0),
    (0.65, 10.0),
    (0.72, 0.0),
    (1.0, 0.0),
];

/// Periodic cubic Hermite through `(u, value)` keys spanning `0..=1`.
fn gait(keys: &[(f32, f32)], u: f32) -> f32 {
    let u = u.rem_euclid(1.0);
    let n = keys.len();
    let i = keys.iter().rposition(|k| k.0 <= u).unwrap_or(0).min(n - 2);
    let (t0, y0) = keys[i];
    let (t1, y1) = keys[i + 1];
    // Neighbours wrap around the cycle (keys[0] and keys[n-1] are the same instant).
    let prev = if i == 0 {
        (keys[n - 2].0 - 1.0, keys[n - 2].1)
    } else {
        keys[i - 1]
    };
    let next = if i + 2 >= n {
        (keys[1].0 + 1.0, keys[1].1)
    } else {
        keys[i + 2]
    };
    let h = t1 - t0;
    let m0 = (y1 - prev.1) / (t1 - prev.0) * h;
    let m1 = (next.1 - y0) / (next.0 - t0) * h;
    let s = ((u - t0) / h).clamp(0.0, 1.0);
    let (s2, s3) = (s * s, s * s * s);
    (2.0 * s3 - 3.0 * s2 + 1.0) * y0
        + (s3 - 2.0 * s2 + s) * m0
        + (-2.0 * s3 + 3.0 * s2) * y1
        + (s3 - s2) * m1
}

fn qinv(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

/// The shortest rotation taking direction `a` to direction `b`.
fn rot_between(a: [f32; 3], b: [f32; 3]) -> [f32; 4] {
    let (a, b) = (norm(a), norm(b));
    let c = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let q = [c[0], c[1], c[2], 1.0 + d];
    let l = q.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    q.map(|v| v / l)
}

/// Ground contact points of each foot in the rest pose (heel, ball, toe
/// tip), with the bone that carries them.
fn contacts(k: &Skeleton) -> Vec<(usize, [f32; 3])> {
    let mut out = Vec::new();
    for (side, name) in [(1.0f32, "Left"), (-1.0, "Right")] {
        let foot = k.find(&format!("{name}Foot")).unwrap_or(0);
        let toe = k.find(&format!("{name}ToeBase")).unwrap_or(0);
        out.push((foot, [0.11 * side, 0.0, -0.06]));
        out.push((foot, [0.112 * side, 0.0, 0.10]));
        out.push((toe, [0.113 * side, 0.0, 0.18]));
    }
    out
}

/// How far the lowest contact point is above the ground in a pose.
fn lowest_contact(k: &Skeleton, rot: &[[f32; 4]], hips: [f32; 3]) -> f32 {
    let pose = k.world_pose(rot, hips);
    contacts(k)
        .iter()
        .map(|(b, p)| {
            let (r, t) = pose[*b];
            add(t, qrot(r, sub(*p, k.bones[*b].head)))[1]
        })
        .fold(f32::INFINITY, f32::min)
}

/// Lower an arm from the modelling A-pose (50° below horizontal) to hang
/// at the side, then swing it forward by `swing` degrees.
fn arm_down(side: &str, swing: f32) -> [f32; 4] {
    let down = if side == "Left" { -34.0 } else { 34.0 };
    qmul(rx(-swing), rz(down))
}

/// A slow, deliberate stalking walk (1.3 s per stride) from clinical gait
/// curves. The pelvis turns, tilts and sways over the stance leg, but the
/// legs cancel its turn and tilt, so each leg moves in its own sagittal
/// plane and the feet keep pointing forward. The pelvis height is solved
/// every frame so the lowest point of either foot stays on the ground.
fn stalk(k: &Skeleton, t: f32) -> Pose {
    let period = 1.3;
    let amp = 0.85;
    let ul = t / period;
    let mut r = vec![IDENTITY; k.bones.len()];
    let j = |n: &str| k.find(n).unwrap_or(0);
    let c = (TAU * ul).cos();
    let sn = (TAU * ul).sin();
    // Pelvis: left side forward at left heel strike; drops on the swing side.
    let hips_rot = qmul(ry(-4.0 * c), rz(3.0 * sn));
    r[j("Hips")] = hips_rot;
    for (name, u) in [("Left", ul), ("Right", ul + 0.5)] {
        let hip = amp * gait(&G_HIP, u);
        let knee = amp * gait(&G_KNEE, u);
        let ankle = gait(&G_ANKLE, u);
        let toe = gait(&G_TOE, u);
        r[j(&format!("{name}UpLeg"))] = qmul(qinv(hips_rot), rx(-hip));
        r[j(&format!("{name}Leg"))] = rx(knee);
        r[j(&format!("{name}Foot"))] = rx(-ankle);
        r[j(&format!("{name}ToeBase"))] = rx(-toe);
        // Arms swing against the opposite leg.
        let swing = -11.0 * (TAU * u).cos();
        r[j(&format!("{name}Arm"))] = arm_down(name, swing);
        r[j(&format!("{name}ForeArm"))] = rx(-(16.0 + 0.5 * swing.max(0.0)));
    }
    // The trunk: undo the pelvic tilt, counter-turn the chest, lean in.
    r[j("LowerBack")] = qmul(rz(-3.0 * sn), rx(3.0));
    r[j("Spine")] = rx(5.0);
    r[j("Spine1")] = qmul(ry(8.0 * c), rx(4.0));
    r[j("Neck")] = qmul(ry(-2.0 * c), rx(-3.0));
    r[j("Head")] = rx(6.0);
    let mut hips = [0.02 * sn, 0.0, 0.0];
    hips[1] = -lowest_contact(k, &r, hips);
    (r, hips)
}

/// Rotate the leg on `name`'s side so its ankle reaches `target` with the
/// knee pointing forward, and the foot lies flat (two-bone analytic IK).
fn plant_leg(k: &Skeleton, r: &mut [[f32; 4]], hips_t: [f32; 3], name: &str, target: [f32; 3]) {
    let up = k.find(&format!("{name}UpLeg")).unwrap_or(0);
    let lo = k.find(&format!("{name}Leg")).unwrap_or(0);
    let ft = k.find(&format!("{name}Foot")).unwrap_or(0);
    let pose = k.world_pose(r, hips_t);
    let parent_rot = pose[k.bones[up].parent.unwrap_or(0)].0;
    let hip = pose[up].1;
    let (h, kn, an) = (k.bones[up].head, k.bones[lo].head, k.bones[ft].head);
    let (a, b) = (len3(sub(kn, h)), len3(sub(an, kn)));
    let dv = sub(target, hip);
    let d = len3(dv).clamp((a - b).abs() + 1e-4, a + b - 1e-4);
    let dn = norm(dv);
    let pole = [0.0, 0.0, 1.0];
    let pdot = dn[0] * pole[0] + dn[1] * pole[1] + dn[2] * pole[2];
    let pp = norm(sub(pole, scale(dn, pdot)));
    let cos_a = ((a * a + d * d - b * b) / (2.0 * a * d)).clamp(-1.0, 1.0);
    let knee = add(
        hip,
        add(
            scale(dn, a * cos_a),
            scale(pp, a * (1.0 - cos_a * cos_a).sqrt()),
        ),
    );
    let ankle = add(hip, scale(dn, d));
    let thigh_w = rot_between(sub(kn, h), sub(knee, hip));
    let shin_w = qmul(
        rot_between(qrot(thigh_w, sub(an, kn)), sub(ankle, knee)),
        thigh_w,
    );
    r[up] = qmul(qinv(parent_rot), thigh_w);
    r[lo] = qmul(qinv(thigh_w), shin_w);
    r[ft] = qinv(shin_w); // flat on the floor, pointing forward
}

fn len3(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Both ankles back on their rest spots after the pelvis has moved.
fn plant_feet(k: &Skeleton, r: &mut [[f32; 4]], hips_t: [f32; 3]) {
    for name in ["Left", "Right"] {
        let ft = k.find(&format!("{name}Foot")).unwrap_or(0);
        let target = k.bones[ft].head;
        plant_leg(k, r, hips_t, name, target);
    }
}

/// Standing still: breathing (3 s) under a slow weight shift (6 s), the
/// feet planted by IK while the pelvis moves over them.
fn idle(k: &Skeleton, t: f32) -> Pose {
    let mut r = vec![IDENTITY; k.bones.len()];
    let j = |n: &str| k.find(n).unwrap_or(0);
    let br = (TAU * t / 3.0).sin();
    let sh = (TAU * t / 6.0).sin();
    r[j("Hips")] = rz(1.5 * sh);
    r[j("LowerBack")] = rz(-1.5 * sh);
    r[j("Spine")] = rx(2.0);
    r[j("Spine1")] = qmul(rx(1.5 + 1.4 * br), rz(-0.8 * sh));
    r[j("Head")] = qmul(rx(5.0 - 1.0 * br), ry(4.0 * (TAU * t / 6.0 + 1.0).sin()));
    for name in ["Left", "Right"] {
        r[j(&format!("{name}Shoulder"))] = rz(if name == "Left" { 1.2 } else { -1.2 } * br);
        r[j(&format!("{name}Arm"))] = arm_down(name, 2.0);
        r[j(&format!("{name}ForeArm"))] = rx(-10.0);
    }
    let hips = [0.012 * sh, -0.006 - 0.002 * br.abs(), 0.0];
    plant_feet(k, &mut r, hips);
    (r, hips)
}

/// Searching: the head (led by the chest) turns slowly left, holds, sweeps
/// right, holds, returns — 5 s. The weight drifts toward the side he looks
/// at; the feet stay planted.
fn search(k: &Skeleton, t: f32) -> Pose {
    let mut r = vec![IDENTITY; k.bones.len()];
    let j = |n: &str| k.find(n).unwrap_or(0);
    let ease = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let yaw = if t < 1.0 {
        55.0 * ease(t)
    } else if t < 1.8 {
        55.0
    } else if t < 3.2 {
        55.0 - 110.0 * ease((t - 1.8) / 1.4)
    } else if t < 4.0 {
        -55.0
    } else {
        -55.0 + 55.0 * ease(t - 4.0)
    };
    r[j("Hips")] = qmul(ry(yaw * 0.08), rz(-yaw * 0.03));
    r[j("LowerBack")] = rz(yaw * 0.03);
    r[j("Spine")] = rx(3.0);
    r[j("Spine1")] = qmul(ry(yaw * 0.2), rx(2.0));
    r[j("Neck")] = ry(yaw * 0.3);
    r[j("Head")] = qmul(ry(yaw * 0.42), rx(4.0 - 0.06 * yaw.abs()));
    for name in ["Left", "Right"] {
        r[j(&format!("{name}Arm"))] = arm_down(name, 4.0);
        r[j(&format!("{name}ForeArm"))] = rx(-12.0);
    }
    let hips = [yaw * 0.0003, -0.006, 0.0];
    plant_feet(k, &mut r, hips);
    (r, hips)
}

/// Joint-health numbers for a clip: the ankle's flexion range, how far the
/// foot rolls or turns on the floor, ground contact, and foot drift.
fn check_clip(name: &str, k: &Skeleton, length: f32, f: impl Fn(&Skeleton, f32) -> Pose) {
    let deg = |v: f32| v.to_degrees();
    let (mut flex_lo, mut flex_hi, mut roll, mut yaw, mut contact_lo, mut contact_hi) =
        (f32::MAX, f32::MIN, 0.0f32, 0.0f32, f32::MAX, f32::MIN);
    let mut drift = 0.0f32;
    let rest_ankles: Vec<[f32; 3]> = ["LeftFoot", "RightFoot"]
        .iter()
        .map(|n| k.bones[k.find(n).unwrap_or(0)].head)
        .collect();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (length * FPS) as usize;
    for i in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let t = i as f32 / FPS;
        let (rot, hips) = f(k, t);
        let pose = k.world_pose(&rot, add(k.rest_translations()[0], hips));
        let pose_rel = k.world_pose(&rot, hips);
        for (s, name) in ["Left", "Right"].iter().enumerate() {
            let lo = k.find(&format!("{name}Leg")).unwrap_or(0);
            let ft = k.find(&format!("{name}Foot")).unwrap_or(0);
            let shin = qrot(pose[lo].0, [0.0, -1.0, 0.0]);
            let fwd = qrot(pose[ft].0, [0.0, 0.0, 1.0]);
            let side = qrot(pose[ft].0, [1.0, 0.0, 0.0]);
            // Sagittal ankle angle: angle between shin-down and foot-forward minus 90°.
            let d = (shin[0] * fwd[0] + shin[1] * fwd[1] + shin[2] * fwd[2]).clamp(-1.0, 1.0);
            let flex = deg(d.acos()) - 90.0; // + toes up (dorsiflexion)
            flex_lo = flex_lo.min(flex);
            flex_hi = flex_hi.max(flex);
            roll = roll.max(deg(side[1].abs().asin()));
            yaw = yaw.max(deg(fwd[0].atan2(fwd[2]).abs()));
            let a = pose_rel[ft].1;
            drift = drift.max(len3(sub(
                [a[0], a[1], 0.0],
                [rest_ankles[s][0], rest_ankles[s][1], 0.0],
            )));
        }
        let c = lowest_contact(k, &rot, hips);
        contact_lo = contact_lo.min(c);
        contact_hi = contact_hi.max(c);
    }
    println!(
        "   check {name:<7} ankle {flex_lo:+.0}°..{flex_hi:+.0}° (+up) | foot roll ≤{roll:.1}° turn ≤{yaw:.1}° | ground {:.1}..{:.1} mm | ankle drift ≤{:.1} cm",
        contact_lo * 1000.0,
        contact_hi * 1000.0,
        drift * 100.0
    );
}

fn clip(name: &str, k: &Skeleton, length: f32, f: impl Fn(&Skeleton, f32) -> Pose) -> Animation {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let frames = (length * FPS).round() as usize;
    #[allow(clippy::cast_precision_loss)]
    let times: Vec<f32> = (0..=frames).map(|i| i as f32 / FPS).collect();
    let poses: Vec<Pose> = times.iter().map(|&t| f(k, t % length)).collect();
    let rest = k.rest_translations();
    let mut channels = Vec::new();
    for b in 0..k.bones.len() {
        // Keep quaternions on one hemisphere so interpolation takes the short way.
        let mut values: Vec<[f32; 4]> = Vec::with_capacity(poses.len());
        for p in &poses {
            let mut q = p.0[b];
            if let Some(prev) = values.last() {
                let d: f32 = (0..4).map(|i| q[i] * prev[i]).sum();
                if d < 0.0 {
                    q = q.map(|v| -v);
                }
            }
            values.push(q);
        }
        channels.push(Channel {
            node: b,
            path: Path::Rotation,
            interpolation: Interpolation::Linear,
            times: times.clone(),
            values,
            wide: vec![],
            width: 0,
        });
    }
    channels.push(Channel {
        node: 0,
        path: Path::Translation,
        interpolation: Interpolation::Linear,
        times: times.clone(),
        values: poses
            .iter()
            .map(|p| {
                let v = add(rest[0], p.1);
                [v[0], v[1], v[2], 0.0]
            })
            .collect(),
        wide: vec![],
        width: 0,
    });
    Animation {
        name: name.to_string(),
        channels,
    }
}

// ── 7. export ────────────────────────────────────────────────────────────

fn build_gltf(
    mesh: &Mesh,
    skin: &SkinWeights,
    k: &Skeleton,
    png_bytes: Vec<u8>,
    anims: Vec<Animation>,
) -> Gltf {
    let rest = k.rest_translations();
    let mut nodes: Vec<GltfNode> = k
        .bones
        .iter()
        .enumerate()
        .map(|(i, b)| GltfNode {
            name: b.name.clone(),
            mesh: None,
            children: (0..k.bones.len())
                .filter(|c| k.bones[*c].parent == Some(i))
                .collect(),
            translation: rest[i],
            rotation: IDENTITY,
            scale: [1.0; 3],
            matrix: None,
            skin: None,
        })
        .collect();
    nodes.push(GltfNode {
        name: "Assassin".into(),
        mesh: Some(0),
        children: vec![],
        translation: [0.0; 3],
        rotation: IDENTITY,
        scale: [1.0; 3],
        matrix: None,
        skin: Some(0),
    });
    let body_node = nodes.len() - 1;
    Gltf {
        meshes: vec![GltfMesh {
            name: "Assassin".into(),
            primitives: vec![Primitive {
                mesh: mesh.clone(),
                material: Some(0),
                joints: skin.joints.clone(),
                weights: skin.weights.clone(),
                targets: vec![],
            }],
            weights: vec![],
        }],
        materials: vec![GltfMaterial {
            name: "AssassinPainted".into(),
            base_color: [1.0; 4],
            metallic: 0.0,
            roughness: 0.82,
            base_color_texture: Some(0),
            ..GltfMaterial::default()
        }],
        nodes,
        scenes: vec![vec![0, body_node]],
        default_scene: Some(0),
        animations: anims,
        skins: vec![Skin {
            name: "AssassinRig".into(),
            joints: (0..k.bones.len()).collect(),
            inverse_bind: k.inverse_bind(),
            skeleton: Some(0),
        }],
        images: vec![GltfImage {
            mime: "image/png".into(),
            bytes: png_bytes,
        }],
        textures: vec![Some(0)],
    }
}

// ── rendering (vieww-3d) ─────────────────────────────────────────────────

fn stage(scene: &mut Scene, fog: bool) {
    scene.background = Rgb::new(0.36, 0.39, 0.40);
    if fog {
        scene.fog = Some((Rgb::new(0.36, 0.39, 0.40), 3.0, 9.0));
    }
    let mut ground = vieww_3d::geometry::plane(14.0, 14.0, 1, 1);
    // Face up.
    for p in &mut ground.positions {
        *p = [p[0], 0.0, -p[1]];
    }
    ground.normals.fill([0.0, 1.0, 0.0]);
    let mut gm = Material::standard(Color::rgb(112, 116, 116), 0.0, 0.95);
    gm.double_sided = true;
    scene.add(Node::new("ground", Content::mesh(ground, gm)), None);
    scene.add(
        Node::new(
            "sky",
            Content::Light(Light::Hemisphere {
                sky: Rgb::new(0.78, 0.82, 0.86),
                ground: Rgb::new(0.22, 0.22, 0.21),
                intensity: 0.75,
            }),
        ),
        None,
    );
    scene.add(
        Node::new(
            "key",
            Content::Light(Light::Directional {
                color: Rgb::new(1.0, 0.97, 0.92),
                intensity: 1.6,
                direction: Vec3::new(-0.45, -0.8, -0.4),
                shadow: true,
            }),
        ),
        None,
    );
}

fn save_png(path: &FsPath, img: &vieww_foundation::Image) {
    std::fs::write(path, png::encode(img.width(), img.height(), img.pixels())).expect("write png");
}

fn render_mesh(
    mesh: &Mesh,
    material: Material,
    eye: [f32; 3],
    target: [f32; 3],
    out: &FsPath,
    size: (u32, u32),
) {
    let mut s = Scene::new();
    stage(&mut s, false);
    s.add(
        Node::new("model", Content::mesh(mesh.clone(), material)),
        None,
    );
    let cam = Camera::perspective(
        Vec3::new(eye[0], eye[1], eye[2]),
        Vec3::new(target[0], target[1], target[2]),
        0.62,
    );
    let (img, _) = Renderer::new(size.0, size.1)
        .samples(2)
        .render(&mut s, &cam);
    save_png(out, &img);
}

fn clay() -> Material {
    Material::standard(Color::rgb(178, 172, 164), 0.0, 0.6)
}

const BODY_CAM: ([f32; 3], [f32; 3]) = ([1.5, 1.35, 2.4], [0.0, 0.92, 0.0]);
const BACK_CAM: ([f32; 3], [f32; 3]) = ([-1.6, 1.3, -2.3], [0.0, 0.92, 0.0]);
const FACE_CAM: ([f32; 3], [f32; 3]) = ([0.0, 1.69, 0.62], [0.0, 1.675, 0.0]);
const FACE34_CAM: ([f32; 3], [f32; 3]) = ([0.36, 1.71, 0.50], [0.0, 1.675, 0.0]);
const PROFILE_CAM: ([f32; 3], [f32; 3]) = ([0.62, 1.69, 0.03], [0.0, 1.675, 0.03]);
const HAND_CAM: ([f32; 3], [f32; 3]) = ([0.95, 0.95, 0.42], [0.60, 0.92, 0.04]);

#[allow(clippy::too_many_lines)]
fn main() {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "character_forge_out".into()),
    );
    std::fs::create_dir_all(&out).expect("output directory");
    let t0 = Instant::now();
    let lap = |what: &str, t: &mut Instant| {
        println!("{what:<60} {:>7.2}s", t.elapsed().as_secs_f32());
        *t = Instant::now();
    };
    let mut t = Instant::now();
    if std::env::args().any(|a| a == "--check") {
        let k = skeleton();
        check_clip("stalk", &k, 1.3, stalk);
        check_clip("idle", &k, 6.0, idle);
        check_clip("search", &k, 5.0, search);
        return;
    }

    // 1. Blockout.
    let body = Body::new();
    let block = polygonize(
        &body,
        [-0.72, -0.02, -0.30],
        [0.72, 1.84, 0.34],
        230,
        0.0,
        false,
    );
    lap(
        &format!(
            "1 blockout: {} verts, {} tris",
            block.positions.len(),
            block.triangles()
        ),
        &mut t,
    );
    render_mesh(
        &block,
        clay(),
        BODY_CAM.0,
        BODY_CAM.1,
        &out.join("1_blockout.png"),
        (480, 600),
    );

    // 2. Sculpt (full resolution).
    let mut sm = SculptMesh::new(&block);
    let dabs = sculpt(&mut sm);
    let high = sm.to_mesh();
    lap(
        &format!("2 sculpt: {dabs} dabs on {} verts", high.positions.len()),
        &mut t,
    );
    render_mesh(
        &high,
        clay(),
        BODY_CAM.0,
        BODY_CAM.1,
        &out.join("2_sculpted.png"),
        (480, 600),
    );
    render_mesh(
        &high,
        clay(),
        FACE_CAM.0,
        FACE_CAM.1,
        &out.join("2_sculpted_face.png"),
        (480, 480),
    );
    render_mesh(
        &high,
        clay(),
        BACK_CAM.0,
        BACK_CAM.1,
        &out.join("2_sculpted_back.png"),
        (480, 600),
    );

    // 2a. Hands: their own fine mesh (2 mm), tucked into the cuffs.
    let hand = Hand::left();
    let hands_high = hand.mesh(0.002);
    lap(
        &format!("2a hands: {} tris at 2 mm", hands_high.triangles()),
        &mut t,
    );
    render_mesh(
        &concat(&high, &hands_high),
        clay(),
        HAND_CAM.0,
        HAND_CAM.1,
        &out.join("2a_hand.png"),
        (480, 420),
    );

    // 2b. Game mesh: quadric decimation, body and hands on their own budgets.
    // 2c. Head: its own 1.8 mm mesh, sculpted with fine brushes.
    let head = Head::new();
    let mut hs = SculptMesh::new(&head.mesh(0.0018));
    let head_dabs = sculpt_head(&mut hs);
    let head_high = hs.to_mesh();
    lap(
        &format!(
            "2c head: {} tris at 1.8 mm, {head_dabs} dabs",
            head_high.triangles()
        ),
        &mut t,
    );
    let with_head = concat(&concat(&high, &hands_high), &head_high);
    for (name, cam) in [
        ("2c_head_front", FACE_CAM),
        ("2c_head_34", FACE34_CAM),
        ("2c_head_profile", PROFILE_CAM),
    ] {
        render_mesh(
            &with_head,
            clay(),
            cam.0,
            cam.1,
            &out.join(format!("{name}.png")),
            (480, 480),
        );
    }

    let low = concat(
        &concat(&decimate(&high, 40_000), &decimate(&hands_high, 7_000)),
        &decimate(&head_high, 12_000),
    );
    let high = concat(&high, &hands_high);
    lap(
        &format!(
            "2b decimate: {} → {} tris",
            high.triangles(),
            low.triangles()
        ),
        &mut t,
    );
    render_mesh(
        &low,
        clay(),
        BODY_CAM.0,
        BODY_CAM.1,
        &out.join("2b_game_mesh.png"),
        (480, 600),
    );

    // 3. Unwrap, with more texels on the mask and the hands.
    let uw = unwrap(
        &low,
        &UnwrapOptions {
            angle_limit: 62.0,
            margin: 0.004,
            density: Some(|p| {
                if p[1] > 1.50 {
                    3.6
                } else if p[0].abs() > 0.52 {
                    2.2
                } else {
                    1.0
                }
            }),
            ..UnwrapOptions::default()
        },
    );
    let mesh = uw.mesh;
    lap(
        &format!(
            "3 unwrap: {} charts ({} planar), overlap {:.4}, angle err {:.3} rad",
            uw.charts,
            uw.fallbacks,
            overlap_fraction(&mesh, 1024),
            angle_distortion(&mesh)
        ),
        &mut t,
    );
    std::fs::write(
        out.join("3_uv_layout.png"),
        png::encode(1024, 1024, &uv_layout(&mesh, &uw.chart_of_face, 1024)),
    )
    .expect("layout");
    let mut checker = Material::standard(Color::WHITE, 0.0, 0.7);
    checker.map = Some(Tex3::checker(
        1024,
        64,
        Color::rgb(236, 236, 236),
        Color::rgb(60, 60, 70),
    ));
    render_mesh(
        &mesh,
        checker,
        BODY_CAM.0,
        BODY_CAM.1,
        &out.join("3_uv_checker.png"),
        (480, 600),
    );

    // 4. Paint.
    let (tex, painter) = paint(&mesh, &high, &head_high, &body, &hand, &head, 2048);
    let png_bytes = png::encode(tex.width, tex.height, &tex.to_rgba8());
    std::fs::write(out.join("assassin_basecolor.png"), &png_bytes).expect("texture");
    lap(
        &format!(
            "4 paint: 2048² texture, {:.0}% of texels used",
            painter.coverage() * 100.0
        ),
        &mut t,
    );

    // 5. Rig.
    let k = skeleton();
    let skin = auto_weights(&mesh, &k);
    lap(
        &format!("5 rig: {} bones, bone-heat weights", k.bones.len()),
        &mut t,
    );
    let hue = |b: u16| -> [f32; 3] {
        let h = f32::from(b) * 0.618_034 % 1.0 * 6.0;
        let x = 1.0 - (h % 2.0 - 1.0).abs();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        match h as u32 {
            0 => [1.0, x, 0.0],
            1 => [x, 1.0, 0.0],
            2 => [0.0, 1.0, x],
            3 => [0.0, x, 1.0],
            4 => [x, 0.0, 1.0],
            _ => [1.0, 0.0, x],
        }
    };
    let colors: Vec<[f32; 3]> = (0..mesh.positions.len())
        .map(|i| {
            let mut c = [0.0; 3];
            for s in 0..4 {
                c = add(c, scale(hue(skin.joints[i][s]), skin.weights[i][s]));
            }
            c
        })
        .collect();
    let mut wtex = Texture::new(1024, 1024, [0.0, 0.0, 0.0, 1.0]);
    let wp = Painter::new(&mesh, 1024, 1024);
    wp.bake_vertex(&mut wtex, &colors, |v, b| {
        let c = add(add(scale(v[0], b[0]), scale(v[1], b[1])), scale(v[2], b[2]));
        Some([c[0], c[1], c[2], 1.0])
    });
    wtex.dilate(&wp.covered, 4);
    let mut wm = Material::standard(Color::WHITE, 0.0, 0.8);
    wm.map = Some(Tex3::from_rgba8(1024, 1024, &wtex.to_rgba8()));
    render_mesh(
        &mesh,
        wm,
        BODY_CAM.0,
        BODY_CAM.1,
        &out.join("5_weights.png"),
        (480, 600),
    );

    // 6–7. Animate and export.
    check_clip("stalk", &k, 1.3, stalk);
    check_clip("idle", &k, 6.0, idle);
    check_clip("search", &k, 5.0, search);
    let anims = vec![
        clip("stalk", &k, 1.3, stalk),
        clip("idle", &k, 6.0, idle),
        clip("search", &k, 5.0, search),
    ];
    let doc = build_gltf(&mesh, &skin, &k, png_bytes, anims);
    let glb = write_glb(&doc);
    std::fs::write(out.join("assassin.glb"), &glb).expect("glb");
    #[allow(clippy::cast_precision_loss)]
    let mb = glb.len() as f32 / 1.0e6;
    lap(&format!("6-7 animate + export: {mb:.1} MB glb"), &mut t);

    // Read the file back and render only from it.
    let g = parse_glb(&glb).expect("the exported file parses");
    let textures: Vec<Option<Tex3>> = g
        .textures
        .iter()
        .map(|src| {
            let im = &g.images[(*src)?];
            let d = png::decode(&im.bytes).ok()?;
            Some(Tex3::from_rgba8(d.width, d.height, &d.rgba))
        })
        .collect();
    let names: Vec<&str> = g.animations.iter().map(|a| a.name.as_str()).collect();
    println!(
        "   re-read: {} nodes, {} skin joints, clips {names:?}",
        g.nodes.len(),
        g.skins[0].joints.len()
    );
    let render_pose = |clip: Option<usize>,
                       time: f32,
                       eye: [f32; 3],
                       target: [f32; 3],
                       size: (u32, u32),
                       path: &FsPath| {
        let mut s = Scene::new();
        stage(&mut s, true);
        let ids = import_gltf_textured(&mut s, &g, None, &textures);
        if let Some(c) = clip {
            apply_animation(&mut s, &g, &ids, c, time);
        }
        let cam = Camera::perspective(
            Vec3::new(eye[0], eye[1], eye[2]),
            Vec3::new(target[0], target[1], target[2]),
            0.62,
        );
        let (img, _) = Renderer::new(size.0, size.1)
            .samples(2)
            .render(&mut s, &cam);
        save_png(path, &img);
    };
    render_pose(
        None,
        0.0,
        BODY_CAM.0,
        BODY_CAM.1,
        (480, 600),
        &out.join("4_painted.png"),
    );
    render_pose(
        None,
        0.0,
        BACK_CAM.0,
        BACK_CAM.1,
        (480, 600),
        &out.join("4_painted_back.png"),
    );
    render_pose(
        None,
        0.0,
        FACE_CAM.0,
        FACE_CAM.1,
        (480, 480),
        &out.join("4_painted_face.png"),
    );
    render_pose(
        None,
        0.0,
        FACE34_CAM.0,
        FACE34_CAM.1,
        (480, 480),
        &out.join("4_painted_face_34.png"),
    );
    render_pose(
        None,
        0.0,
        PROFILE_CAM.0,
        PROFILE_CAM.1,
        (480, 480),
        &out.join("4_painted_face_profile.png"),
    );
    render_pose(
        None,
        0.0,
        HAND_CAM.0,
        HAND_CAM.1,
        (480, 420),
        &out.join("4_painted_hand.png"),
    );
    if let Some(c) = names.iter().position(|n| *n == "idle") {
        render_pose(
            Some(c),
            1.0,
            [0.75, 1.0, 0.55],
            [0.26, 0.82, 0.0],
            (480, 420),
            &out.join("4_idle_hand.png"),
        );
    }
    let frames = out.join("frames");
    std::fs::create_dir_all(&frames).expect("frames dir");
    for (ci, name) in names.iter().enumerate() {
        let len = g.animations[ci].duration();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = (len * 15.0).round() as usize;
        let dir = frames.join(name);
        std::fs::create_dir_all(&dir).expect("clip dir");
        for f in 0..n {
            #[allow(clippy::cast_precision_loss)]
            let time = f as f32 / 15.0;
            let eye = if *name == "stalk" {
                [3.0, 1.25, 1.1]
            } else {
                [1.9, 1.35, 2.4]
            };
            render_pose(
                Some(ci),
                time,
                eye,
                [0.0, 0.9, 0.0],
                (400, 440),
                &dir.join(format!("{f:04}.png")),
            );
        }
        if *name == "stalk" {
            // A close look at the feet, side on, twice as many frames.
            let feet = frames.join("stalk_feet");
            std::fs::create_dir_all(&feet).expect("feet dir");
            for f in 0..2 * n {
                #[allow(clippy::cast_precision_loss)]
                let time = f as f32 / 30.0;
                render_pose(
                    Some(ci),
                    time,
                    [1.25, 0.32, 0.25],
                    [0.0, 0.22, 0.0],
                    (480, 300),
                    &feet.join(format!("{f:04}.png")),
                );
            }
        }
    }
    lap("render: stills and clip frames from the .glb", &mut t);
    println!(
        "total {:.1}s → {}",
        t0.elapsed().as_secs_f32(),
        out.display()
    );
}
