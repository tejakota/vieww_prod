//! Small, exact-enough 3D math: vectors, rotations, rigid poses.
//!
//! Conventions used across the whole workspace:
//!
//! * **World**: right-handed, metres, **+y up**. A capture's subject sits
//!   near the world origin once the capture plan has anchored it.
//! * **Camera**: the computer-vision convention — **+x right, +y down,
//!   +z forward** (the direction the lens looks). Device SDKs that use
//!   another convention (ARKit's camera looks down −z with +y up) are
//!   converted once, in their capture adapter, never downstream.
//! * A [`Pose`] is **camera-to-world**: `pose.apply(p_cam)` is that point
//!   in the world.

use std::ops::{Add, AddAssign, Div, Index, Mul, Neg, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3::new(0.0, 0.0, 0.0);
    pub const X: Vec3 = Vec3::new(1.0, 0.0, 0.0);
    pub const Y: Vec3 = Vec3::new(0.0, 1.0, 0.0);
    pub const Z: Vec3 = Vec3::new(0.0, 0.0, 1.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Vec3 { x, y, z }
    }
    pub fn splat(v: f32) -> Self {
        Vec3::new(v, v, v)
    }
    pub fn from_array(a: [f32; 3]) -> Self {
        Vec3::new(a[0], a[1], a[2])
    }
    pub fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
    pub fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn length_sq(self) -> f32 {
        self.dot(self)
    }
    /// Unit vector, or zero for a zero-length input (never NaN).
    pub fn normalized(self) -> Vec3 {
        let l = self.length();
        if l > 1e-12 {
            self / l
        } else {
            Vec3::ZERO
        }
    }
    pub fn mul_elem(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    pub fn min(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    pub fn abs(self) -> Vec3 {
        Vec3::new(self.x.abs(), self.y.abs(), self.z.abs())
    }
    pub fn lerp(self, o: Vec3, t: f32) -> Vec3 {
        self + (o - self) * t
    }
    pub fn distance(self, o: Vec3) -> f32 {
        (self - o).length()
    }
    pub fn max_elem(self) -> f32 {
        self.x.max(self.y).max(self.z)
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Vec3) {
        *self = *self + o;
    }
}
impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, s: f32) -> Vec3 {
        Vec3::new(self.x * s, self.y * s, self.z * s)
    }
}
impl Div<f32> for Vec3 {
    type Output = Vec3;
    fn div(self, s: f32) -> Vec3 {
        Vec3::new(self.x / s, self.y / s, self.z / s)
    }
}
impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        Vec3::new(-self.x, -self.y, -self.z)
    }
}
impl Index<usize> for Vec3 {
    type Output = f32;
    fn index(&self, i: usize) -> &f32 {
        match i {
            0 => &self.x,
            1 => &self.y,
            _ => &self.z,
        }
    }
}

/// A 3×3 matrix, row-major. Used for rotations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat3 {
    pub m: [[f32; 3]; 3],
}

impl Mat3 {
    pub const IDENTITY: Mat3 = Mat3 {
        m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };

    pub fn from_rows(r0: Vec3, r1: Vec3, r2: Vec3) -> Mat3 {
        Mat3 {
            m: [r0.to_array(), r1.to_array(), r2.to_array()],
        }
    }
    pub fn from_cols(c0: Vec3, c1: Vec3, c2: Vec3) -> Mat3 {
        Mat3::from_rows(c0, c1, c2).transpose()
    }
    pub fn row(&self, i: usize) -> Vec3 {
        Vec3::from_array(self.m[i])
    }
    pub fn col(&self, j: usize) -> Vec3 {
        Vec3::new(self.m[0][j], self.m[1][j], self.m[2][j])
    }
    pub fn transpose(&self) -> Mat3 {
        let mut t = [[0.0; 3]; 3];
        for (i, row) in t.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = self.m[j][i];
            }
        }
        Mat3 { m: t }
    }
    pub fn mul_vec(&self, v: Vec3) -> Vec3 {
        Vec3::new(self.row(0).dot(v), self.row(1).dot(v), self.row(2).dot(v))
    }
    pub fn mul_mat(&self, o: &Mat3) -> Mat3 {
        let mut r = [[0.0; 3]; 3];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = self.row(i).dot(o.col(j));
            }
        }
        Mat3 { m: r }
    }
    /// Rodrigues: rotation by `angle` radians about unit `axis`.
    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Mat3 {
        let a = axis.normalized();
        let (s, c) = angle.sin_cos();
        let t = 1.0 - c;
        Mat3 {
            m: [
                [
                    t * a.x * a.x + c,
                    t * a.x * a.y - s * a.z,
                    t * a.x * a.z + s * a.y,
                ],
                [
                    t * a.x * a.y + s * a.z,
                    t * a.y * a.y + c,
                    t * a.y * a.z - s * a.x,
                ],
                [
                    t * a.x * a.z - s * a.y,
                    t * a.y * a.z + s * a.x,
                    t * a.z * a.z + c,
                ],
            ],
        }
    }
    /// Rotation for a small rotation vector `w` (axis × angle).
    pub fn exp(w: Vec3) -> Mat3 {
        let angle = w.length();
        if angle < 1e-9 {
            return Mat3::IDENTITY;
        }
        Mat3::from_axis_angle(w / angle, angle)
    }
    pub fn rot_y(angle: f32) -> Mat3 {
        Mat3::from_axis_angle(Vec3::Y, angle)
    }
    pub fn rot_x(angle: f32) -> Mat3 {
        Mat3::from_axis_angle(Vec3::X, angle)
    }
    /// The rotation angle (radians) of a rotation matrix.
    pub fn angle(&self) -> f32 {
        let tr = self.m[0][0] + self.m[1][1] + self.m[2][2];
        ((tr - 1.0) * 0.5).clamp(-1.0, 1.0).acos()
    }
    /// Re-orthonormalise (Gram–Schmidt on the columns) after accumulation.
    pub fn orthonormalized(&self) -> Mat3 {
        let c0 = self.col(0).normalized();
        let c1 = (self.col(1) - c0 * c0.dot(self.col(1))).normalized();
        let c2 = c0.cross(c1);
        Mat3::from_cols(c0, c1, c2)
    }
}

/// A rigid transform: `apply(p) = r · p + t`. As a camera pose it is
/// camera-to-world (see the module docs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub r: Mat3,
    pub t: Vec3,
}

impl Default for Pose {
    fn default() -> Self {
        Pose::IDENTITY
    }
}

impl Pose {
    pub const IDENTITY: Pose = Pose {
        r: Mat3::IDENTITY,
        t: Vec3::ZERO,
    };

    pub fn new(r: Mat3, t: Vec3) -> Pose {
        Pose { r, t }
    }
    pub fn apply(&self, p: Vec3) -> Vec3 {
        self.r.mul_vec(p) + self.t
    }
    pub fn rotate(&self, v: Vec3) -> Vec3 {
        self.r.mul_vec(v)
    }
    pub fn inverse(&self) -> Pose {
        let rt = self.r.transpose();
        Pose {
            r: rt,
            t: -rt.mul_vec(self.t),
        }
    }
    /// `self ∘ o`: apply `o` first, then `self`.
    pub fn compose(&self, o: &Pose) -> Pose {
        Pose {
            r: self.r.mul_mat(&o.r),
            t: self.r.mul_vec(o.t) + self.t,
        }
    }
    /// Where the camera is, in the world.
    pub fn position(&self) -> Vec3 {
        self.t
    }
    /// The world direction the camera looks along (its +z).
    pub fn forward(&self) -> Vec3 {
        self.r.col(2)
    }
    /// A camera at `eye` looking at `target`, world `up` as a hint.
    /// Camera convention: +z forward, +y down, +x right.
    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Pose {
        let z = (target - eye).normalized();
        let mut x = z.cross(up).normalized();
        if x.length_sq() < 1e-12 {
            x = z.cross(Vec3::X).normalized();
        }
        // +y is down in camera space, so y = z × x points down when up is up.
        let y = z.cross(x);
        Pose {
            r: Mat3::from_cols(x, y, z),
            t: eye,
        }
    }
    /// Rotation-angle and translation distance between two poses — used to
    /// judge tracking error and "has the phone moved enough".
    pub fn delta(&self, o: &Pose) -> (f32, f32) {
        let d = self.inverse().compose(o);
        (d.r.angle(), d.t.length())
    }
}

/// A tiny deterministic PRNG (PCG32). The workspace takes no `rand`
/// dependency; every "random" here is reproducible from a seed.
#[derive(Debug, Clone)]
pub struct Rng {
    state: u64,
    inc: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        let mut r = Rng {
            state: 0,
            inc: (seed << 1) | 1,
        };
        r.next_u32();
        r.state = r.state.wrapping_add(seed ^ 0x853c_49e6_748f_ea9b);
        r.next_u32();
        r
    }
    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }
    /// Uniform in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }
    /// Standard normal (Box–Muller).
    pub fn normal(&mut self) -> f32 {
        let u1 = self.f32().max(1e-7);
        let u2 = self.f32();
        (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn pose_inverse_round_trips() {
        let p = Pose::new(
            Mat3::from_axis_angle(Vec3::new(1.0, 2.0, 3.0), 0.7),
            Vec3::new(0.3, -1.0, 2.0),
        );
        let q = Vec3::new(0.5, 0.25, -0.75);
        assert!(close(p.inverse().apply(p.apply(q)), q));
        assert!(close(p.compose(&p.inverse()).apply(q), q));
    }

    #[test]
    fn look_at_points_the_lens_at_the_target_with_y_down() {
        let p = Pose::look_at(Vec3::new(0.0, 0.0, 2.0), Vec3::ZERO, Vec3::Y);
        assert!(close(p.forward(), Vec3::new(0.0, 0.0, -1.0)));
        // Camera +y is down: world -y.
        assert!(close(p.rotate(Vec3::Y), Vec3::new(0.0, -1.0, 0.0)));
        // The target is straight ahead in camera space.
        let c = p.inverse().apply(Vec3::ZERO);
        assert!(close(c, Vec3::new(0.0, 0.0, 2.0)));
    }

    #[test]
    fn exp_and_angle_agree() {
        let r = Mat3::exp(Vec3::new(0.0, 0.3, 0.0));
        assert!((r.angle() - 0.3).abs() < 1e-5);
    }

    #[test]
    fn rng_is_deterministic_and_roughly_normal() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        assert_eq!(a.next_u32(), b.next_u32());
        let n = 20_000;
        let mut s = 0.0;
        let mut s2 = 0.0;
        for _ in 0..n {
            let x = a.normal();
            s += x;
            s2 += x * x;
        }
        let mean = s / n as f32;
        let var = s2 / n as f32 - mean * mean;
        assert!(
            mean.abs() < 0.05 && (var - 1.0).abs() < 0.08,
            "{mean} {var}"
        );
    }
}
