//! The half of hosting one application inside another that needs no platform:
//! what a host may ask of an application it has opened on its driver. The
//! other half, and the why, are in `vieww_platform_winit::hosted`.

use crate::FrameDriver;

/// An application that is open inside a host.
pub trait Hosted {
    /// Before every frame: what the application does in `before_frame`.
    fn frame(&mut self, driver: &mut FrameDriver) {
        let _ = driver;
    }

    /// The system Back button. `false` means the application had nowhere
    /// left to go back to, and the host takes the person home.
    fn back(&mut self) -> bool {
        false
    }

    /// The device-farm scenario's sheet (`vieww_platform_winit::farm`): open or close it.
    fn sheet(&mut self, open: bool) {
        let _ = open;
    }

    /// The `step`th move of a walk through the application's screens and
    /// back, for timing what a page change costs: make it, and say what it
    /// was. `None` past the last one.
    fn visit(&mut self, step: usize) -> Option<&'static str> {
        let _ = step;
        None
    }
}
