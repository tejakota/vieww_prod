//! `three-viewer` — looking at a post: Blender-style orbit, zoom and pan
//! ([`orbit`]) and a renderer that brings the front loop to life where it
//! was filmed ([`render`]). No window, no GPU: the app shows its frames,
//! and every behaviour is tested headless.

pub mod orbit;
pub mod render;

pub use orbit::Orbit;
pub use render::{loop_weight, Backdrop, Renderer};

use three_core::{Moment, RgbImage};

/// A post on screen: the camera, the renderer and the clock.
pub struct Viewer {
    pub orbit: Orbit,
    renderer: Renderer,
    pub time: f32,
    pub backdrop: Backdrop,
}

impl Viewer {
    pub fn new(moment: &Moment, width: u32, height: u32) -> Viewer {
        let (lo, hi) = moment.mesh.bounds();
        Viewer {
            orbit: Orbit::new(moment.home, (hi - lo).length()),
            renderer: Renderer::new(width, height),
            time: 0.0,
            backdrop: Backdrop::default(),
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if self.renderer.size() != (width, height) {
            self.renderer = Renderer::new(width, height);
        }
    }

    /// Advance the clock (loop playback, inertia, flights). Returns whether
    /// anything on screen changes.
    pub fn tick(&mut self, moment: &Moment, dt: f32) -> bool {
        self.time += dt;
        let moving = self.orbit.tick(dt);
        let looping = moment
            .front_loop
            .as_ref()
            .is_some_and(|l| loop_weight(&self.orbit.pose(), l, self.orbit.target) > 0.0);
        moving || looping
    }

    pub fn frame(&mut self, moment: &Moment) -> RgbImage {
        let pose = self.orbit.pose();
        self.renderer.draw(moment, &pose, self.orbit.fov_y, self.time, self.orbit.target, &self.backdrop)
    }
}

#[cfg(test)]
mod tests;
