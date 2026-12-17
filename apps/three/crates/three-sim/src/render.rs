//! Sphere-traced pictures of the test scene: colour and true depth.

use three_core::{DepthMap, Intrinsics, Pose, RgbImage, Vec3};

use crate::subject::{noise3, Material, Subject, BOUND_C, BOUND_R};

/// The room the subject sits in: a floor and a carved stone wall behind,
/// both fixed in the world. The subject sits on a swivel bench, so in a
/// turn-in-place capture the person and bench turn while the room does not
/// — the reconstruction must tell them apart.
#[derive(Debug, Clone, Copy)]
pub struct Scene {
    pub subject: Subject,
    /// Subject-to-world: where the person (and their bench) is, and how
    /// they are turned.
    pub subject_pose: Pose,
}

pub const FLOOR_Y: f32 = -0.95;
pub const WALL_Z: f32 = -1.9;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Subject(Material),
    Floor,
    Wall,
}

impl Scene {
    fn subject_local(&self, p: Vec3) -> Vec3 {
        self.subject_pose.inverse().apply(p)
    }

    fn sdf(&self, p: Vec3) -> (f32, Hit) {
        let floor = p.y - FLOOR_Y;
        let wall = p.z - WALL_Z;
        let (s, m) = self.subject.sdf(self.subject_local(p));
        let mut best = (s, Hit::Subject(m));
        if floor < best.0 {
            best = (floor, Hit::Floor);
        }
        if wall < best.0 {
            best = (wall, Hit::Wall);
        }
        best
    }

    /// March one world ray. Returns the hit distance along the ray.
    fn trace(&self, o: Vec3, d: Vec3, max_t: f32) -> Option<(f32, Hit)> {
        // Skip straight to the subject's bounding sphere when the ray would
        // otherwise only meet the room: big steps through empty air.
        let mut t = 0.02;
        for _ in 0..160 {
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
            Hit::Wall => Vec3::Z,
            Hit::Subject(_) => {
                let local = self.subject_local(p);
                self.subject_pose.rotate(self.subject.normal(local))
            }
        }
    }

    fn albedo(&self, p: Vec3, hit: Hit) -> Vec3 {
        match hit {
            Hit::Subject(m) => self.subject.albedo(self.subject_local(p), m),
            Hit::Floor => {
                let n = noise3(p * 6.0);
                Vec3::new(0.42, 0.36, 0.30) * (0.8 + 0.4 * n)
            }
            Hit::Wall => {
                // Sandstone with carved vertical bands.
                let band = ((p.x * 7.0).sin() * 0.5 + 0.5).powi(6);
                let n = noise3(Vec3::new(p.x, p.y, 0.0) * 18.0);
                Vec3::new(0.70, 0.46, 0.24) * (0.75 + 0.35 * n) * (1.0 - 0.35 * band)
            }
        }
    }

    /// Lighting is fixed to the world, like daylight in a room: the same
    /// spot looks the same from every side, which is what a phone sees.
    fn shade(&self, p: Vec3, hit: Hit) -> Vec3 {
        let n = self.normal(p, hit);
        let albedo = self.albedo(p, hit);
        let key = Vec3::new(0.35, 0.8, 0.5).normalized();
        let diffuse = n.dot(key).max(0.0);
        let sky = 0.5 + 0.5 * n.y;
        let light = 0.38 + 0.5 * diffuse + 0.22 * sky;
        albedo * light
    }

    /// Render true depth (metres along +z, 0 = nothing within 6 m) and
    /// colour from a camera. Either output can be skipped.
    pub fn render(&self, pose: &Pose, k: &Intrinsics, want_color: bool) -> (Option<RgbImage>, DepthMap) {
        let w = k.width;
        let h = k.height;
        let mut depth = DepthMap::new(w, h);
        let mut color = if want_color { Some(RgbImage::new(w, h)) } else { None };
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).min(8) as u32;
        let rows_per = h.div_ceil(threads);
        let o = pose.position();
        let results: Vec<(u32, Vec<f32>, Vec<u8>)> = std::thread::scope(|s| {
            let mut handles = Vec::new();
            for ti in 0..threads {
                let y0 = ti * rows_per;
                let y1 = (y0 + rows_per).min(h);
                handles.push(s.spawn(move || {
                    let mut dep = Vec::with_capacity(((y1 - y0) * w) as usize);
                    let mut col = Vec::with_capacity(if want_color { ((y1 - y0) * w * 3) as usize } else { 0 });
                    for y in y0..y1 {
                        for x in 0..w {
                            let ray_c = k.ray(x as f32 + 0.5, y as f32 + 0.5);
                            let d = pose.rotate(ray_c);
                            match self.trace(o, d, 6.0) {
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
                                        col.extend_from_slice(&[12, 10, 9]);
                                    }
                                }
                            }
                        }
                    }
                    (y0, dep, col)
                }));
            }
            handles.into_iter().map(|h| h.join().expect("render thread")).collect()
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
        let pose = Pose::look_at(Vec3::new(0.0, 0.0, 1.2), Vec3::new(0.0, -0.05, 0.0), Vec3::Y);
        let k = Intrinsics::from_hfov(64, 48, 1.0);
        let (color, depth) = scene.render(&pose, &k, true);
        let centre = depth.at(32, 24);
        assert!(centre > 0.95 && centre < 1.2, "chest about 1.1 m away: {centre}");
        // The red shirt dominates the middle of the picture.
        let c = color.unwrap().get(32, 26);
        assert!(c[0] > c[1] + 30, "red shirt in the middle: {c:?}");
    }
}
