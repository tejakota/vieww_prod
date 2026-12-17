//! A simulated phone filming the test subject, frame by frame, the way a
//! LiDAR iPhone running ARKit (or an ARCore phone with depth) would:
//!
//! * colour at the camera's resolution;
//! * depth at **256×192** (LiDAR's native size) with realistic noise —
//!   error growing with distance, unreliable pixels at silhouettes ("flying
//!   pixels"), dropouts on dark hair;
//! * a pose from world tracking that **drifts** slowly and jitters a little,
//!   so reconstruction has to refine it rather than trust it.
//!
//! Two scripted capture styles match the app's two modes: walking two rings
//! around a still subject, and the subject turning twice on a swivel bench
//! in front of a phone on a stand (raised for the second turn). Both open
//! with a two-second front clip in which the subject smiles and blinks.

use std::f32::consts::TAU;

use three_core::{CaptureMode, DepthSource, Intrinsics, Pose, RgbdFrame, Rng, Tracking, Vec3};

use crate::render::Scene;
use crate::subject::{Expression, Subject};

#[derive(Debug, Clone, Copy)]
pub struct SimOptions {
    pub color: (u32, u32),
    pub depth: (u32, u32),
    /// Horizontal field of view of the colour camera, radians.
    pub hfov: f32,
    pub fps: f32,
    pub seed: u64,
    /// Sensor noise and tracking drift on (off gives perfect data).
    pub noise: bool,
    /// Length of the front loop at the start, seconds.
    pub loop_seconds: f32,
    /// Seconds per ring (walk-around) or per turn (turn-in-place).
    pub ring_seconds: f32,
    /// The subject's colours.
    pub look: crate::subject::Look,
    /// A real person is never perfectly still: they sway a centimetre or so
    /// and shift a degree or two while being captured.
    pub sway: bool,
    /// The phone's auto-exposure and white balance wander as the view
    /// changes (bright sky behind, dark wall behind), so the same spot is
    /// photographed a little brighter or warmer from one side than another.
    pub auto_exposure: bool,
    /// At this time (seconds) the subject shifts in their seat — 4 cm to
    /// the side and a 5° turn — and stays there: the kind of movement
    /// tracking must notice rather than smear into the model.
    pub fidget_at: Option<f32>,
}

impl Default for SimOptions {
    fn default() -> Self {
        SimOptions {
            // Portrait, as a phone is held to film a person.
            color: (360, 480),
            depth: (192, 256),
            hfov: 0.82,
            fps: 10.0,
            seed: 3,
            noise: true,
            loop_seconds: 2.0,
            ring_seconds: 20.0,
            sway: true,
            auto_exposure: true,
            fidget_at: None,
            look: crate::subject::Look::RED_PLAID,
        }
    }
}

/// What the script says is true at a frame — for scoring reconstruction.
#[derive(Debug, Clone, Copy)]
pub struct Truth {
    /// The real camera-to-world pose (before tracking drift).
    pub camera: Pose,
    /// Subject-to-world (turns in turn-in-place mode).
    pub subject: Pose,
    pub expr: Expression,
    /// Which part of the script: 0 = front loop, 1 = first ring/turn,
    /// 2 = moving between rings, 3 = second ring/turn.
    pub phase: u8,
}

impl Truth {
    /// The camera in subject space: what a perfect reconstruction recovers.
    pub fn camera_in_subject(&self) -> Pose {
        self.subject.inverse().compose(&self.camera)
    }
}

pub struct SimPhone {
    pub mode: CaptureMode,
    pub opts: SimOptions,
    pub color_k: Intrinsics,
    pub depth_k: Intrinsics,
    n_frames: usize,
    next: usize,
    rng: Rng,
    drift_t: Vec3,
    drift_yaw: f32,
}

/// The point both rings look at: the middle of the seated person.
pub const LOOK_AT: Vec3 = Vec3::new(0.0, -0.06, 0.06);

impl SimPhone {
    pub fn new(mode: CaptureMode, opts: SimOptions) -> SimPhone {
        let color_k = Intrinsics::from_hfov(opts.color.0, opts.color.1, opts.hfov);
        let depth_k = color_k.scaled(opts.depth.0, opts.depth.1);
        let total = opts.loop_seconds + 2.0 * opts.ring_seconds + 2.0;
        SimPhone {
            mode,
            opts,
            color_k,
            depth_k,
            n_frames: (total * opts.fps).round() as usize,
            next: 0,
            rng: Rng::new(opts.seed),
            drift_t: Vec3::ZERO,
            drift_yaw: 0.0,
        }
    }

    pub fn frame_count(&self) -> usize {
        self.n_frames
    }

    /// The script: where everything truly is at time `t`.
    pub fn truth_at(&self, t: f32) -> Truth {
        let o = &self.opts;
        let l = o.loop_seconds;
        let r = o.ring_seconds;
        // Phase timing: loop | ring 1 | 2 s transition | ring 2.
        let (phase, u) = if t < l {
            (0u8, t / l)
        } else if t < l + r {
            (1, (t - l) / r)
        } else if t < l + r + 2.0 {
            (2, (t - l - r) / 2.0)
        } else {
            (3, ((t - l - r - 2.0) / r).min(1.0))
        };
        let expr = if phase == 0 {
            Expression::performance(t, l)
        } else {
            Expression::HOLD
        };
        // An uneven pace, as a person walks or turns: ±25 % speed wobble,
        // integrated so the angle still sweeps exactly one turn per ring.
        let ease = |u: f32| u + 0.04 * (u * TAU).sin();
        let mut sway = if o.sway { sway_at(t) } else { Pose::IDENTITY };
        if o.fidget_at.is_some_and(|f| t >= f) {
            let r = three_core::Mat3::rot_y(5f32.to_radians());
            let pivot = Vec3::new(0.0, -0.5, 0.08);
            sway =
                Pose::new(r, pivot - r.mul_vec(pivot) + Vec3::new(0.04, 0.0, 0.0)).compose(&sway);
        }
        let low = (0.02f32, 1.2f32); // (height, radius)
        let high = (0.6f32, 1.05f32);
        match self.mode {
            CaptureMode::WalkAround => {
                let (yaw, (hgt, rad)) = match phase {
                    0 => (0.0, low),
                    1 => (TAU * ease(u), low),
                    2 => (TAU, lerp2(low, high, smooth(u))),
                    _ => (TAU * (1.0 - ease(u)), high),
                };
                let eye = Vec3::new(rad * yaw.sin(), hgt, rad * yaw.cos());
                Truth {
                    camera: Pose::look_at(eye, LOOK_AT, Vec3::Y),
                    subject: sway,
                    expr,
                    phase,
                }
            }
            CaptureMode::TurnInPlace => {
                let (spin, (hgt, rad)) = match phase {
                    0 => (0.0, low),
                    1 => (TAU * ease(u), low),
                    2 => (TAU, lerp2(low, high, smooth(u))),
                    _ => (TAU * (1.0 + ease(u)), high),
                };
                let eye = Vec3::new(0.0, hgt, rad);
                // The person turns about the bench's vertical axis.
                let axis_x = LOOK_AT.x;
                let axis_z = LOOK_AT.z;
                let pivot = Vec3::new(axis_x, 0.0, axis_z);
                let r = three_core::Mat3::rot_y(spin);
                let subject = Pose::new(r, pivot - r.mul_vec(pivot)).compose(&sway);
                Truth {
                    camera: Pose::look_at(eye, LOOK_AT, Vec3::Y),
                    subject,
                    expr,
                    phase,
                }
            }
        }
    }

    pub fn time_of(&self, i: usize) -> f32 {
        i as f32 / self.opts.fps
    }

    /// The next frame, as the device would deliver it, plus the truth.
    pub fn next_frame(&mut self) -> Option<(RgbdFrame, Truth)> {
        if self.next >= self.n_frames {
            return None;
        }
        let i = self.next;
        self.next += 1;
        let t = self.time_of(i);
        let truth = self.truth_at(t);
        let scene = Scene {
            subject: Subject::with_look(truth.expr, self.opts.look),
            subject_pose: truth.subject,
        };
        let (mut color, _) = scene.render(&truth.camera, &self.color_k, true);
        if self.opts.auto_exposure {
            if let Some(c) = color.as_mut() {
                let g = exposure_at(t, self.opts.seed);
                for px in c.data.as_chunks_mut::<3>().0 {
                    for (v, k) in px.iter_mut().zip(g) {
                        *v = (*v as f32 * k).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
        let (_, mut depth) = scene.render(&truth.camera, &self.depth_k, false);
        let mut pose = truth.camera;
        if self.opts.noise {
            self.lidar_noise(&mut depth);
            // Slow drift (a random walk) plus a little per-frame jitter.
            let s = 1.0 / self.opts.fps.max(1.0);
            self.drift_t +=
                Vec3::new(self.rng.normal(), self.rng.normal(), self.rng.normal()) * (0.0012 * s);
            self.drift_yaw += self.rng.normal() * 0.0012 * s;
            let jitter =
                Vec3::new(self.rng.normal(), self.rng.normal(), self.rng.normal()) * 0.0007;
            let drift = Pose::new(
                three_core::Mat3::rot_y(self.drift_yaw),
                self.drift_t + jitter,
            );
            pose = drift.compose(&truth.camera);
        }
        let frame = RgbdFrame {
            t: t as f64,
            color: color.expect("colour requested"),
            color_k: self.color_k,
            depth,
            depth_k: self.depth_k,
            pose,
            tracking: Tracking::Normal,
            source: DepthSource::Synthetic,
        };
        Some((frame, truth))
    }

    /// LiDAR-like corruption of a perfect depth map.
    fn lidar_noise(&mut self, d: &mut three_core::DepthMap) {
        let w = d.width as i32;
        let h = d.height as i32;
        let clean = d.depth.clone();
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                let z = clean[i];
                if z <= 0.0 {
                    continue;
                }
                if z > 5.0 {
                    d.depth[i] = 0.0;
                    d.confidence[i] = 0;
                    continue;
                }
                // Silhouettes: neighbours far apart → low confidence, and
                // sometimes a "flying pixel" halfway between the two.
                let mut far = 0.0f32;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0 && ny >= 0 && nx < w && ny < h {
                        let nz = clean[(ny * w + nx) as usize];
                        if nz > 0.0 && (nz - z).abs() > far.abs() {
                            far = nz - z;
                        }
                    }
                }
                let sigma = 0.0025 + 0.002 * z * z;
                let mut v = z + self.rng.normal() * sigma;
                let mut conf = 2u8;
                if far.abs() > 0.05 {
                    conf = 0;
                    if self.rng.f32() < 0.35 {
                        v = z + far * self.rng.f32();
                    }
                }
                d.depth[i] = v;
                d.confidence[i] = conf;
            }
        }
    }
}

/// The subject's small involuntary motion, subject space, at time `t`:
/// about a centimetre of sway, a degree or two of turn and lean, on slow
/// incommensurate periods (breathing, shifting weight).
pub fn sway_at(t: f32) -> Pose {
    let yaw = 1.6f32.to_radians() * (t * TAU / 7.3).sin();
    let lean = 1.0f32.to_radians() * (t * TAU / 5.1 + 1.0).sin();
    let r = three_core::Mat3::rot_y(yaw).mul_mat(&three_core::Mat3::rot_x(lean));
    // About the seat, so the person sways over the bench.
    let pivot = Vec3::new(0.0, -0.5, 0.08);
    let shift = Vec3::new(
        0.012 * (t * TAU / 6.2).sin(),
        0.003 * (t * TAU / 4.0).sin(),
        0.008 * (t * TAU / 8.9 + 2.0).sin(),
    );
    Pose::new(r, pivot - r.mul_vec(pivot) + shift)
}

/// Per-channel gain the phone's auto-exposure and white balance apply at `t`.
pub fn exposure_at(t: f32, seed: u64) -> [f32; 3] {
    let ph = (seed % 97) as f32 * 0.37;
    let g = 1.0 + 0.13 * (t * TAU / 9.0 + ph).sin() + 0.04 * (t * TAU / 2.3 + ph * 2.0).sin();
    let warm = 0.035 * (t * TAU / 13.0 + ph).sin();
    [g * (1.0 + warm), g, g * (1.0 - warm)]
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn lerp2(a: (f32, f32), b: (f32, f32), t: f32) -> (f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_around_circles_the_subject_twice() {
        let p = SimPhone::new(CaptureMode::WalkAround, SimOptions::default());
        let o = p.opts;
        let start = p.truth_at(o.loop_seconds).camera.position();
        let half = p
            .truth_at(o.loop_seconds + o.ring_seconds * 0.5)
            .camera
            .position();
        assert!(
            start.z > 1.1 && half.z < -1.0,
            "half way round is behind: {half:?}"
        );
        let ring2 = p
            .truth_at(o.loop_seconds + o.ring_seconds + 2.0 + 1.0)
            .camera
            .position();
        assert!(ring2.y > 0.5, "second ring is higher");
    }

    #[test]
    fn turn_in_place_keeps_the_phone_still_and_turns_the_subject() {
        let p = SimPhone::new(CaptureMode::TurnInPlace, SimOptions::default());
        let o = p.opts;
        let a = p.truth_at(o.loop_seconds + 1.0);
        let b = p.truth_at(o.loop_seconds + o.ring_seconds * 0.5);
        assert_eq!(a.camera.position(), b.camera.position());
        // Half a turn in, the camera — in subject space — is behind the person.
        assert!(b.camera_in_subject().position().z < -0.9);
    }

    #[test]
    fn frames_carry_noisy_depth_and_drifting_poses() {
        let opts = SimOptions {
            color: (96, 72),
            depth: (64, 48),
            ring_seconds: 1.0,
            ..SimOptions::default()
        };
        let mut p = SimPhone::new(CaptureMode::WalkAround, opts);
        let mut last = None;
        while let Some((f, truth)) = p.next_frame() {
            assert_eq!(f.source, DepthSource::Synthetic);
            assert!(
                f.depth.coverage() > 0.4,
                "the subject and the room fill most of the view"
            );
            last = Some((f, truth));
        }
        let (f, truth) = last.unwrap();
        let (_, dt) = f.pose.delta(&truth.camera);
        assert!(dt > 0.0 && dt < 0.05, "small but real tracking error: {dt}");
    }
}
