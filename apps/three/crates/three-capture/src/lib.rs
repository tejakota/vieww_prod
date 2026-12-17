//! `three-capture` — the guided capture: what the person holding the phone
//! is asked to do, frame by frame, so the reconstruction gets what it needs.
//!
//! A post in `3` can only be made with this capture — that is what lets it
//! promise a real 3D model. The session walks through:
//!
//! 1. **Aim** — get the subject in the middle of the frame, 0.5–2.5 m away.
//! 2. **Moment** — hold still while a short front clip is recorded (the
//!    loop that brings the face to life in the viewer). Moving restarts it.
//! 3. **Ring 1** — around the subject at chest height: 24 target angles, one
//!    every 15°. A frame fills its angle only when it is tracked, at the
//!    ring's height and a good distance, not moving too fast to be sharp,
//!    and actually sharp.
//! 4. **Raise** — lift the phone above head height, angled down.
//! 5. **Ring 2** — round again from above (tops of heads and shoulders).
//! 6. **Done** — enough angles on both rings (or the person finishes early
//!    once the first ring is nearly complete).
//!
//! In **walk-around** mode the person filming circles the subject; in
//! **turn-in-place** mode the phone stays on a stand and the subject turns —
//! the engine is the same (angles are measured relative to the subject),
//! only the wording differs.
//!
//! The engine is device-agnostic: platform adapters (ARKit, ARCore) feed it
//! [`RgbdFrame`]s; the app shows its [`Guidance`].

use std::f32::consts::TAU;

use three_core::{CaptureMode, Pose, RgbdFrame, Tracking};
use three_recon::{
    FrameReport, ReconError, ReconOptions, Reconstruction, Reconstructor, Role, Stage,
};

/// One ring of target angles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    /// Accepted elevation range (radians) of the camera seen from the
    /// subject's axis: below 0 the phone is lower than the subject's middle.
    pub min_elevation: f32,
    pub max_elevation: f32,
    /// Number of target angles round the ring.
    pub bins: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CapturePlan {
    pub mode: CaptureMode,
    pub rings: Vec<Ring>,
    /// Length of the front loop, seconds.
    pub loop_seconds: f32,
    /// A ring counts as complete at this fraction of its angles.
    pub ring_complete: f32,
    /// Fastest the camera may sweep round the subject and still fill an
    /// angle (radians per second) — faster blurs.
    pub max_sweep: f32,
    /// Distance range (metres) from the subject's axis.
    pub min_distance: f32,
    pub max_distance: f32,
}

impl CapturePlan {
    /// The standard plan for a person: chest-height ring, then a ring from
    /// above.
    pub fn person(mode: CaptureMode) -> CapturePlan {
        CapturePlan {
            mode,
            rings: vec![
                Ring {
                    min_elevation: (-20.0f32).to_radians(),
                    max_elevation: 15.0f32.to_radians(),
                    bins: 24,
                },
                Ring {
                    min_elevation: 18.0f32.to_radians(),
                    max_elevation: 55.0f32.to_radians(),
                    bins: 24,
                },
            ],
            loop_seconds: 2.0,
            ring_complete: 0.9,
            max_sweep: 40.0f32.to_radians(),
            min_distance: 0.5,
            max_distance: 2.2,
        }
    }
}

/// Where the session is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Aim,
    /// Recording the front loop: seconds recorded so far.
    Moment(f32),
    /// Going round ring `i`.
    Ring(usize),
    /// Between rings: move the phone to ring `i`'s height.
    Raise(usize),
    Done,
}

/// What the person is asked to do right now. Each has its words in
/// [`Prompt::text`]; the app may style them, never reword their meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    PointAtSubject,
    TooClose,
    TooFar,
    HoldStill,
    MomentRestarted,
    WalkAround,
    TurnSlowly,
    SlowDown,
    RaiseThePhone,
    LowerThePhone,
    RaiseForRingTwo,
    LostTracking,
    /// The subject moved more than tracking can absorb (turned their head,
    /// lifted an arm). Sway and breathing never trigger this.
    SubjectMoved,
    TooDark,
    Done,
}

impl Prompt {
    pub fn text(self, mode: CaptureMode) -> &'static str {
        let walk = mode == CaptureMode::WalkAround;
        match self {
            Prompt::PointAtSubject => "Point at your subject — keep them in the middle",
            Prompt::TooClose => "A little further away",
            Prompt::TooFar => "A little closer",
            Prompt::HoldStill => "Hold still — this is the moment (smile!)",
            Prompt::MomentRestarted => "You moved — hold still, starting the moment again",
            Prompt::WalkAround => "Walk slowly around them — fill the ring",
            Prompt::TurnSlowly => "Ask them to turn slowly on the spot",
            Prompt::SlowDown => {
                if walk {
                    "Slow down — the photos are blurring"
                } else {
                    "Ask them to turn more slowly"
                }
            }
            Prompt::RaiseThePhone => "Raise the phone a little",
            Prompt::LowerThePhone => "Lower the phone a little",
            Prompt::RaiseForRingTwo => {
                if walk {
                    "Now hold the phone above their head, angled down, and go round again"
                } else {
                    "Now raise the phone above their head, angled down — they turn once more"
                }
            }
            Prompt::LostTracking => "Lost them — go back to the last green angle",
            Prompt::SubjectMoved => "They moved — ask them to hold still for a moment",
            Prompt::TooDark => "Too dark — find more light",
            Prompt::Done => "Got it — every side",
        }
    }
}

/// Everything the capture screen draws, per frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Guidance {
    pub phase: Phase,
    pub prompt: Prompt,
    /// Per ring, which target angles are filled (index 0 = the front,
    /// counter-clockwise seen from above).
    pub filled: Vec<Vec<bool>>,
    /// Where the camera is now around the subject (radians), once tracked.
    pub azimuth: Option<f32>,
    /// Whether this frame filled a new angle.
    pub filled_now: bool,
    /// The person may finish now (first ring complete; second optional).
    pub can_finish: bool,
}

impl Guidance {
    pub fn ring_progress(&self, ring: usize) -> f32 {
        let r = &self.filled[ring];
        r.iter().filter(|b| **b).count() as f32 / r.len().max(1) as f32
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum CaptureError {
    NotReady(&'static str),
    Recon(ReconError),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::NotReady(why) => write!(f, "the capture is not finished: {why}"),
            CaptureError::Recon(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CaptureError {}

pub struct CaptureSession {
    pub plan: CapturePlan,
    phase: Phase,
    recon: Reconstructor,
    filled: Vec<Vec<bool>>,
    /// Loop: the frame it started at, and the pose it must hold.
    moment_start: Option<(f64, Pose)>,
    /// The previous tracked frame: time, azimuth, elevation.
    last: Option<(f64, f32, f32)>,
    sharp_median: f32,
    sharp_seen: usize,
}

impl CaptureSession {
    pub fn new(plan: CapturePlan, recon: ReconOptions) -> CaptureSession {
        let filled = plan.rings.iter().map(|r| vec![false; r.bins]).collect();
        CaptureSession {
            plan,
            phase: Phase::Aim,
            recon: Reconstructor::new(recon),
            filled,
            moment_start: None,
            last: None,
            sharp_median: 0.0,
            sharp_seen: 0,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    fn guidance(&self, prompt: Prompt, azimuth: Option<f32>, filled_now: bool) -> Guidance {
        Guidance {
            phase: self.phase,
            prompt,
            filled: self.filled.clone(),
            azimuth,
            filled_now,
            can_finish: self.can_finish(),
        }
    }

    fn ring_fraction(&self, i: usize) -> f32 {
        let r = &self.filled[i];
        r.iter().filter(|b| **b).count() as f32 / r.len().max(1) as f32
    }

    pub fn can_finish(&self) -> bool {
        self.ring_fraction(0) >= self.plan.ring_complete * 0.85
    }

    /// Feed one device frame; get what to show.
    pub fn push(&mut self, frame: RgbdFrame) -> Guidance {
        if frame.tracking == Tracking::NotAvailable {
            return self.guidance(Prompt::LostTracking, None, false);
        }
        let mean_luma = {
            let d = &frame.color.data;
            d.iter().step_by(97).map(|v| *v as u32).sum::<u32>() as f32
                / (d.len() / 97).max(1) as f32
        };
        if mean_luma < 18.0 {
            return self.guidance(Prompt::TooDark, None, false);
        }
        match self.phase {
            Phase::Aim => match centre_distance(&frame) {
                None => self.guidance(Prompt::PointAtSubject, None, false),
                Some(d) if d < self.plan.min_distance => {
                    self.guidance(Prompt::TooClose, None, false)
                }
                Some(d) if d > self.plan.max_distance => self.guidance(Prompt::TooFar, None, false),
                Some(_) => {
                    self.phase = Phase::Moment(0.0);
                    self.moment_start = Some((frame.t, frame.pose));
                    self.recon.push(frame, Role::Loop);
                    self.guidance(Prompt::HoldStill, None, false)
                }
            },
            Phase::Moment(_) => {
                let (t0, p0) = self.moment_start.expect("set entering the moment");
                let (rot, tr) = p0.delta(&frame.pose);
                if rot > 4.0f32.to_radians() || tr > 0.04 {
                    // Moved: the loop must be from one spot. Start over.
                    self.recon = Reconstructor::new(self.recon.opts);
                    self.moment_start = Some((frame.t, frame.pose));
                    self.phase = Phase::Moment(0.0);
                    self.recon.push(frame, Role::Loop);
                    return self.guidance(Prompt::MomentRestarted, None, false);
                }
                let elapsed = (frame.t - t0) as f32;
                if elapsed + 1e-3 >= self.plan.loop_seconds {
                    self.phase = Phase::Ring(0);
                    // This frame opens the 3D capture: it anchors the model.
                    return self.capture_frame(frame);
                }
                self.phase = Phase::Moment(elapsed);
                self.recon.push(frame, Role::Loop);
                self.guidance(Prompt::HoldStill, None, false)
            }
            Phase::Ring(_) | Phase::Raise(_) => self.capture_frame(frame),
            Phase::Done => {
                // Extra frames still help the model; they change nothing else.
                self.capture_frame(frame)
            }
        }
    }

    fn capture_frame(&mut self, frame: RgbdFrame) -> Guidance {
        let t = frame.t;
        let sharp = frame.color.sharpness();
        let Some(rep) = self.recon.push(frame, Role::Capture) else {
            return self.guidance(Prompt::PointAtSubject, None, false);
        };
        if !rep.tracked {
            self.last = None;
            return self.guidance(Prompt::LostTracking, None, false);
        }
        // Running median-ish of sharpness (exponential, robust enough).
        self.sharp_seen += 1;
        if self.sharp_seen == 1 {
            self.sharp_median = sharp;
        } else {
            self.sharp_median += (sharp - self.sharp_median) * 0.05;
        }
        let sweep = match self.last {
            Some((t0, a0, e0)) if t > t0 => {
                let mut da = (rep.azimuth - a0).abs();
                if da > TAU / 2.0 {
                    da = TAU - da;
                }
                let de = (rep.elevation - e0).abs();
                (da * da + de * de).sqrt() / (t - t0) as f32
            }
            _ => 0.0,
        };
        self.last = Some((t, rep.azimuth, rep.elevation));
        self.place(rep, sweep, sharp)
    }

    /// Decide whether this tracked frame fills an angle, move the phase on,
    /// and pick the prompt.
    fn place(&mut self, rep: FrameReport, sweep: f32, sharp: f32) -> Guidance {
        let az = Some(rep.azimuth);
        let ring_at = self
            .plan
            .rings
            .iter()
            .position(|r| rep.elevation >= r.min_elevation && rep.elevation <= r.max_elevation);
        let current = match self.phase {
            Phase::Ring(i) | Phase::Raise(i) => i,
            _ => self.plan.rings.len() - 1,
        };
        // Distance first: nothing counts from too near or too far.
        if rep.distance < self.plan.min_distance {
            return self.guidance(Prompt::TooClose, az, false);
        }
        if rep.distance > self.plan.max_distance {
            return self.guidance(Prompt::TooFar, az, false);
        }
        if sweep > self.plan.max_sweep {
            return self.guidance(Prompt::SlowDown, az, false);
        }
        if rep.subject_moved {
            return self.guidance(Prompt::SubjectMoved, az, false);
        }
        let mut filled_now = false;
        if let Some(ri) = ring_at {
            let sharp_enough = sharp >= 0.5 * self.sharp_median;
            let bins = self.plan.rings[ri].bins;
            let b = ((rep.azimuth / TAU * bins as f32) as usize).min(bins - 1);
            if sharp_enough && !self.filled[ri][b] {
                self.filled[ri][b] = true;
                filled_now = true;
            }
        }
        // Phase changes.
        match self.phase {
            Phase::Ring(i) if self.ring_fraction(i) >= self.plan.ring_complete => {
                self.phase = if i + 1 < self.plan.rings.len() {
                    Phase::Raise(i + 1)
                } else {
                    Phase::Done
                };
            }
            Phase::Raise(i) if ring_at == Some(i) => self.phase = Phase::Ring(i),
            _ => {}
        }
        if self.phase != Phase::Done
            && self
                .plan
                .rings
                .iter()
                .enumerate()
                .all(|(i, _)| self.ring_fraction(i) >= self.plan.ring_complete)
        {
            self.phase = Phase::Done;
        }
        let prompt = match self.phase {
            Phase::Done => Prompt::Done,
            Phase::Raise(_) => Prompt::RaiseForRingTwo,
            _ => {
                let r = &self.plan.rings[current];
                if rep.elevation < r.min_elevation {
                    Prompt::RaiseThePhone
                } else if rep.elevation > r.max_elevation {
                    Prompt::LowerThePhone
                } else if self.plan.mode == CaptureMode::WalkAround {
                    Prompt::WalkAround
                } else {
                    Prompt::TurnSlowly
                }
            }
        };
        self.guidance(prompt, az, filled_now)
    }

    /// Build the model. Allowed once [`CaptureSession::can_finish`].
    pub fn finish(
        self,
        progress: &mut dyn FnMut(Stage, f32),
    ) -> Result<Reconstruction, CaptureError> {
        if !self.can_finish() {
            return Err(CaptureError::NotReady("go round the first ring first"));
        }
        self.recon.finish(progress).map_err(CaptureError::Recon)
    }
}

/// Median depth of the middle of the frame, if it shows something solid.
fn centre_distance(frame: &RgbdFrame) -> Option<f32> {
    let d = &frame.depth;
    let mut v = Vec::new();
    for y in d.height * 2 / 5..d.height * 3 / 5 {
        for x in d.width * 2 / 5..d.width * 3 / 5 {
            let z = d.at(x, y);
            if z > 0.0 && d.conf(x, y) == 2 {
                v.push(z);
            }
        }
    }
    if v.len() < 20 {
        return None;
    }
    v.sort_by(f32::total_cmp);
    Some(v[v.len() / 2])
}
