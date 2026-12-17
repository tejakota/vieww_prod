//! The viewer's camera: Blender-style turntable orbit around the model.
//!
//! * **One finger** (or mouse drag) orbits: sideways turns the model round
//!   its vertical axis (yaw, unlimited — keep going all the way round),
//!   up/down tilts the view (pitch, limited short of straight up/down so
//!   the world never flips — Blender's *turntable* mode).
//! * **Pinch** (or wheel) zooms by moving the camera in and out, towards
//!   the point between the fingers, within limits scaled to the model.
//! * **Two fingers moving together** pan: the orbit centre slides in the
//!   screen plane, so a detail can be brought to the middle and orbited.
//! * **Double tap** flies back to the post's home view.
//! * **Flick** keeps spinning and slows down (inertia).
//!
//! The camera convention is the workspace's: camera-to-world [`Pose`],
//! +z forward, +y down.

use three_core::{HomeView, Pose, Vec3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orbit {
    pub target: Vec3,
    pub distance: f32,
    /// Radians; 0 looks from +z (the capture's front), increasing turns
    /// the camera counter-clockwise seen from above.
    pub yaw: f32,
    /// Radians; positive looks down from above.
    pub pitch: f32,
    /// Vertical field of view, radians.
    pub fov_y: f32,
    pub min_distance: f32,
    pub max_distance: f32,
    /// Spin velocity (radians/second of yaw, pitch) left from a flick.
    pub velocity: (f32, f32),
    home: HomeView,
    /// An in-flight "fly home": (start state, elapsed, duration).
    flight: Option<(OrbitState, f32, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct OrbitState {
    target: Vec3,
    distance: f32,
    yaw: f32,
    pitch: f32,
}

pub const MAX_PITCH: f32 = 1.45; // ~83°: never straight down, never flipped

impl Orbit {
    /// Open on a post's home view. `size` is the model's bounding diagonal
    /// (limits zoom).
    pub fn new(home: HomeView, size: f32) -> Orbit {
        Orbit {
            target: home.target,
            distance: home.distance,
            yaw: home.yaw,
            pitch: -home.pitch,
            fov_y: 0.75,
            min_distance: (size * 0.18).max(0.12),
            max_distance: size * 4.0,
            velocity: (0.0, 0.0),
            home,
            flight: None,
        }
    }

    pub fn home(&self) -> HomeView {
        self.home
    }

    /// Camera-to-world pose.
    pub fn pose(&self) -> Pose {
        let p = self.pitch.clamp(-MAX_PITCH, MAX_PITCH);
        let dir = Vec3::new(self.yaw.sin() * p.cos(), p.sin(), self.yaw.cos() * p.cos());
        Pose::look_at(self.target + dir * self.distance, self.target, Vec3::Y)
    }

    pub fn eye(&self) -> Vec3 {
        self.pose().position()
    }

    /// One-finger drag by `(dx, dy)` pixels in a view `height` pixels tall:
    /// dragging across the full height turns half a turn.
    pub fn orbit(&mut self, dx: f32, dy: f32, height: f32) {
        self.flight = None;
        let k = std::f32::consts::PI / height.max(1.0);
        // Drag right → the model turns right → the camera goes left.
        self.yaw -= dx * k;
        self.pitch = (self.pitch + dy * k).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Pinch by `scale` (>1 = fingers apart = closer), towards the screen
    /// point `focus` (pixels) of a `w × h` view: what is under the fingers
    /// stays under them, as in every maps and 3D app.
    pub fn zoom(&mut self, scale: f32, focus: (f32, f32), w: f32, h: f32) {
        self.flight = None;
        if !(scale.is_finite() && scale > 0.0) {
            return;
        }
        let new = (self.distance / scale).clamp(self.min_distance, self.max_distance);
        let actual = self.distance / new;
        // Move the target towards the focus ray by the share of the dolly.
        let (rx, ry) = self.screen_ray(focus, w, h);
        let pose = self.pose();
        let off = (pose.rotate(Vec3::X) * rx + pose.rotate(Vec3::Y) * ry) * self.distance;
        self.target += off * (1.0 - 1.0 / actual);
        self.distance = new;
    }

    /// Two-finger move by `(dx, dy)` pixels: slide the orbit centre so the
    /// model follows the fingers.
    pub fn pan(&mut self, dx: f32, dy: f32, h: f32) {
        self.flight = None;
        let pose = self.pose();
        let per_px = 2.0 * (self.fov_y * 0.5).tan() * self.distance / h.max(1.0);
        self.target +=
            pose.rotate(Vec3::X) * (-dx * per_px) + pose.rotate(Vec3::Y) * (-dy * per_px);
    }

    /// A released drag's velocity in pixels/second: keep spinning.
    pub fn flick(&mut self, vx: f32, vy: f32, height: f32) {
        let k = std::f32::consts::PI / height.max(1.0);
        self.velocity = (-vx * k, vy * k);
    }

    /// Fly back to the home view over `seconds`.
    pub fn go_home(&mut self, seconds: f32) {
        self.velocity = (0.0, 0.0);
        let start = OrbitState {
            target: self.target,
            distance: self.distance,
            yaw: self.yaw,
            pitch: self.pitch,
        };
        self.flight = Some((start, 0.0, seconds.max(1e-3)));
    }

    /// Advance inertia and flights by `dt` seconds. Returns whether the
    /// view is still moving (keep redrawing).
    pub fn tick(&mut self, dt: f32) -> bool {
        if let Some((start, t, dur)) = self.flight {
            let t = (t + dt).min(dur);
            let u = t / dur;
            let e = u * u * (3.0 - 2.0 * u);
            // Yaw home the short way round.
            let tau = std::f32::consts::TAU;
            let mut dyaw = (self.home.yaw - start.yaw).rem_euclid(tau);
            if dyaw > tau / 2.0 {
                dyaw -= tau;
            }
            self.target = start.target.lerp(self.home.target, e);
            self.distance = start.distance + (self.home.distance - start.distance) * e;
            self.yaw = start.yaw + dyaw * e;
            self.pitch = start.pitch + (-self.home.pitch - start.pitch) * e;
            self.flight = if t >= dur {
                None
            } else {
                Some((start, t, dur))
            };
            return self.flight.is_some();
        }
        let (vy, vp) = self.velocity;
        if vy.abs() < 0.02 && vp.abs() < 0.02 {
            self.velocity = (0.0, 0.0);
            return false;
        }
        self.yaw += vy * dt;
        self.pitch = (self.pitch + vp * dt).clamp(-MAX_PITCH, MAX_PITCH);
        let decay = (-3.0 * dt).exp();
        self.velocity = (vy * decay, vp * decay);
        true
    }

    /// The normalised camera-plane offset of a screen point (x right, y
    /// down), in units of distance.
    fn screen_ray(&self, p: (f32, f32), w: f32, h: f32) -> (f32, f32) {
        let t = (self.fov_y * 0.5).tan();
        let nx = (p.0 / w.max(1.0) - 0.5) * 2.0 * t * (w / h.max(1.0));
        let ny = (p.1 / h.max(1.0) - 0.5) * 2.0 * t;
        (nx, ny)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> HomeView {
        HomeView {
            target: Vec3::new(0.0, 0.5, 0.0),
            distance: 2.0,
            yaw: 0.0,
            pitch: -0.1,
        }
    }

    #[test]
    fn the_home_view_looks_at_the_front_slightly_from_above() {
        let o = Orbit::new(home(), 1.5);
        let eye = o.eye();
        assert!(eye.z > 1.9, "in front: {eye:?}");
        assert!(eye.y > 0.5, "a little above the target");
        assert!((o.pose().forward().dot((o.target - eye).normalized()) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn dragging_across_the_screen_twice_goes_all_the_way_round() {
        let mut o = Orbit::new(home(), 1.5);
        // One full screen height of drag: half a turn — now behind.
        o.orbit(800.0, 0.0, 800.0);
        assert!(o.eye().z < -1.9, "behind: {:?}", o.eye());
        o.orbit(800.0, 0.0, 800.0);
        assert!(o.eye().z > 1.9, "and back to the front");
        // A quarter: a profile.
        o.orbit(400.0, 0.0, 800.0);
        assert!(o.eye().x.abs() > 1.9, "side: {:?}", o.eye());
    }

    #[test]
    fn tilting_stops_short_of_flipping() {
        let mut o = Orbit::new(home(), 1.5);
        o.orbit(0.0, 100_000.0, 800.0);
        assert!((o.pitch - MAX_PITCH).abs() < 1e-6);
        // The camera's up stays up: world +y is "up" on screen (camera −y).
        assert!(o.pose().rotate(Vec3::new(0.0, -1.0, 0.0)).y > 0.0);
    }

    #[test]
    fn pinch_zooms_within_limits_and_keeps_the_centre_point() {
        let mut o = Orbit::new(home(), 1.5);
        let before = o.target;
        o.zoom(2.0, (400.0, 400.0), 800.0, 800.0);
        assert!((o.distance - 1.0).abs() < 1e-4);
        assert!(
            (o.target - before).length() < 1e-5,
            "zooming on the centre keeps the target"
        );
        o.zoom(1000.0, (400.0, 400.0), 800.0, 800.0);
        assert!((o.distance - o.min_distance).abs() < 1e-5, "clamped");
        o.zoom(1e-6, (400.0, 400.0), 800.0, 800.0);
        assert!((o.distance - o.max_distance).abs() < 1e-3);
    }

    #[test]
    fn zooming_on_a_point_moves_towards_it() {
        let mut o = Orbit::new(home(), 1.5);
        o.zoom(2.0, (700.0, 400.0), 800.0, 800.0);
        let right = o.pose().rotate(Vec3::X);
        assert!(
            o.target.dot(right) > 0.05,
            "the target slid towards the right-hand point"
        );
    }

    #[test]
    fn panning_moves_the_model_with_the_fingers() {
        let mut o = Orbit::new(home(), 1.5);
        let world = Vec3::new(0.0, 0.5, 0.0);
        let px = |o: &Orbit| {
            let c = o.pose().inverse().apply(world);
            let f = 400.0 / (o.fov_y * 0.5).tan();
            (f * c.x / c.z + 400.0, f * c.y / c.z + 400.0)
        };
        let (x0, y0) = px(&o);
        o.pan(50.0, -30.0, 800.0);
        let (x1, y1) = px(&o);
        assert!(
            (x1 - x0 - 50.0).abs() < 1.0 && (y1 - y0 + 30.0).abs() < 1.0,
            "{x0},{y0} → {x1},{y1}"
        );
    }

    #[test]
    fn a_flick_spins_then_settles_and_double_tap_flies_home() {
        let mut o = Orbit::new(home(), 1.5);
        o.flick(1500.0, 0.0, 800.0);
        let mut t = 0.0;
        while o.tick(1.0 / 60.0) {
            t += 1.0 / 60.0;
            assert!(t < 5.0, "settles");
        }
        assert!(o.yaw.abs() > 0.5, "it spun");
        o.go_home(0.4);
        while o.tick(1.0 / 60.0) {}
        assert!(
            (o.yaw.rem_euclid(std::f32::consts::TAU))
                .min(std::f32::consts::TAU - o.yaw.rem_euclid(std::f32::consts::TAU))
                < 1e-4
        );
        assert!((o.distance - 2.0).abs() < 1e-4);
    }
}
