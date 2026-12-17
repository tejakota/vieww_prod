//! The capture worker: feeds device frames to the guided capture, publishes
//! guidance and a preview for the screen, and builds the model when the
//! person taps Finish.
//!
//! On a phone, frames come from ARKit / ARCore (adapters to be wired). On
//! a computer there is no depth camera, so the camera is the **simulated
//! phone** filming the synthetic test subject — and the screen says so.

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

pub fn spawn(mode: CaptureMode, shared: Arc<Mutex<CaptureShared>>) {
    std::thread::spawn(move || {
        let (sim, ro) = demo_options(mode);
        let mut phone = SimPhone::new(mode, sim);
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
            let Some((frame, _)) = phone.next_frame() else {
                break;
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
