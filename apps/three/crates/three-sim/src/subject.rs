//! The synthetic test subject: a seated person, built from signed-distance
//! primitives, with a face, curly hair and a red plaid shirt.
//!
//! It exists so every stage of `3` — guided capture, reconstruction, the
//! viewer — can be run and *measured* without a phone: the subject's exact
//! shape is known, so a reconstruction can be scored against the truth.
//! It is never presented as a real person (its depth source is
//! [`three_core::DepthSource::Synthetic`]).
//!
//! Subject space: metres, +y up, the person faces +z, the seat centre is
//! near `(0, -0.47, 0.05)` and the chest near the origin.

use three_core::{Mat3, Vec3};

/// What the person is doing at an instant — the front loop animates these.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Expression {
    /// 0 = neutral lips, 1 = broad smile with teeth.
    pub smile: f32,
    /// 0 = eyes open, 1 = closed.
    pub blink: f32,
    /// Head turn (radians, about +y) and nod (about +x).
    pub head_yaw: f32,
    pub head_pitch: f32,
}

impl Expression {
    /// The held pose for the main capture: a relaxed smile, eyes open.
    pub const HOLD: Expression = Expression {
        smile: 0.6,
        blink: 0.0,
        head_yaw: 0.0,
        head_pitch: 0.0,
    };

    /// The front loop's little performance over `t` in 0..duration seconds:
    /// a widening smile, one blink, a small head turn — returning to
    /// [`Expression::HOLD`] at the end so the loop meets the still model.
    pub fn performance(t: f32, duration: f32) -> Expression {
        let u = (t / duration).clamp(0.0, 1.0);
        let bump = (u * std::f32::consts::PI).sin();
        let blink = {
            let d = (u - 0.55).abs() / 0.05;
            if d < 1.0 {
                1.0 - d
            } else {
                0.0
            }
        };
        Expression {
            smile: 0.6 + 0.4 * bump,
            blink,
            head_yaw: 0.10 * (u * std::f32::consts::TAU).sin(),
            head_pitch: -0.04 * bump,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    Skin,
    Hair,
    Shirt,
    Pants,
    Bench,
}

// ---------------------------------------------------------------- primitives

fn sd_capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * h).length() - r
}

/// A good-enough ellipsoid distance (exact on the axes, Lipschitz ≤ 1 near
/// the surface for the mild aspect ratios used here).
fn sd_ellipsoid(p: Vec3, c: Vec3, r: Vec3) -> f32 {
    let q = p - c;
    let k0 = Vec3::new(q.x / r.x, q.y / r.y, q.z / r.z).length();
    let k1 = Vec3::new(q.x / (r.x * r.x), q.y / (r.y * r.y), q.z / (r.z * r.z)).length();
    if k1 < 1e-9 {
        return -r.x.min(r.y).min(r.z);
    }
    k0 * (k0 - 1.0) / k1
}

fn sd_round_box(p: Vec3, c: Vec3, half: Vec3, r: f32) -> f32 {
    let q = (p - c).abs() - half + Vec3::splat(r);
    q.max(Vec3::ZERO).length() + q.x.max(q.y).max(q.z).min(0.0) - r
}

/// Polynomial smooth minimum.
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// Value noise in 3D, 0..1, from an integer hash — deterministic.
pub fn noise3(p: Vec3) -> f32 {
    fn hash(x: i32, y: i32, z: i32) -> f32 {
        let mut h = (x as u32).wrapping_mul(0x8da6_b343)
            ^ (y as u32).wrapping_mul(0xd816_3841)
            ^ (z as u32).wrapping_mul(0xcb1a_b31f);
        h ^= h >> 13;
        h = h.wrapping_mul(0x5bd1_e995);
        h ^= h >> 15;
        (h & 0xffff) as f32 / 65535.0
    }
    let (fx, fy, fz) = (p.x.floor(), p.y.floor(), p.z.floor());
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (ux, uy, uz) = (s(p.x - fx), s(p.y - fy), s(p.z - fz));
    let mut acc = 0.0;
    for dz in 0..2 {
        for dy in 0..2 {
            for dx in 0..2 {
                let w = (if dx == 1 { ux } else { 1.0 - ux })
                    * (if dy == 1 { uy } else { 1.0 - uy })
                    * (if dz == 1 { uz } else { 1.0 - uz });
                acc += w * hash(ix + dx, iy + dy, iz + dz);
            }
        }
    }
    acc
}

// ------------------------------------------------------------------- subject

/// Colours of one test subject: so a demo feed is not five copies of one
/// person. Shape is shared; only the surface differs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// Shirt base, dark band, crossing, and thin line colours.
    pub shirt: [[u8; 3]; 4],
    pub pants: [u8; 3],
    pub skin: [u8; 3],
    pub hair: [u8; 3],
}

impl Look {
    pub const RED_PLAID: Look = Look {
        shirt: [[178, 36, 38], [120, 22, 28], [70, 14, 20], [222, 196, 186]],
        pants: [226, 218, 204],
        skin: [152, 102, 76],
        hair: [24, 19, 17],
    };
    pub const BLUE_PLAID: Look = Look {
        shirt: [[44, 82, 160], [26, 48, 104], [16, 28, 64], [236, 214, 120]],
        pants: [52, 50, 54],
        skin: [196, 146, 112],
        hair: [96, 62, 36],
    };
    pub const GREEN_CHECK: Look = Look {
        shirt: [[52, 128, 88], [30, 84, 56], [18, 48, 34], [240, 240, 232]],
        pants: [128, 108, 84],
        skin: [112, 74, 54],
        hair: [12, 10, 10],
    };
    pub const ALL: [Look; 3] = [Look::RED_PLAID, Look::BLUE_PLAID, Look::GREEN_CHECK];
}

/// The person. Cheap to copy.
#[derive(Debug, Clone, Copy)]
pub struct Subject {
    pub expr: Expression,
    pub look: Look,
}

const NECK_PIVOT: Vec3 = Vec3::new(0.0, 0.17, 0.0);
const HEAD_C: Vec3 = Vec3::new(0.0, 0.36, 0.02);
/// A bounding sphere for the whole subject, bench included.
pub const BOUND_C: Vec3 = Vec3::new(0.0, -0.12, 0.08);
pub const BOUND_R: f32 = 0.72;

impl Subject {
    pub fn new(expr: Expression) -> Subject {
        Subject {
            expr,
            look: Look::RED_PLAID,
        }
    }

    pub fn with_look(expr: Expression, look: Look) -> Subject {
        Subject { expr, look }
    }

    /// Head-local query point: the head turns/nods about the neck pivot.
    fn head_space(&self, p: Vec3) -> Vec3 {
        if self.expr.head_yaw == 0.0 && self.expr.head_pitch == 0.0 {
            return p;
        }
        let r = Mat3::rot_y(self.expr.head_yaw).mul_mat(&Mat3::rot_x(self.expr.head_pitch));
        // Inverse rotation of the query point about the pivot.
        r.transpose().mul_vec(p - NECK_PIVOT) + NECK_PIVOT
    }

    fn head_sdf(&self, h: Vec3) -> (f32, Material) {
        let skull = sd_ellipsoid(h, HEAD_C, Vec3::new(0.083, 0.112, 0.098));
        let jaw = sd_ellipsoid(h, Vec3::new(0.0, 0.30, 0.04), Vec3::new(0.066, 0.058, 0.07));
        let mut face = smin(skull, jaw, 0.03);
        let nose = sd_ellipsoid(
            h,
            Vec3::new(0.0, 0.352, 0.112),
            Vec3::new(0.016, 0.03, 0.024),
        );
        face = smin(face, nose, 0.012);
        for sx in [-1.0f32, 1.0] {
            let ear = sd_ellipsoid(
                h,
                Vec3::new(sx * 0.084, 0.352, 0.0),
                Vec3::new(0.012, 0.03, 0.02),
            );
            face = smin(face, ear, 0.006);
        }
        let neck = sd_capsule(
            h,
            Vec3::new(0.0, 0.13, 0.0),
            Vec3::new(0.0, 0.26, 0.012),
            0.048,
        );
        face = smin(face, neck, 0.02);
        // Curly hair: a cap whose hairline rises at the front, with bumps.
        let cap = sd_ellipsoid(
            h,
            Vec3::new(0.0, 0.392, -0.008),
            Vec3::new(0.097, 0.102, 0.113),
        );
        let hairline = (0.355 + 0.45 * h.z) - h.y;
        let curls = 0.008 * (noise3(h * 55.0) - 0.5);
        let hair = cap.max(hairline / 1.1) + curls;
        if hair < face {
            (hair, Material::Hair)
        } else {
            (face, Material::Skin)
        }
    }

    /// Signed distance from `p` (subject space) to the person + bench, and
    /// the material of the nearest part.
    pub fn sdf(&self, p: Vec3) -> (f32, Material) {
        // Cheap reject far from the subject.
        let bound = (p - BOUND_C).length() - BOUND_R;
        if bound > 0.05 {
            return (bound, Material::Shirt);
        }
        let mut best = self.head_sdf(self.head_space(p));

        // Torso and shoulders (shirt).
        let chest = sd_ellipsoid(p, Vec3::new(0.0, -0.08, 0.0), Vec3::new(0.18, 0.26, 0.115));
        let shoulders = sd_capsule(
            p,
            Vec3::new(-0.16, 0.11, -0.01),
            Vec3::new(0.16, 0.11, -0.01),
            0.065,
        );
        let belly = sd_ellipsoid(p, Vec3::new(0.0, -0.3, 0.02), Vec3::new(0.17, 0.13, 0.12));
        let mut shirt = smin(smin(chest, shoulders, 0.06), belly, 0.05);
        // Collar: a little ridge around the neck base.
        let collar = sd_capsule(
            p,
            Vec3::new(-0.06, 0.15, 0.03),
            Vec3::new(0.06, 0.15, 0.03),
            0.02,
        );
        shirt = smin(shirt, collar, 0.02);
        let mut skin_arm = f32::INFINITY;
        for sx in [-1.0f32, 1.0] {
            let shoulder = Vec3::new(sx * 0.19, 0.09, -0.01);
            let elbow = Vec3::new(sx * 0.225, -0.17, 0.05);
            let wrist = Vec3::new(sx * 0.075, -0.27, 0.24);
            let upper = sd_capsule(p, shoulder, elbow, 0.052);
            // Sleeves rolled to mid-forearm.
            let mid = elbow.lerp(wrist, 0.45);
            let fore_sleeve = sd_capsule(p, elbow, mid, 0.047);
            shirt = smin(shirt, smin(upper, fore_sleeve, 0.02), 0.03);
            let fore = sd_capsule(p, mid, wrist, 0.038);
            let hand = sd_ellipsoid(
                p,
                Vec3::new(sx * 0.032, -0.282, 0.275),
                Vec3::new(0.046, 0.03, 0.056),
            );
            skin_arm = skin_arm.min(smin(fore, hand, 0.02));
        }
        if shirt < best.0 {
            best = (shirt, Material::Shirt);
        }
        if skin_arm < best.0 {
            best = (skin_arm, Material::Skin);
        }
        // Hips and thighs (cream trousers).
        let hips = sd_round_box(
            p,
            Vec3::new(0.0, -0.40, 0.02),
            Vec3::new(0.17, 0.07, 0.11),
            0.05,
        );
        let mut pants = hips;
        for sx in [-1.0f32, 1.0] {
            let thigh = sd_capsule(
                p,
                Vec3::new(sx * 0.095, -0.41, 0.02),
                Vec3::new(sx * 0.11, -0.42, 0.40),
                0.074,
            );
            pants = smin(pants, thigh, 0.04);
        }
        if pants < best.0 {
            best = (pants, Material::Pants);
        }
        // A stone bench under the person.
        let bench = sd_round_box(
            p,
            Vec3::new(0.0, -0.545, 0.08),
            Vec3::new(0.34, 0.05, 0.27),
            0.01,
        );
        if bench < best.0 {
            best = (bench, Material::Bench);
        }
        best
    }

    pub fn distance(&self, p: Vec3) -> f32 {
        self.sdf(p).0
    }

    pub fn normal(&self, p: Vec3) -> Vec3 {
        let e = 0.0015;
        let d = |o: Vec3| self.distance(p + o);
        Vec3::new(
            d(Vec3::X * e) - d(Vec3::X * -e),
            d(Vec3::Y * e) - d(Vec3::Y * -e),
            d(Vec3::Z * e) - d(Vec3::Z * -e),
        )
        .normalized()
    }

    /// The surface colour (albedo, 0..1) at a surface point.
    pub fn albedo(&self, p: Vec3, m: Material) -> Vec3 {
        let rgb = |r: u8, g: u8, b: u8| Vec3::new(r as f32, g as f32, b as f32) / 255.0;
        match m {
            Material::Hair => {
                let n = noise3(p * 90.0);
                let [r, g, b] = self.look.hair;
                rgb(r, g, b) * (0.7 + 0.6 * n)
            }
            Material::Skin => self.face_color(self.head_space(p)),
            Material::Shirt => {
                // Red plaid: dark bands both ways, thin pale lines.
                let u = (p.x + 0.6 * p.z) * 9.0;
                let v = p.y * 9.0;
                let fu = u - u.floor();
                let fv = v - v.floor();
                let sh = self.look.shirt.map(|[r, g, b]| rgb(r, g, b));
                let mut c = sh[0];
                if fu < 0.28 || fv < 0.28 {
                    c = sh[1];
                }
                if fu < 0.28 && fv < 0.28 {
                    c = sh[2];
                }
                if (fu - 0.62).abs() < 0.035 || (fv - 0.62).abs() < 0.035 {
                    c = sh[3];
                }
                c * (0.92 + 0.16 * noise3(p * 140.0))
            }
            Material::Pants => {
                let [r, g, b] = self.look.pants;
                rgb(r, g, b) * (0.95 + 0.1 * noise3(p * 60.0))
            }
            Material::Bench => rgb(150, 112, 70) * (0.8 + 0.4 * noise3(p * 25.0)),
        }
    }

    /// Skin with the face painted on: eyes, brows, lips, a little stubble.
    fn face_color(&self, h: Vec3) -> Vec3 {
        let rgb = |r: u8, g: u8, b: u8| Vec3::new(r as f32, g as f32, b as f32) / 255.0;
        let [sr, sg, sb] = self.look.skin;
        let mut c = rgb(sr, sg, sb) * (0.94 + 0.12 * noise3(h * 70.0));
        let front = h.z > HEAD_C.z + 0.045 && h.y > 0.24 && h.y < 0.46;
        if !front {
            return c;
        }
        // Stubble on the jaw and upper lip.
        if h.y < 0.335 && h.y > 0.255 {
            c = c * 0.85;
        }
        // Eyes.
        for sx in [-1.0f32, 1.0] {
            let ex = h.x - sx * 0.033;
            let ey = h.y - 0.372;
            let lid = 0.011 * (1.0 - self.expr.blink);
            if (ex * ex) / (0.017 * 0.017) + (ey * ey) / (lid * lid).max(1e-8) < 1.0 {
                c = rgb(232, 226, 216);
                if ex * ex + ey * ey < 0.0075 * 0.0075 {
                    c = rgb(38, 24, 18);
                }
            } else if (ex * ex) / (0.019f32 * 0.019) + (ey * ey) / (0.013f32 * 0.013) < 1.0 {
                c = c * 0.75; // eyelid crease / lashes
            }
            // Brows.
            let by = h.y - (0.392 + 0.004 * (1.0 - (ex / 0.02).powi(2)));
            if ex.abs() < 0.024 && by.abs() < 0.0045 {
                c = rgb(30, 22, 18);
            }
        }
        // Lips: a curve that widens and lifts with the smile.
        let s = self.expr.smile;
        let half_w = 0.024 + 0.012 * s;
        if h.x.abs() < half_w {
            let curve = 0.316 + (0.9 + 4.0 * s) * h.x * h.x;
            let open = 0.002 + 0.005 * s;
            let dy = h.y - curve;
            if dy.abs() < open {
                c = if s > 0.75 && dy.abs() < open * 0.6 {
                    rgb(236, 230, 220)
                } else {
                    rgb(70, 28, 28)
                };
            } else if dy.abs() < open + 0.004 {
                c = rgb(128, 58, 56);
            }
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subject_is_solid_where_a_person_is_and_empty_around() {
        let s = Subject::new(Expression::HOLD);
        assert!(
            s.distance(Vec3::new(0.0, -0.08, 0.0)) < 0.0,
            "inside the chest"
        );
        assert!(s.distance(HEAD_C) < 0.0, "inside the head");
        assert!(s.distance(Vec3::new(0.0, 0.0, 0.6)) > 0.2, "air in front");
        assert!(s.distance(Vec3::new(0.0, 0.8, 0.0)) > 0.2, "air above");
    }

    #[test]
    fn the_sdf_is_close_to_a_distance_near_the_surface() {
        // Step along the +z ray in front of the chest: the reported
        // distance must not overshoot the true crossing (sphere tracing
        // relies on it).
        let s = Subject::new(Expression::HOLD);
        let mut z = 0.6f32;
        let mut steps = 0;
        while steps < 200 {
            let d = s.distance(Vec3::new(0.0, -0.05, z));
            if d < 1e-4 {
                break;
            }
            z -= d;
            steps += 1;
        }
        assert!(z > 0.09 && z < 0.14, "front of the chest at z={z}");
    }

    #[test]
    fn the_loop_returns_to_the_held_expression() {
        let end = Expression::performance(2.0, 2.0);
        assert!((end.smile - Expression::HOLD.smile).abs() < 1e-4);
        assert!(end.blink == 0.0 && end.head_yaw.abs() < 1e-4);
        let mid = Expression::performance(1.1, 2.0);
        assert!(mid.blink > 0.5 && mid.smile > 0.9);
    }
}
