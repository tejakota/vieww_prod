//! SnapSearch opened inside a bundle (`vieww_platform_winit::hosted`).

use std::time::Instant;

use vieww::render::FrameDriver;
use vieww_platform_winit::hosted::{Host, Hosted};

use crate::app::{self, SharedState};
use crate::state::AppState;

struct Open {
    slot: SharedState,
    last: Instant,
}

impl Hosted for Open {
    fn frame(&mut self, driver: &mut FrameDriver) {
        let state = self.slot.borrow().clone();
        if let Some(state) = state {
            app::frame(driver, &state, &mut self.last);
        }
    }

    fn back(&mut self) -> bool {
        self.slot.borrow().as_ref().is_some_and(AppState::back)
    }

    fn sheet(&mut self, open: bool) {
        if let Some(state) = self.slot.borrow().as_ref() {
            if open {
                state.open_sheet();
            } else {
                state.close_sheet();
            }
        }
    }

    fn visit(&mut self, step: usize) -> Option<&'static str> {
        use crate::state::LibraryView;
        let slot = self.slot.borrow();
        let state = slot.as_ref()?;
        Some(match step {
            0 => {
                if let Some(photo) = state.photos.peek().first().cloned() {
                    state.open_detail(photo);
                }
                "photo"
            }
            2 => {
                state.set_view(LibraryView::Space);
                "space"
            }
            3 => {
                state.set_view(LibraryView::Grid);
                "grid"
            }
            4 => {
                state.open_sheet();
                "search"
            }
            1 | 5 => {
                state.back();
                "back"
            }
            _ => return None,
        })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        app::stop();
    }
}

/// iOS has no "read the whole library" to ask for here: the person hands
/// photos over through the system picker, and they are kept in the app's own
/// folder.
#[cfg(target_os = "ios")]
pub fn ios_photos() {
    crate::app::set_phone(crate::state::Phone {
        picker: Some(std::rc::Rc::new(vieww_platform_winit::mobile_services::IosServices)),
        imports: crate::app::data_dir().map(|dir| dir.join("Your photos")),
        ..crate::state::Phone::default()
    });
}

/// Open the app on `driver`.
pub fn open(driver: &mut FrameDriver, host: Host) -> Box<dyn Hosted> {
    #[cfg(target_os = "android")]
    {
        crate::workers::set_android_data_dir(host.dir.clone());
        crate::android_services(&host.android);
    }
    #[cfg(target_os = "ios")]
    ios_photos();
    let _ = host;
    let slot = SharedState::default();
    app::build_root(driver, &slot);
    Box::new(Open { slot, last: Instant::now() })
}
