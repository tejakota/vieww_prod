//! The reconstruction pipeline, streaming.
//!
//! **While capturing** (`push`, every frame): the first capture frame
//! anchors the subject and finds the floor; every frame after is tracked
//! against a coarse (1 cm) model with ICP and fused into it. The phone keeps
//! only what the finish needs: depth for the fine fusion and the sharpest
//! photo for each viewing direction.
//!
//! **When the person taps done** (`finish`): fuse again at 5 mm with the
//! refined poses, mesh it closed, clean, smooth, simplify, unwrap and paint
//! it, place the front loop, and frame a home view.
//!
//! Model space at the end: metres, +y up, the subject's vertical axis at
//! x = z = 0, the model's lowest point at y = 0, and the capture's first
//! view looking from +z — so "yaw 0" is always the front.

use std::f32::consts::{PI, TAU};

use three_core::{
    CaptureMode, DepthMap, FrontLoop, HomeView, Intrinsics, Mat3, Moment, Pose, Provenance,
    RgbImage, RgbdFrame, Vec3,
};

use crate::icp;
use crate::mesh::{decimate, largest_component, surface_nets, taubin, RawMesh};
use crate::raster;
use crate::texture::{bake, TexView, TextureOptions};
use crate::volume::Volume;

#[derive(Debug, Clone, Copy)]
pub struct ReconOptions {
    pub mode: CaptureMode,
    /// Voxel of the tracking model, metres.
    pub track_voxel: f32,
    /// Voxel of the final model, metres.
    pub fuse_voxel: f32,
    /// Radius of the vertical cylinder around the subject that is modelled.
    pub radius: f32,
    /// How far above the first view's aim point the model may reach.
    pub above: f32,
    /// Keep every n-th tracked frame's depth for the final fusion.
    pub fuse_every: usize,
    /// Triangle budget of the final mesh.
    pub triangles: usize,
    pub atlas_size: u32,
    /// Azimuth bins (around the subject) for keeping texture photos; two
    /// elevation bands are kept per bin.
    pub view_bins: usize,
    /// Also model the real surroundings — the floor, walls, plants and
    /// furniture around the subject — as far as the camera saw them.
    pub surroundings: bool,
    /// Voxel of the surroundings, metres (they are seen from further away).
    pub env_voxel: f32,
    /// How far from the subject, horizontally, the surroundings reach.
    pub env_reach: f32,
    /// How high above the floor the surroundings reach.
    pub env_height: f32,
    pub env_triangles: usize,
    pub env_atlas: u32,
}

impl ReconOptions {
    pub fn new(mode: CaptureMode) -> ReconOptions {
        ReconOptions {
            mode,
            track_voxel: 0.01,
            fuse_voxel: 0.005,
            radius: 0.62,
            above: 0.85,
            fuse_every: 2,
            triangles: 60_000,
            atlas_size: 4096,
            view_bins: 36,
            surroundings: true,
            env_voxel: 0.03,
            env_reach: 2.9,
            env_height: 2.6,
            env_triangles: 40_000,
            env_atlas: 2048,
        }
    }
}

/// What the capture engine tells reconstruction about a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Part of the front motion clip (the subject may be moving).
    Loop,
    /// Part of the 3D capture (the subject holds still).
    Capture,
}

/// Per-frame result, for live guidance ("slow down", "lost you").
#[derive(Debug, Clone, Copy)]
pub struct FrameReport {
    pub tracked: bool,
    pub rmse: f32,
    pub inliers: usize,
    /// Camera-to-model after tracking.
    pub pose: Pose,
    /// Where the camera is around the subject: azimuth (0 = the front,
    /// increasing counter-clockwise seen from above) and elevation, radians.
    pub azimuth: f32,
    pub elevation: f32,
    /// Horizontal distance from the subject's axis, metres.
    pub distance: f32,
    /// The subject moved in a way tracking cannot absorb — a jump, or a
    /// change of shape (a head turned, an arm lifted). The frame is not
    /// used for the model; small sway and breathing are not this.
    pub subject_moved: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReconError {
    /// The first capture frame did not show a subject in the middle.
    NoSubject,
    NotEnoughFrames(usize),
    /// Too many frames could not be tracked.
    TrackingLost {
        tracked: usize,
        total: usize,
    },
    /// The model came out empty.
    EmptyModel,
}

impl std::fmt::Display for ReconError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReconError::NoSubject => write!(f, "no subject in the middle of the first frame"),
            ReconError::NotEnoughFrames(n) => write!(f, "only {n} frames were captured"),
            ReconError::TrackingLost { tracked, total } => {
                write!(
                    f,
                    "tracking was lost: only {tracked} of {total} frames could be placed"
                )
            }
            ReconError::EmptyModel => write!(f, "nothing was reconstructed"),
        }
    }
}

impl std::error::Error for ReconError {}

/// Stages `finish` reports progress for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Fusing,
    Meshing,
    Texturing,
    Surroundings,
    Finishing,
}

#[derive(Debug, Clone, Copy)]
struct Setup {
    anchor: Vec3,
    floor_y: f32,
    top_y: f32,
}

impl Setup {
    fn keep(&self, radius: f32) -> impl Fn(Vec3) -> bool + Sync + Copy {
        let (a, f, t) = (self.anchor, self.floor_y, self.top_y);
        move |p: Vec3| {
            let dx = p.x - a.x;
            let dz = p.z - a.z;
            dx * dx + dz * dz < radius * radius && p.y > f && p.y < t
        }
    }

    /// The surroundings: everything the subject's volume does not model —
    /// outside its cylinder, or the floor under it.
    fn keep_env(&self, radius: f32) -> impl Fn(Vec3) -> bool + Sync + Copy {
        let subject = self.keep(radius);
        let f = self.floor_y;
        move |p: Vec3| !subject(p) || p.y < f + 0.06
    }
}

struct Keep {
    depth: DepthMap,
    k: Intrinsics,
    /// Camera-to-model (the subject's frame).
    pose: Pose,
    /// Camera-to-world, as the device's tracking reported it.
    world: Pose,
}

pub struct Reconstructor {
    pub opts: ReconOptions,
    setup: Option<Setup>,
    track: Option<Volume>,
    /// Subject-to-world for the last two tracked frames (turn-in-place
    /// predicts the next by constant angular velocity).
    s_prev: Pose,
    s_prev2: Pose,
    first_world: Option<Pose>,
    fuse: Vec<Keep>,
    views: Vec<Option<TexView>>,
    /// For each kept photo: the device's camera-to-world (to paint the
    /// surroundings, which do not turn with the subject).
    view_world: Vec<Option<Pose>>,
    /// Recent ICP residuals, for spotting a change of shape.
    rmse_recent: Vec<f32>,
    loop_frames: Vec<RgbdFrame>,
    tracked: usize,
    total: usize,
    source: Option<three_core::DepthSource>,
    /// Azimuth of the first capture frame (so it reads 0).
    az0: f32,
}

impl Reconstructor {
    pub fn new(opts: ReconOptions) -> Reconstructor {
        Reconstructor {
            opts,
            setup: None,
            track: None,
            s_prev: Pose::IDENTITY,
            s_prev2: Pose::IDENTITY,
            first_world: None,
            fuse: Vec::new(),
            views: vec![None; opts.view_bins * 2],
            view_world: vec![None; opts.view_bins * 2],
            rmse_recent: Vec::new(),
            loop_frames: Vec::new(),
            tracked: 0,
            total: 0,
            source: None,
            az0: 0.0,
        }
    }

    pub fn tracked_frames(&self) -> usize {
        self.tracked
    }

    /// Fraction of azimuth bins with at least one kept photo.
    pub fn coverage(&self) -> f32 {
        let b = self.opts.view_bins;
        let covered = (0..b)
            .filter(|i| self.views[*i].is_some() || self.views[b + *i].is_some())
            .count();
        covered as f32 / b as f32
    }

    /// Where a camera (camera-to-model) sits around the subject: azimuth,
    /// elevation and horizontal distance. Azimuth 0 is the first capture
    /// frame's direction.
    fn az_el(&self, pose: &Pose) -> (f32, f32, f32) {
        let Some(s) = self.setup else {
            return (0.0, 0.0, 0.0);
        };
        let d = pose.position() - s.anchor;
        let az = d.x.atan2(d.z) - self.az0;
        let h = (d.x * d.x + d.z * d.z).sqrt();
        (az.rem_euclid(TAU), d.y.atan2(h), h)
    }

    /// The subject's anchor (a point on its vertical axis), once found.
    pub fn anchor(&self) -> Option<Vec3> {
        self.setup.map(|s| s.anchor)
    }

    pub fn push(&mut self, frame: RgbdFrame, role: Role) -> Option<FrameReport> {
        self.source.get_or_insert(frame.source);
        if role == Role::Loop {
            self.loop_frames.push(frame);
            return None;
        }
        self.total += 1;
        if self.setup.is_none() {
            let setup = find_setup(&frame, &self.opts)?;
            self.setup = Some(setup);
            let r = self.opts.radius;
            let lo = Vec3::new(setup.anchor.x - r, setup.floor_y, setup.anchor.z - r);
            let hi = Vec3::new(setup.anchor.x + r, setup.top_y, setup.anchor.z + r);
            let mut vol = Volume::new(lo, hi, self.opts.track_voxel, self.opts.track_voxel * 3.0);
            vol.mark_outside(&setup.keep(self.opts.radius));
            self.track = Some(vol);
            self.first_world = Some(frame.pose);
        }
        let setup = self.setup.expect("set above");
        let keep = setup.keep(self.opts.radius);
        // Predict the subject's pose (model-to-world), then the camera
        // relative to the subject.
        let s_pred = match self.opts.mode {
            CaptureMode::WalkAround => self.s_prev,
            CaptureMode::TurnInPlace => self
                .s_prev
                .compose(&self.s_prev2.inverse().compose(&self.s_prev)),
        };
        let t_pred = s_pred.inverse().compose(&frame.pose);
        let (pose, ok, rmse, inliers) = if self.tracked == 0 {
            (t_pred, true, 0.0, 0)
        } else {
            let vol = self.track.as_ref().expect("made with setup");
            let map = vol.raycast(&t_pred, &frame.depth_k, 1);
            let r = icp::align(&frame.depth, &frame.depth_k, &map, &t_pred, &t_pred, &keep);
            (r.pose, r.ok, r.rmse, r.inliers)
        };
        if self.tracked == 0 {
            if let Some(s) = self.setup {
                let d = pose.position() - s.anchor;
                self.az0 = d.x.atan2(d.z);
            }
        }
        let (azimuth, elevation, distance) = self.az_el(&pose);
        // Small sway is absorbed: tracking follows the subject as a rigid
        // body. What it cannot absorb is a jump, or a change of shape, which
        // shows as residuals well above what this capture usually gets.
        let mut subject_moved = false;
        if ok && self.tracked > 0 {
            let s_new = frame.pose.compose(&pose.inverse());
            let (rot, tr) = s_pred.delta(&s_new);
            let typical = if self.rmse_recent.len() >= 8 {
                let mut r = self.rmse_recent.clone();
                r.sort_by(f32::total_cmp);
                r[r.len() / 2]
            } else {
                f32::INFINITY
            };
            subject_moved =
                rot > 5f32.to_radians() || tr > 0.03 || rmse > (typical * 2.2).max(0.0065);
            self.rmse_recent.push(rmse);
            if self.rmse_recent.len() > 40 {
                self.rmse_recent.remove(0);
            }
        }
        if ok && subject_moved {
            // Follow them, but keep nothing from this frame.
            self.s_prev2 = self.s_prev;
            self.s_prev = frame.pose.compose(&pose.inverse());
        } else if ok {
            let vol = self.track.as_mut().expect("made with setup");
            vol.integrate(&frame.depth, &frame.depth_k, &pose, &keep);
            let s_new = frame.pose.compose(&pose.inverse());
            self.s_prev2 = self.s_prev;
            self.s_prev = s_new;
            if self.tracked.is_multiple_of(self.opts.fuse_every) {
                self.fuse.push(Keep {
                    depth: frame.depth.clone(),
                    k: frame.depth_k,
                    pose,
                    world: frame.pose,
                });
            }
            self.tracked += 1;
            // Keep the sharpest photo per viewing direction.
            let b = self.opts.view_bins;
            let bin = ((azimuth / TAU * b as f32) as usize).min(b - 1)
                + if elevation > 0.3 { b } else { 0 };
            let sharp = frame.color.sharpness();
            let better = self.views[bin].as_ref().is_none_or(|v| sharp > v.sharpness);
            if better {
                self.view_world[bin] = Some(frame.pose);
                self.views[bin] = Some(TexView {
                    color: frame.color,
                    k: frame.color_k,
                    pose,
                    sharpness: sharp,
                });
            }
        } else {
            // Not tracked: hold the prediction so the next frame starts
            // from a sensible place.
            self.s_prev2 = self.s_prev;
            self.s_prev = s_pred;
        }
        Some(FrameReport {
            tracked: ok,
            rmse,
            inliers,
            pose,
            azimuth,
            elevation,
            distance,
            subject_moved,
        })
    }

    /// Build the model. `progress(stage, 0..1)` is called along the way.
    pub fn finish(
        self,
        progress: &mut dyn FnMut(Stage, f32),
    ) -> Result<Reconstruction, ReconError> {
        let setup = self.setup.ok_or(ReconError::NoSubject)?;
        if self.tracked < 8 {
            return Err(ReconError::NotEnoughFrames(self.tracked));
        }
        if (self.tracked as f32) < 0.6 * self.total as f32 {
            return Err(ReconError::TrackingLost {
                tracked: self.tracked,
                total: self.total,
            });
        }
        let opts = self.opts;
        let keep = setup.keep(opts.radius);
        progress(Stage::Fusing, 0.0);

        // Tight box: where the coarse model actually is, plus a margin.
        // Unknown space (behind the sky, where no ray came back) must not
        // count as solid here either, or it swells the box.
        let mut track = self.track.clone().expect("tracked ⇒ volume");
        track.resolve_unknown();
        let coarse = largest_component(&surface_nets(&track));
        if coarse.positions.is_empty() {
            return Err(ReconError::EmptyModel);
        }
        let (clo, chi) = coarse.bounds();
        let m = Vec3::splat(0.03);
        let lo = (clo - m).max(Vec3::new(
            setup.anchor.x - opts.radius,
            setup.floor_y,
            setup.anchor.z - opts.radius,
        ));
        let hi = (chi + m).min(Vec3::new(
            setup.anchor.x + opts.radius,
            setup.top_y,
            setup.anchor.z + opts.radius,
        ));
        let mut fine = Volume::new(lo, hi, opts.fuse_voxel, opts.fuse_voxel * 3.5);
        fine.mark_outside(&keep);
        let n = self.fuse.len();
        for (i, kf) in self.fuse.iter().enumerate() {
            fine.integrate(&kf.depth, &kf.k, &kf.pose, &keep);
            progress(Stage::Fusing, (i + 1) as f32 / n as f32);
        }

        progress(Stage::Meshing, 0.0);
        fine.resolve_unknown();
        let mut mesh = largest_component(&surface_nets(&fine));
        if mesh.triangle_count() < 100 {
            return Err(ReconError::EmptyModel);
        }
        progress(Stage::Meshing, 0.4);
        taubin(&mut mesh, 2);
        // No more triangles than the atlas can paint at ~10 texels a cell.
        let budget = opts
            .triangles
            .min(crate::texture::max_triangles(opts.atlas_size));
        let mut mesh = decimate(&mesh, budget);
        progress(Stage::Meshing, 1.0);

        // Normalise: axis to x = z = 0, floor of the model to y = 0, and the
        // first capture view at +z.
        let first = self.fuse.first().map(|k| k.pose).unwrap_or(Pose::IDENTITY);
        let fp = first.position() - setup.anchor;
        let yaw = fp.x.atan2(fp.z);
        let (mlo, _) = mesh.bounds();
        let rot = Mat3::rot_y(-yaw);
        let norm = Pose::new(rot, Vec3::ZERO).compose(&Pose::new(
            Mat3::IDENTITY,
            -Vec3::new(setup.anchor.x, mlo.y, setup.anchor.z),
        ));
        for p in &mut mesh.positions {
            *p = norm.apply(*p);
        }
        mesh.compute_normals();

        // The surroundings, fused in the world (they do not turn with the
        // subject), with the device's poses refined against them.
        let env = if opts.surroundings {
            surroundings(&self.fuse, &setup, &opts, progress)
        } else {
            None
        };

        progress(Stage::Texturing, 0.0);
        let (views, view_world): (Vec<TexView>, Vec<Pose>) = self
            .views
            .into_iter()
            .zip(self.view_world)
            .filter_map(|(v, w)| Some((v?, w?)))
            .map(|(mut v, w)| {
                v.pose = norm.compose(&v.pose);
                (v, w)
            })
            .unzip();
        let mut views = views;
        let gains = crate::texture::match_exposure(&mesh, &mut views);
        let _ = gains;
        let coverage = {
            let b = opts.view_bins;
            let mut seen = vec![false; b];
            for v in &views {
                let p = v.pose.position();
                let az = p.x.atan2(p.z).rem_euclid(TAU);
                seen[((az / TAU * b as f32) as usize).min(b - 1)] = true;
            }
            seen.iter().filter(|s| **s).count() as f32 / b as f32
        };
        let textured = bake(
            &mesh,
            &views,
            &TextureOptions {
                atlas_size: opts.atlas_size,
                ..Default::default()
            },
        );
        progress(Stage::Texturing, if env.is_some() { 0.6 } else { 1.0 });

        let surroundings = env.map(|raw| {
            // Each photo's camera in the world, and where the subject stood
            // in it then: world-camera ∘ (camera-in-subject)⁻¹.
            let mut env_views = Vec::with_capacity(views.len());
            let mut place = Vec::with_capacity(views.len());
            for (v, raw_world) in views.iter().zip(&view_world) {
                let world = norm.compose(raw_world);
                place.push(world.compose(&v.pose.inverse()));
                let mut ev = v.clone();
                ev.pose = world;
                env_views.push(ev);
            }
            let mut raw = raw;
            for p in &mut raw.positions {
                *p = norm.apply(*p);
            }
            raw.compute_normals();
            let subject_pos: Vec<Vec3> = mesh.positions.clone();
            let occ = crate::texture::Occluder {
                positions: &subject_pos,
                indices: &mesh.indices,
                per_view: &place,
            };
            let t = crate::texture::bake_surroundings(
                &raw,
                &env_views,
                &TextureOptions {
                    atlas_size: opts.env_atlas,
                    ..Default::default()
                },
                &occ,
            );
            progress(Stage::Texturing, 1.0);
            t
        });

        progress(Stage::Finishing, 0.0);
        let positions: Vec<Vec3> = textured
            .positions
            .iter()
            .map(|p| Vec3::from_array(*p))
            .collect();
        let front_loop = place_loop(
            &self.loop_frames,
            &fine,
            &keep,
            norm,
            self.first_world,
            &positions,
            &textured.indices,
        );
        let (blo, bhi) = textured.bounds();
        let center = (blo + bhi) * 0.5;
        let size = (bhi - blo).length();
        let home = HomeView {
            target: center,
            distance: size * 1.15,
            yaw: 0.0,
            pitch: -0.12,
        };
        let poster_k = Intrinsics::from_hfov(360, 480, 0.82);
        let poster = raster::render_layers(
            &[Some(&textured), surroundings.as_ref()],
            &home_pose(&home),
            &poster_k,
            [18, 18, 22],
        );
        progress(Stage::Finishing, 1.0);
        let moment = Moment {
            mesh: textured,
            front_loop,
            provenance: Provenance {
                mode: opts.mode,
                depth_source: self.source.unwrap_or(three_core::DepthSource::Synthetic),
                frames_fused: n as u32,
                coverage,
                voxel_size: opts.fuse_voxel,
            },
            home,
            poster,
            surroundings,
        };
        Ok(Reconstruction {
            moment,
            model_from_capture: norm,
        })
    }
}

/// What [`Reconstructor::finish`] returns.
#[derive(Debug, Clone)]
pub struct Reconstruction {
    pub moment: Moment,
    /// Maps the capture's model frame (the device world at the first
    /// capture frame, with the subject held still) to the published model
    /// space. Tools use it to compare against ground truth.
    pub model_from_capture: Pose,
}

/// The camera (camera-to-model) a [`HomeView`] describes.
pub fn home_pose(h: &HomeView) -> Pose {
    orbit_pose(h.target, h.distance, h.yaw, h.pitch)
}

/// A camera orbiting `target`: yaw 0 looks from +z, positive pitch looks
/// down from above.
pub fn orbit_pose(target: Vec3, distance: f32, yaw: f32, pitch: f32) -> Pose {
    let p = pitch.clamp(-PI * 0.49, PI * 0.49);
    let eye = target + Vec3::new(yaw.sin() * p.cos(), -p.sin(), yaw.cos() * p.cos()) * distance;
    Pose::look_at(eye, target, Vec3::Y)
}

/// Find the subject and the floor in the first capture frame.
fn find_setup(frame: &RgbdFrame, opts: &ReconOptions) -> Option<Setup> {
    let d = &frame.depth;
    let k = &frame.depth_k;
    // The aim point: median depth of the central fifth of the picture.
    let mut centre = Vec::new();
    let (w, h) = (d.width, d.height);
    for y in h * 2 / 5..h * 3 / 5 {
        for x in w * 2 / 5..w * 3 / 5 {
            let z = d.at(x, y);
            if z > 0.15 && z < 3.5 && d.conf(x, y) == 2 {
                centre.push(z);
            }
        }
    }
    if centre.len() < 20 {
        return None;
    }
    centre.sort_by(f32::total_cmp);
    let z = centre[centre.len() / 2];
    let aim = frame
        .pose
        .apply(k.unproject(w as f32 * 0.5, h as f32 * 0.5, z));
    // The subject's vertical axis sits a little behind the visible front.
    let back = frame.pose.forward();
    let back = Vec3::new(back.x, 0.0, back.z).normalized() * 0.08;
    let anchor = aim + back;
    // Floor: the most common height of upward-facing points well below the
    // aim point, from a histogram at 1 cm.
    let mut hist = std::collections::HashMap::<i32, usize>::new();
    for y in (1..h - 1).step_by(2) {
        for x in (1..w - 1).step_by(2) {
            let (z0, zx, zy) = (d.at(x, y), d.at(x + 1, y), d.at(x, y + 1));
            if z0 <= 0.0 || zx <= 0.0 || zy <= 0.0 {
                continue;
            }
            let p = frame
                .pose
                .apply(k.unproject(x as f32 + 0.5, y as f32 + 0.5, z0));
            let px = frame
                .pose
                .apply(k.unproject(x as f32 + 1.5, y as f32 + 0.5, zx));
            let py = frame
                .pose
                .apply(k.unproject(x as f32 + 0.5, y as f32 + 1.5, zy));
            let n = (px - p).cross(py - p).normalized();
            if n.y.abs() > 0.92 && p.y < anchor.y - 0.3 {
                *hist.entry((p.y * 100.0).round() as i32).or_default() += 1;
            }
        }
    }
    let floor_y = match hist.iter().max_by_key(|(_, c)| **c) {
        Some((&bin, &count)) if count >= 60 => bin as f32 / 100.0 + 0.025,
        _ => anchor.y - 1.3,
    };
    Some(Setup {
        anchor,
        floor_y,
        top_y: anchor.y + opts.above,
    })
}

/// Place the front loop: find where its camera was relative to the model
/// (ICP against the fine model, from the device's pose), keep its frames,
/// and record the model's depth from there for the viewer's visibility test.
fn place_loop(
    frames: &[RgbdFrame],
    fine: &Volume,
    keep: &(dyn Fn(Vec3) -> bool + Sync),
    norm: Pose,
    first_world: Option<Pose>,
    positions: &[Vec3],
    indices: &[u32],
) -> Option<FrontLoop> {
    if frames.len() < 4 {
        return None;
    }
    let _ = first_world;
    // The model frame is the world frame of the first capture frame
    // (subject pose = identity then), so the device pose is the guess.
    let mid = &frames[frames.len() / 2];
    let guess = mid.pose;
    let map = fine.raycast(&guess, &mid.depth_k, 1);
    let r = icp::align(&mid.depth, &mid.depth_k, &map, &guess, &guess, keep);
    let pose = norm.compose(if r.ok { &r.pose } else { &guess });
    let k = mid.color_k;
    let dw = mid.depth_k.width;
    let dh = mid.depth_k.height;
    let zb = raster::depth_buffer(positions, indices, &pose, &k.scaled(dw, dh), dw, dh);
    let mut depth = DepthMap::new(dw, dh);
    for y in 0..dh {
        for x in 0..dw {
            let z = zb.at(x, y);
            if z.is_finite() {
                depth.set(x, y, z, 2);
            }
        }
    }
    let dur = (frames.last().map(|f| f.t).unwrap_or(0.0) - frames[0].t) as f32;
    let fps = if dur > 0.0 {
        (frames.len() - 1) as f32 / dur
    } else {
        15.0
    };
    Some(FrontLoop {
        pose,
        // The intrinsics of the stored frames (2× the depth map's size).
        k: k.scaled(dw * 2, dh * 2),
        fps,
        frames: frames.iter().map(|f| fit_to(&f.color, dw, dh)).collect(),
        depth,
    })
}

/// The loop is stored at the depth map's aspect; colour frames are scaled to
/// twice its size (enough for a face, small enough to post).
fn fit_to(img: &RgbImage, dw: u32, dh: u32) -> RgbImage {
    let (w, h) = (dw * 2, dh * 2);
    if img.width == w && img.height == h {
        return img.clone();
    }
    let mut out = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let c = img.sample(
                (x as f32 + 0.5) * img.width as f32 / w as f32,
                (y as f32 + 0.5) * img.height as f32 / h as f32,
            );
            let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            out.set(x, y, [f(c.x), f(c.y), f(c.z)]);
        }
    }
    out
}

/// Fuse and mesh the surroundings from the kept depth frames.
///
/// Fused in the device's world frame — the model frame of the subject is
/// that same frame at the first capture frame, so subject and surroundings
/// line up — at a coarser voxel, everything outside the subject's cylinder
/// (plus the floor under it), with the device's own world-tracking poses.
///
/// Not the subject-relative poses: those are exact for the person but move
/// with them — a 1.5° sway of the person would swing a wall 3 m away by
/// 8 cm. And not ICP against the surroundings either: tried, it drifts into
/// wrong basins on sparse, distant geometry, while the device's visual-
/// inertial tracking is good to millimetres over a minute (in the simulated
/// capture: median error of the fused surroundings 1.5 mm, against 61 mm
/// with ICP chained frame to frame).
///
/// The mesh is **open**: only surfaces the camera saw from the front are
/// kept, so an alley the phone never looked down stays empty rather than
/// invented.
fn surroundings(
    fuse: &[Keep],
    setup: &Setup,
    opts: &ReconOptions,
    progress: &mut dyn FnMut(Stage, f32),
) -> Option<RawMesh> {
    if fuse.is_empty() {
        return None;
    }
    let r = opts.env_reach;
    let a = setup.anchor;
    let lo = Vec3::new(a.x - r, setup.floor_y - 0.25, a.z - r);
    let hi = Vec3::new(a.x + r, setup.floor_y + opts.env_height, a.z + r);
    let mut vol = Volume::new(lo, hi, opts.env_voxel, opts.env_voxel * 3.0);
    let keep = setup.keep_env(opts.radius);
    let n = fuse.len();
    for (i, kf) in fuse.iter().enumerate() {
        vol.integrate(&kf.depth, &kf.k, &kf.world, &keep);
        progress(Stage::Surroundings, (i + 1) as f32 / n as f32);
    }
    // The floor's surface: the floor cut sits 2.5 cm above it.
    vol.fill_floor(setup.floor_y - 0.025);
    let mesh = crate::mesh::surface_nets_open(&vol);
    let mut mesh = crate::mesh::drop_small_components(&mesh, 250);
    if mesh.triangle_count() < 200 {
        return None;
    }
    taubin(&mut mesh, 1);
    let budget = opts
        .env_triangles
        .min(crate::texture::max_triangles(opts.env_atlas));
    Some(decimate(&mesh, budget))
}

/// Raw mesh helper for tests and tools: the fused, cleaned shape without
/// texture.
pub fn shape_only(vol: &Volume) -> RawMesh {
    largest_component(&surface_nets(vol))
}
