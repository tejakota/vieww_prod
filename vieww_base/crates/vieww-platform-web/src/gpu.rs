//! **Drawing the web loop's frames on the graphics card.**
//!
//! `vieww-hal`'s WebGPU backend (FW-09) already draws a planned scene and
//! presents it to a canvas. This is the piece that was missing: the loop
//! that brings a device up, plans each frame, and falls back to the CPU
//! rasteriser — per frame, without the reader seeing a seam — whenever the
//! browser has no WebGPU, the device fails, or a frame holds something the
//! planner cannot draw.
//!
//! The GPU draws into a canvas of its own laid exactly over the 2D one,
//! because a canvas has one kind of context for life. When a frame goes to
//! the CPU that canvas is hidden and the 2D one underneath shows through.
//!
//! The page must supply the `vieww_gpu_web` import module
//! (`vieww-hal/web/vieww-gpu-web.js`) and call its `attach` with the wasm
//! exports once the module is instantiated.

use vieww_foundation::{Color, Size};
use vieww_gpu::Planner;
use vieww_hal::webgpu::{BringUp, ExternBridge, WebGpuDevice, WebGpuError, WebGpuSceneRenderer};
use vieww_paint::Scene;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

#[wasm_bindgen(module = "vieww_gpu_web")]
extern "C" {
    /// The shim's switch for the per-frame readback: needed while the first
    /// frame is being checked, pure cost once the loop only presents.
    fn vieww_gpu_set_readback(on: bool);
}

/// The id of the canvas the GPU presents to.
const CANVAS_ID: &str = "vieww-gpu-canvas";

pub(crate) struct Gpu {
    device: Option<WebGpuDevice>,
    renderer: Option<WebGpuSceneRenderer<ExternBridge>>,
    planner: Planner,
    canvas: Option<HtmlCanvasElement>,
    /// Draw on a software adapter too. Off by default: a software WebGPU
    /// is the CPU rasteriser with more steps.
    software: bool,
    /// The device is gone or was never there; the CPU has the loop.
    dead: bool,
    visible: bool,
    /// Whether the GPU has earned the screen. It starts out drawing one
    /// frame the reader never sees, and is only trusted with the canvas
    /// once that frame has come back matching the CPU's.
    trust: Trust,
}

enum Trust {
    /// No frame has been checked yet.
    Unproven,
    /// A frame is on its way back from the GPU; this is what the CPU made
    /// of the same scene, and its size.
    Checking(Vec<u8>, (u32, u32)),
    /// The check passed.
    Proven,
}

/// A channel may differ by this much (of 255) before a pixel counts as
/// different: the two rasterisers antialias edges differently by design.
const CHANNEL_TOLERANCE: u8 = 16;
/// The share of pixels that may differ. Edges are thin; a wrong frame is not.
const PIXEL_TOLERANCE: f64 = 0.02;

impl Gpu {
    pub(crate) fn new(software: bool) -> Self {
        Self {
            device: None,
            renderer: None,
            planner: Planner::new(),
            canvas: None,
            software,
            dead: false,
            visible: false,
            trust: Trust::Unproven,
        }
    }

    /// Advance bring-up one poll. `true` once frames can be drawn.
    pub(crate) fn ready(&mut self) -> bool {
        if self.dead {
            return false;
        }
        if self.renderer.is_some() {
            return true;
        }
        let Some(device) = &self.device else {
            if WebGpuDevice::available() {
                self.device = Some(WebGpuDevice::request());
            } else {
                self.dead = true;
            }
            return false;
        };
        match device.scene_renderer() {
            Ok(renderer) => {
                let name = device.adapter_name().to_lowercase();
                let is_software = ["swiftshader", "llvmpipe", "software", "basic render"]
                    .iter()
                    .any(|needle| name.contains(needle));
                if is_software && !self.software {
                    self.dead = true;
                    return false;
                }
                self.renderer = Some(renderer);
                true
            }
            Err(WebGpuError::Pending) => false,
            Err(_) => {
                self.dead = true;
                false
            }
        }
    }

    /// Whether the GPU's frames have been checked against the CPU's and may
    /// be shown.
    pub(crate) const fn proven(&self) -> bool {
        matches!(self.trust, Trust::Proven)
    }

    /// Draw `scene` on the GPU without showing it, to be compared with
    /// `reference` — the CPU's pixels for the same scene — when it comes
    /// back. Called once, on a frame the CPU is drawing anyway.
    pub(crate) fn begin_check(
        &mut self,
        scene: &Scene,
        device: (u32, u32),
        logical: Size,
        clear: Color,
        reference: &[u8],
    ) {
        if !matches!(self.trust, Trust::Unproven) || self.dead {
            return;
        }
        let plan = self.planner.plan(scene, device.0 as f32, device.1 as f32);
        if !plan.is_complete() || self.fit_canvas(device, logical).is_none() {
            // Not this frame; a later one may be plannable.
            return;
        }
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        if renderer
            .render_planned(&self.planner, &plan, device.0, device.1, clear)
            .is_err()
        {
            self.dead = true;
            return;
        }
        self.trust = Trust::Checking(reference.to_vec(), device);
    }

    /// Advance the check. `true` on the frame it passes, so the loop can
    /// redraw — this time on the GPU.
    pub(crate) fn poll_check(&mut self) -> bool {
        if !matches!(self.trust, Trust::Checking(..)) {
            return false;
        }
        if let Some(BringUp::Failed(message)) = self.device.as_ref().map(WebGpuDevice::state) {
            self.note("data-vieww-gpu-failure", &message);
            self.dead = true;
            self.trust = Trust::Unproven;
            return false;
        }
        let Some(frame) = self
            .renderer
            .as_mut()
            .and_then(WebGpuSceneRenderer::readback)
        else {
            return false;
        };
        // The frame is back: the check ends here, one way or the other.
        let Trust::Checking(reference, size) = std::mem::replace(&mut self.trust, Trust::Unproven)
        else {
            return false;
        };
        let (reference, size) = (&reference, &size);
        let pixels = size.0 as usize * size.1 as usize;
        let different = frame
            .as_chunks::<4>()
            .0
            .iter()
            .zip(reference.as_chunks::<4>().0)
            .filter(|(gpu, cpu)| (0..3).any(|c| gpu[c].abs_diff(cpu[c]) > CHANNEL_TOLERANCE))
            .count();
        let share = if frame.len() == reference.len() && pixels > 0 {
            different as f64 / pixels as f64
        } else {
            1.0
        };
        let mut passed = share <= PIXEL_TOLERANCE;
        let mut verdict = format!("frame {:.3}%", share * 100.0);
        if passed {
            // The frame is right. Now the part no readback can see: put that
            // same frame on the GPU's canvas — still hidden — and read the
            // *canvas* back. A present that draws nothing, or the wrong
            // colours, fails here instead of in front of the reader.
            let on_canvas = self.canvas_share(reference, *size);
            verdict.push_str(&match on_canvas {
                Some(share) => format!(", on canvas {:.3}%", share * 100.0),
                None => ", canvas unreadable".to_owned(),
            });
            passed = on_canvas.is_some_and(|share| share <= PIXEL_TOLERANCE);
        }
        self.note(
            "data-vieww-gpu-check",
            &format!(
                "{}: pixels that differ from the CPU frame: {verdict}",
                if passed { "passed" } else { "failed" }
            ),
        );
        if passed {
            self.trust = Trust::Proven;
            vieww_gpu_set_readback(false);
        } else {
            self.trust = Trust::Unproven;
            self.dead = true;
        }
        passed
    }

    /// Present the frame the renderer holds and read the canvas back: the
    /// share of its pixels that differ from `reference`. `None` when the
    /// canvas cannot be presented to or read.
    fn canvas_share(&mut self, reference: &[u8], size: (u32, u32)) -> Option<f64> {
        self.renderer.as_mut()?.present(CANVAS_ID).ok()?;
        let canvas = self.canvas.as_ref()?;
        let document = web_sys::window()?.document()?;
        let probe: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
        probe.set_width(size.0);
        probe.set_height(size.1);
        let context: web_sys::CanvasRenderingContext2d =
            probe.get_context("2d").ok()??.dyn_into().ok()?;
        context
            .draw_image_with_html_canvas_element(canvas, 0.0, 0.0)
            .ok()?;
        let shown = context
            .get_image_data(0.0, 0.0, f64::from(size.0), f64::from(size.1))
            .ok()?
            .data();
        let pixels = size.0 as usize * size.1 as usize;
        if shown.len() != reference.len() || pixels == 0 {
            return None;
        }
        let different = shown
            .as_chunks::<4>()
            .0
            .iter()
            .zip(reference.as_chunks::<4>().0)
            .filter(|(gpu, cpu)| {
                gpu[3] < 250 || (0..3).any(|c| gpu[c].abs_diff(cpu[c]) > CHANNEL_TOLERANCE)
            })
            .count();
        Some(different as f64 / pixels as f64)
    }

    /// Leave a note on the GPU's canvas, where a developer will look.
    fn note(&self, name: &str, value: &str) {
        if let Some(canvas) = &self.canvas {
            let _ = canvas.set_attribute(name, value);
        }
    }

    /// Draw `scene` — already in device pixels — and put it on screen.
    /// `false` when this frame has to go to the CPU instead.
    pub(crate) fn draw(
        &mut self,
        scene: &Scene,
        device: (u32, u32),
        logical: Size,
        clear: Color,
    ) -> bool {
        let plan = self.planner.plan(scene, device.0 as f32, device.1 as f32);
        if !plan.is_complete() {
            self.hide();
            return false;
        }
        if self.fit_canvas(device, logical).is_none() {
            self.dead = true;
            return false;
        }
        let Some(renderer) = &mut self.renderer else {
            return false;
        };
        let drawn = renderer
            .render_planned(&self.planner, &plan, device.0, device.1, clear)
            .and_then(|()| renderer.present(CANVAS_ID));
        // WebGPU reports a rejected pipeline or bind group asynchronously;
        // the shim records it on the device, where `state` finds it a frame
        // or two later. Either way the device is done: a lost device does
        // not come back within a page's life, and the CPU takes the loop.
        let failure = match (&drawn, self.device.as_ref().map(WebGpuDevice::state)) {
            (Err(error), _) => Some(error.to_string()),
            (_, Some(BringUp::Failed(message))) => Some(message),
            _ => None,
        };
        if let Some(message) = failure {
            if let Some(canvas) = &self.canvas {
                // Left where a developer will look for it.
                let _ = canvas.set_attribute("data-vieww-gpu-failure", &message);
            }
            self.dead = true;
            self.hide();
            return false;
        }
        if !self.visible {
            if let Some(canvas) = &self.canvas {
                let _ = canvas.style().set_property("display", "block");
            }
            self.visible = true;
        }
        true
    }

    /// Whether the device has failed since the frame now on screen was
    /// drawn. WebGPU says so late — after the frame that tripped it — so the
    /// loop asks every frame, and redraws on the CPU when the answer is yes.
    pub(crate) fn lost(&mut self) -> bool {
        if self.dead || !self.visible {
            return false;
        }
        let Some(BringUp::Failed(message)) = self.device.as_ref().map(WebGpuDevice::state) else {
            return false;
        };
        if let Some(canvas) = &self.canvas {
            let _ = canvas.set_attribute("data-vieww-gpu-failure", &message);
        }
        self.dead = true;
        self.hide();
        true
    }

    /// Take the GPU's canvas off screen, so the 2D canvas under it shows.
    pub(crate) fn hide(&mut self) {
        if self.visible {
            if let Some(canvas) = &self.canvas {
                let _ = canvas.style().set_property("display", "none");
            }
            self.visible = false;
        }
    }

    fn fit_canvas(&mut self, device: (u32, u32), logical: Size) -> Option<()> {
        if self.canvas.is_none() {
            let document = web_sys::window()?.document()?;
            let canvas: HtmlCanvasElement =
                document.create_element("canvas").ok()?.dyn_into().ok()?;
            canvas.set_id(CANVAS_ID);
            let _ = canvas.set_attribute("aria-hidden", "true");
            let style = canvas.style();
            for (name, value) in [
                ("position", "fixed"),
                ("left", "0"),
                ("top", "0"),
                ("display", "none"),
                ("pointer-events", "none"),
                ("z-index", "0"),
            ] {
                let _ = style.set_property(name, value);
            }
            document.body()?.append_child(&canvas).ok()?;
            self.canvas = Some(canvas);
        }
        let canvas = self.canvas.as_ref()?;
        if canvas.width() != device.0 || canvas.height() != device.1 {
            canvas.set_width(device.0);
            canvas.set_height(device.1);
            let style = canvas.style();
            let _ = style.set_property("width", &format!("{}px", logical.width));
            let _ = style.set_property("height", &format!("{}px", logical.height));
        }
        Some(())
    }
}
