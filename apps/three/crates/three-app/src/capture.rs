//! The capture worker: feeds device frames to the guided capture, publishes
//! guidance and a preview for the screen, and builds the model when the
//! person taps Finish.
//!
//! On an iPhone or iPad with a LiDAR sensor the frames are the real camera's
//! ([`crate::arkit`]). Anywhere else there is no depth camera this app can
//! read, so what runs is a **practice** capture: the simulated phone filming
//! a synthetic figure. The screens say which, before and during.

use std::sync::{Arc, Mutex};

use three_capture::{CapturePlan, CaptureSession, Phase};
use three_core::CaptureMode;
use three_recon::{ReconOptions, Stage};
use three_sim::{SimOptions, SimPhone};

use crate::state::CaptureShared;

/// Options sized for an interactive demo on a laptop.
pub fn demo_options(mode: CaptureMode) -> (SimOptions, ReconOptions) {
    let sim = SimOptions {
        color: (180, 240),
        fps: 8.0,
        ring_seconds: 14.0,
        look: three_sim::Look::GREEN_CHECK,
        seed: 21,
        ..SimOptions::default()
    };
    let mut ro = ReconOptions::new(mode);
    ro.atlas_size = 2048;
    ro.triangles = 30_000;
    (sim, ro)
}

/// Whether a capture here films a real person.
#[must_use]
pub fn has_camera() -> bool {
    #[cfg(target_os = "ios")]
    {
        crate::arkit::available()
    }
    #[cfg(not(target_os = "ios"))]
    {
        false
    }
}

/// Where the frames come from.
enum Camera {
    Practice(Box<SimPhone>),
    #[cfg(target_os = "ios")]
    Device(crate::arkit::ArCamera),
}

impl Camera {
    fn open(mode: CaptureMode, sim: SimOptions) -> Result<Self, String> {
        #[cfg(target_os = "ios")]
        if has_camera() {
            return crate::arkit::ArCamera::start().map(Self::Device);
        }
        Ok(Self::Practice(Box::new(SimPhone::new(mode, sim))))
    }

    /// `Ok(None)` when a practice run is over; an error when a real camera
    /// stops delivering.
    fn next(&mut self) -> Result<Option<three_core::RgbdFrame>, String> {
        match self {
            Self::Practice(phone) => Ok(phone.next_frame().map(|(frame, _)| frame)),
            // Long enough to read and answer iOS's question about the camera.
            #[cfg(target_os = "ios")]
            Self::Device(camera) => camera
                .next_frame(std::time::Duration::from_secs(20))
                .map(Some)
                .ok_or_else(|| {
                    "The camera isn't giving any pictures. Check that Camera is on for 3 in Settings.".to_string()
                }),
        }
    }
}

/// Options for the sample post a new install makes for itself: a quarter of
/// the texture and under half the triangles of a capture someone asked for,
/// because nobody is waiting on it and a small phone is doing it.
pub fn sample_options(mode: CaptureMode) -> (SimOptions, ReconOptions) {
    let (mut sim, mut ro) = demo_options(mode);
    sim.look = three_sim::Look::BLUE_PLAID;
    sim.ring_seconds = 10.0;
    ro.atlas_size = 1024;
    ro.triangles = 12_000;
    (sim, ro)
}

pub fn spawn(mode: CaptureMode, shared: Arc<Mutex<CaptureShared>>) {
    let (sim, ro) = demo_options(mode);
    spawn_with(mode, shared, sim, ro);
}

/// The worker, with the simulated phone's and the reconstruction's options.
pub fn spawn_with(mode: CaptureMode, shared: Arc<Mutex<CaptureShared>>, sim: SimOptions, ro: ReconOptions) {
    std::thread::spawn(move || {
        let fail = |why: String| {
            if let Ok(mut s) = shared.lock() {
                s.result = Some(Err(why));
            }
        };
        let mut camera = match Camera::open(mode, sim) {
            Ok(camera) => camera,
            Err(why) => return fail(why),
        };
        let mut session = CaptureSession::new(CapturePlan::person(mode), ro);
        loop {
            {
                let s = shared.lock().expect("capture state");
                if s.cancel {
                    return;
                }
                if s.finish {
                    break;
                }
            }
            let frame = match camera.next() {
                Ok(Some(frame)) => frame,
                Ok(None) => break,
                Err(why) => return fail(why),
            };
            let preview = frame.color.clone();
            let g = session.push(frame);
            let done = g.phase == Phase::Done;
            {
                let mut s = shared.lock().expect("capture state");
                s.guidance = Some(g);
                s.preview = Some(preview);
            }
            if done {
                // Every side is in: build it without waiting for a tap.
                break;
            }
        }
        // The sensor off before the long part: building needs the battery and
        // the memory more than the camera does.
        drop(camera);
        let progress = {
            let shared = Arc::clone(&shared);
            move |stage: Stage, f: f32| {
                let (base, span, words) = match stage {
                    Stage::Fusing => (0.0, 0.3, "Fusing depth from every angle"),
                    Stage::Meshing => (0.3, 0.1, "Closing the shape"),
                    Stage::Surroundings => (0.4, 0.15, "Building the place around them"),
                    Stage::Texturing => (0.55, 0.35, "Painting it from the sharpest photos"),
                    Stage::Finishing => (0.9, 0.1, "Placing the moment"),
                };
                if let Ok(mut s) = shared.lock() {
                    s.progress = base + span * f;
                    s.stage = words;
                }
            }
        };
        let mut progress = progress;
        let result = session
            .finish(&mut progress)
            .map_err(|e| e.to_string())
            .and_then(|r| three_format::encode(&r.moment).map_err(|e| e.to_string()));
        if let Ok(mut s) = shared.lock() {
            s.progress = 1.0;
            s.result = Some(result);
        }
    });
}
