//! Sphere-traced pictures of the test scene: colour and true depth.

use three_core::{DepthMap, Intrinsics, Pose, RgbImage, Vec3};

use crate::subject::{noise3, Material, Subject, BOUND_C, BOUND_R};

/// Where the subject sits: a small stone courtyard, all fixed in the world —
/// paving underfoot, a low sandstone wall behind with open sky above it, a
/// planter with a shrub to one side and a stone pillar to the other. The
/// subject sits on a swivel bench, so in a turn-in-place capture the person
/// and bench turn while the courtyard does not — the reconstruction must
/// tell them apart, and model both.
#[derive(Debug, Clone, Copy)]
pub struct Scene {
    pub subject: Subject,
    /// Subject-to-world: where the person (and their bench) is, and how
    /// they are turned.
    pub subject_pose: Pose,
}

pub const FLOOR_Y: f32 = -0.95;
pub const WALL_Z: f32 = -1.9;
/// Top of the courtyard wall; above it is sky (no depth return).
pub const WALL_TOP: f32 = 0.45;
const PLANTER_C: Vec3 = Vec3::new(-1.95, FLOOR_Y + 0.25, -0.55);
const PLANTER_H: Vec3 = Vec3::new(0.32, 0.25, 0.55);
const BUSH_C: Vec3 = Vec3::new(-1.95, FLOOR_Y + 0.85, -0.55);
const PILLAR_C: Vec3 = Vec3::new(1.7, FLOOR_Y + 0.9, -1.15);
const PILLAR_H: Vec3 = Vec3::new(0.17, 0.9, 0.17);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Subject(Material),
    Floor,
    Wall,
    Planter,
    Bush,
    Pillar,
}

fn sd_box(p: Vec3, c: Vec3, h: Vec3, r: f32) -> f32 {
    let q = (p - c).abs() - h + Vec3::splat(r);
    q.max(Vec3::ZERO).length() + q.x.max(q.y).max(q.z).min(0.0) - r
}

fn hash2(a: i32, b: i32) -> f32 {
    let mut h = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

impl Scene {
    fn subject_local(&self, p: Vec3) -> Vec3 {
        self.subject_pose.inverse().apply(p)
    }

    /// The courtyard alone.
    fn env_sdf(p: Vec3) -> (f32, Hit) {
        let mut best = (p.y - FLOOR_Y, Hit::Floor);
        // The wall: a slab 0.3 m thick, behind the subject, with a top.
        let wall = sd_box(
            p,
            Vec3::new(0.0, (FLOOR_Y + WALL_TOP) * 0.5, WALL_Z - 0.15),
            Vec3::new(4.0, (WALL_TOP - FLOOR_Y) * 0.5, 0.15),
            0.02,
        );
        if wall < best.0 {
            best = (wall, Hit::Wall);
        }
        let planter = sd_box(p, PLANTER_C, PLANTER_H, 0.03);
        if planter < best.0 {
            best = (planter, Hit::Planter);
        }
        // A lumpy shrub: a sphere roughened by noise (kept a distance bound).
        let bush = (p - BUSH_C).length() - 0.42 - 0.05 * noise3(p * 7.0);
        if bush * 0.8 < best.0 {
            best = (bush * 0.8, Hit::Bush);
        }
        let pillar = sd_box(p, PILLAR_C, PILLAR_H, 0.04);
        if pillar < best.0 {
            best = (pillar, Hit::Pillar);
        }
        best
    }

    fn sdf(&self, p: Vec3) -> (f32, Hit) {
        let (s, m) = self.subject.sdf(self.subject_local(p));
        let env = Self::env_sdf(p);
        if s < env.0 {
            (s, Hit::Subject(m))
        } else {
            env
        }
    }

    /// March one world ray. Returns the hit distance along the ray.
    fn trace(&self, o: Vec3, d: Vec3, max_t: f32) -> Option<(f32, Hit)> {
        let mut t = 0.02;
        for _ in 0..220 {
            let p = o + d * t;
            let (dist, hit) = self.sdf(p);
            if dist < 0.0004 * t.max(0.5) {
                return Some((t, hit));
            }
            t += dist * 0.9;
            if t > max_t {
                return None;
            }
        }
        None
    }

    fn normal(&self, p: Vec3, hit: Hit) -> Vec3 {
        match hit {
            Hit::Floor => Vec3::Y,
            Hit::Subject(_) => {
                let local = self.subject_local(p);
                self.subject_pose.rotate(self.subject.normal(local))
            }
            _ => {
                let e = 0.002;
                let f = |q: Vec3| Self::env_sdf(q).0;
                Vec3::new(
                    f(p + Vec3::X * e) - f(p - Vec3::X * e),
                    f(p + Vec3::Y * e) - f(p - Vec3::Y * e),
                    f(p + Vec3::Z * e) - f(p - Vec3::Z * e),
                )
                .normalized()
            }
        }
    }

    fn albedo(&self, p: Vec3, hit: Hit) -> Vec3 {
        match hit {
            Hit::Subject(m) => self.subject.albedo(self.subject_local(p), m),
            Hit::Floor => {
                // Square paving slabs, each its own tone, with grout lines.
                let s = 0.45;
                let (u, v) = (p.x / s, p.z / s);
                let (iu, iv) = (u.floor() as i32, v.floor() as i32);
                let (fu, fv) = (u - u.floor(), v - v.floor());
                let edge = fu.min(1.0 - fu).min(fv).min(1.0 - fv) * s;
                let tone = 0.78 + 0.32 * hash2(iu, iv);
                let n = noise3(p * 9.0);
                let stone = Vec3::new(0.56, 0.53, 0.48) * tone * (0.85 + 0.25 * n);
                if edge < 0.012 {
                    Vec3::new(0.20, 0.19, 0.17)
                } else {
                    stone
                }
            }
            Hit::Wall => {
                // Sandstone blocks in courses, with carved vertical bands.
                let course = ((p.y - FLOOR_Y) / 0.28).floor() as i32;
                let off = if course % 2 == 0 { 0.0 } else { 0.3 };
                let bx = ((p.x + off) / 0.6).floor() as i32;
                let fy = ((p.y - FLOOR_Y) / 0.28).rem_euclid(1.0);
                let fx = ((p.x + off) / 0.6).rem_euclid(1.0);
                let joint = fy.min(1.0 - fy) * 0.28 < 0.008 || fx.min(1.0 - fx) * 0.6 < 0.008;
                let n = noise3(Vec3::new(p.x, p.y, 0.0) * 18.0);
                let tone = 0.85 + 0.25 * hash2(bx, course);
                if joint {
                    Vec3::new(0.36, 0.26, 0.17)
                } else {
                    Vec3::new(0.72, 0.50, 0.29) * (0.78 + 0.3 * n) * tone
                }
            }
            Hit::Planter => {
                let n = noise3(p * 14.0);
                Vec3::new(0.46, 0.27, 0.20) * (0.8 + 0.3 * n)
            }
            Hit::Bush => {
                let n = noise3(p * 22.0);
                let m = noise3(p * 5.0 + Vec3::splat(3.0));
                Vec3::new(0.16 + 0.1 * m, 0.36 + 0.12 * n, 0.12) * (0.65 + 0.5 * n)
            }
            Hit::Pillar => {
                let n = noise3(p * 11.0);
                let ring = ((p.y * 3.5).sin() * 0.5 + 0.5).powi(8);
                Vec3::new(0.80, 0.78, 0.72) * (0.8 + 0.2 * n) * (1.0 - 0.25 * ring)
            }
        }
    }

    /// Lighting is fixed to the world, like daylight in a courtyard: the
    /// same spot looks the same from every side (until the phone's own
    /// exposure changes — see [`SimOptions::auto_exposure`]).
    ///
    /// [`SimOptions::auto_exposure`]: crate::SimOptions::auto_exposure
    fn shade(&self, p: Vec3, hit: Hit) -> Vec3 {
        let n = self.normal(p, hit);
        let albedo = self.albedo(p, hit);
        let key = Vec3::new(0.35, 0.8, 0.5).normalized();
        let diffuse = n.dot(key).max(0.0);
        let sky = 0.5 + 0.5 * n.y;
        let light = 0.38 + 0.5 * diffuse + 0.22 * sky;
        albedo * light
    }

    /// The sky, where a ray meets nothing.
    fn sky(d: Vec3) -> [u8; 3] {
        let t = d.y.clamp(-0.2, 1.0);
        let c = Vec3::new(0.62, 0.74, 0.88).lerp(Vec3::new(0.34, 0.52, 0.80), t.max(0.0));
        to_srgb8(c)
    }

    /// Render true depth (metres along +z, 0 = nothing within 7 m) and
    /// colour from a camera. Either output can be skipped.
    pub fn render(
        &self,
        pose: &Pose,
        k: &Intrinsics,
        want_color: bool,
    ) -> (Option<RgbImage>, DepthMap) {
        let w = k.width;
        let h = k.height;
        let mut depth = DepthMap::new(w, h);
        let mut color = if want_color {
            Some(RgbImage::new(w, h))
        } else {
            None
        };
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .min(8) as u32;
        let rows_per = h.div_ceil(threads);
        let o = pose.position();
        let results: Vec<(u32, Vec<f32>, Vec<u8>)> = std::thread::scope(|s| {
            let mut handles = Vec::new();
            for ti in 0..threads {
                let y0 = ti * rows_per;
                let y1 = (y0 + rows_per).min(h);
                handles.push(s.spawn(move || {
                    let mut dep = Vec::with_capacity(((y1 - y0) * w) as usize);
                    let mut col = Vec::with_capacity(if want_color {
                        ((y1 - y0) * w * 3) as usize
                    } else {
                        0
                    });
                    for y in y0..y1 {
                        for x in 0..w {
                            let ray_c = k.ray(x as f32 + 0.5, y as f32 + 0.5);
                            let d = pose.rotate(ray_c);
                            match self.trace(o, d, 7.0) {
                                Some((t, hit)) => {
                                    dep.push(t * ray_c.z);
                                    if want_color {
                                        let c = self.shade(o + d * t, hit);
                                        col.extend_from_slice(&to_srgb8(c));
                                    }
                                }
                                None => {
                                    dep.push(0.0);
                                    if want_color {
                                        col.extend_from_slice(&Self::sky(d));
                                    }
                                }
                            }
                        }
                    }
                    (y0, dep, col)
                }));
            }
            handles
                .into_iter()
                .map(|h| h.join().expect("render thread"))
                .collect()
        });
        for (y0, dep, col) in results {
            let start = (y0 * w) as usize;
            depth.depth[start..start + dep.len()].copy_from_slice(&dep);
            if let Some(c) = color.as_mut() {
                c.data[start * 3..start * 3 + col.len()].copy_from_slice(&col);
            }
        }
        for (d, c) in depth.depth.iter().zip(depth.confidence.iter_mut()) {
            *c = if *d > 0.0 { 2 } else { 0 };
        }
        (color, depth)
    }

    /// Distance from a world point to the courtyard's surfaces (not the
    /// subject). Used by tools to score the reconstructed surroundings.
    pub fn surroundings_distance(p: Vec3) -> f32 {
        Self::env_sdf(p).0
    }

    /// Whether a world point lies on the subject (within `eps` of its
    /// surface) rather than the room. Used by tests to score segmentation.
    pub fn on_subject(&self, p: Vec3, eps: f32) -> bool {
        let local = self.subject_local(p);
        (local - BOUND_C).length() < BOUND_R + eps && self.subject.distance(local).abs() < eps
    }
}

fn to_srgb8(c: Vec3) -> [u8; 3] {
    let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    [f(c.x), f(c.y), f(c.z)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subject::Expression;
    use three_core::Vec3;

    #[test]
    fn the_front_view_sees_the_person_nearer_than_the_wall() {
        let scene = Scene {
            subject: Subject::new(Expression::HOLD),
            subject_pose: Pose::IDENTITY,
        };
        let pose = Pose::look_at(
            Vec3::new(0.0, 0.0, 1.2),
            Vec3::new(0.0, -0.05, 0.0),
            Vec3::Y,
        );
        let k = Intrinsics::from_hfov(64, 48, 1.0);
        let (color, depth) = scene.render(&pose, &k, true);
        let centre = depth.at(32, 24);
        assert!(
            centre > 0.95 && centre < 1.2,
            "chest about 1.1 m away: {centre}"
        );
        // The red shirt dominates the middle of the picture.
        let c = color.unwrap().get(32, 26);
        assert!(c[0] > c[1] + 30, "red shirt in the middle: {c:?}");
    }
}
