//! upxcale opened inside a bundle (`vieww_platform_winit::hosted`).

use vieww_foundation::SharedServices;
use vieww_platform_winit::hosted::{Host, Hosted};
use vieww_render::FrameDriver;

use crate::entry::{boot_with, Pump};
use crate::state::AppState;

struct Open {
    state: AppState,
    pump: Pump,
}

impl Hosted for Open {
    fn frame(&mut self, _driver: &mut FrameDriver) {
        self.pump.tick();
    }

    fn back(&mut self) -> bool {
        self.pump.back()
    }

    fn sheet(&mut self, open: bool) {
        if open {
            self.state
                .nav
                .push(crate::screens::landing::picker_route(self.state.clone()));
        } else {
            self.state.clear_picks();
            self.state.nav.pop();
        }
    }

    fn visit(&mut self, step: usize) -> Option<&'static str> {
        match step {
            0 => {
                self.sheet(true);
                Some("picker")
            }
            1 => {
                self.sheet(false);
                Some("back")
            }
            _ => None,
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.state.tilt.stop();
    }
}

/// iOS: the person hands photos over through the system picker.
#[cfg(target_os = "ios")]
pub fn ios_photos() {
    crate::entry::set_phone(crate::state::Phone {
        picker: Some(std::rc::Rc::new(vieww_platform_winit::mobile_services::IosServices)),
        // Where results are saved; reading stays with the picker.
        library: Some(std::sync::Arc::new(vieww_platform_winit::mobile_services::IosServices)),
        ..crate::state::Phone::default()
    });
}

/// Open the app on `driver`.
pub fn open(driver: &mut FrameDriver, host: Host) -> Box<dyn Hosted> {
    #[cfg(target_os = "android")]
    let services = {
        crate::export::set_export_dir(host.dir.join("exports"));
        crate::entry::android_photos(&host.android);
        SharedServices::new(vieww_platform_winit::services::for_android(&host.android))
    };
    #[cfg(not(target_os = "android"))]
    let services = SharedServices::new(vieww_platform_winit::services::platform());
    #[cfg(target_os = "ios")]
    ios_photos();
    let state = boot_with(driver, host.waker, services);
    Box::new(Open { pump: Pump::new(state.clone()), state })
}
